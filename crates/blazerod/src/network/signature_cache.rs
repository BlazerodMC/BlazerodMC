//! `MessageSignatureCache`: the signatures a client was sent, which its next messages name
//! by their place rather than in full. Updated in the order of sending, as the client
//! updates its own.

use std::borrow::Cow;

use blazerod_protocol::play::clientbound::PackedSignature;
use blazerod_protocol::play::{self, Clientbound};
use blazerod_protocol::signed_chat::Signature;
use blazerod_protocol::{Encode, Error};

/// `DEFAULT_CAPACITY`.
const CAPACITY: usize = 128;

#[derive(Default)]
pub struct SignatureCache(Vec<Signature>);

impl SignatureCache {
    /// `sendPlayerChatMessage`: the body of a `player_chat` signed `signature`, with each
    /// signature seen which the client has as its id.
    pub fn compact<'a>(
        &mut self,
        body: &'a [u8],
        signature: &Signature,
    ) -> Result<Cow<'a, [u8]>, Error> {
        let Clientbound::PlayerChat(mut chat) = play::Clientbound::decode(body)? else {
            return Ok(Cow::Borrowed(body));
        };
        let mut seen = Vec::new();
        let mut cached = false;
        for entry in &mut chat.last_seen.0 {
            if let PackedSignature::Full(full) = entry {
                seen.push(**full);
                if let Some(id) = self.pack(full) {
                    *entry = PackedSignature::Cached(id);
                    cached = true;
                }
            }
        }
        self.push(&seen, signature);
        if !cached {
            return Ok(Cow::Borrowed(body));
        }
        let mut body = Vec::new();
        Clientbound::PlayerChat(chat).encode(&mut body)?;
        Ok(Cow::Owned(body))
    }

    fn pack(&self, signature: &Signature) -> Option<u8> {
        let place = self.0.iter().position(|entry| same(entry, signature))?;
        u8::try_from(place).ok()
    }

    /// `push`: the message comes first, then what its sender had seen, the latest first, then
    /// the older entries in their order. Of those, the first copies of what comes in leave,
    /// as many at most as there are entries coming in. What goes past the end is lost.
    fn push(&mut self, last_seen: &[Signature], signature: &Signature) {
        let incoming = || std::iter::once(signature).chain(last_seen.iter().rev());
        let mut leaving = last_seen.len() + 1;
        self.0.retain(|old| {
            let leaves = leaving > 0 && incoming().any(|new| same(new, old));
            leaving -= usize::from(leaves);
            !leaves
        });
        self.0.splice(0..0, incoming().copied());
        self.0.truncate(CAPACITY);
    }
}

/// Equality, told from the first bytes without a call when they differ: a message of
/// signatures the client has not takes thousands of comparisons.
fn same(a: &Signature, b: &Signature) -> bool {
    a.first_chunk::<8>() == b.first_chunk::<8>() && a == b
}

#[cfg(test)]
mod tests;
