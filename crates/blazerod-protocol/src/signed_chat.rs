//! The parts of secure chat which are pure data: what a signature covers
//! (`PlayerChatMessage.updateSignature`) and the window of the messages a client says it
//! has seen (`LastSeenMessagesValidator`).

use std::collections::VecDeque;

/// `MessageSignature`: RSA with a key of 2048 bits.
pub type Signature = [u8; 256];

/// `LAST_SEEN_MESSAGES_MAX_LENGTH`.
const WINDOW: usize = 20;

/// The bytes signed for a message: the version of the format, its place in the sender's
/// chain (`SignedMessageLink`), then its body (`SignedMessageBody`).
pub struct SignedMessage<'a> {
    pub sender: u128,
    pub session: u128,
    pub index: i32,
    pub salt: i64,
    /// In milliseconds; only the seconds are signed.
    pub timestamp: i64,
    pub content: &'a str,
    pub last_seen: &'a [Signature],
}

impl SignedMessage<'_> {
    pub fn payload(&self) -> Vec<u8> {
        // Both counts are bounded by the protocol, far under `i32`.
        let count = |n: usize| i32::try_from(n).unwrap_or(i32::MAX).to_be_bytes();
        let mut payload = 1_i32.to_be_bytes().to_vec();
        payload.extend(self.sender.to_be_bytes());
        payload.extend(self.session.to_be_bytes());
        payload.extend(self.index.to_be_bytes());
        payload.extend(self.salt.to_be_bytes());
        payload.extend(self.timestamp.div_euclid(1000).to_be_bytes());
        payload.extend(count(self.content.len()));
        payload.extend(self.content.as_bytes());
        payload.extend(count(self.last_seen.len()));
        payload.extend(self.last_seen.iter().flatten());
        payload
    }
}

/// `LastSeenMessages.computeChecksum`, which is never 0.
fn checksum(seen: &[Signature]) -> u8 {
    // `Arrays.hashCode`. Java's bytes are signed, which the low byte of the sum, all that
    // is kept, does not see.
    let hash = |signature: &Signature| {
        signature.iter().fold(1_i32, |hash, &byte| {
            hash.wrapping_mul(31).wrapping_add(i32::from(byte))
        })
    };
    let sum = seen.iter().fold(1_i32, |sum, signature| {
        sum.wrapping_mul(31).wrapping_add(hash(signature))
    });
    sum.to_le_bytes()[0].max(1)
}

/// What a client may still acknowledge of the signed messages it was sent.
#[derive(Debug)]
pub struct LastSeen {
    /// The window, then what was sent since. The flag is set until it is acknowledged.
    tracked: VecDeque<Option<(Box<Signature>, bool)>>,
    last_pending: Option<Box<Signature>>,
}

impl Default for LastSeen {
    fn default() -> Self {
        Self {
            tracked: std::iter::repeat_with(|| None).take(WINDOW).collect(),
            last_pending: None,
        }
    }
}

impl LastSeen {
    /// `addPending`: a signed message was sent to the client.
    pub fn add_pending(&mut self, signature: &Signature) {
        if self.last_pending.as_deref() != Some(signature) {
            let signature = Box::new(*signature);
            self.tracked.push_back(Some((signature.clone(), true)));
            self.last_pending = Some(signature);
        }
    }

    /// The window and what waits behind it.
    pub fn tracked(&self) -> usize {
        self.tracked.len()
    }

    /// `applyOffset`: the window moves on. `false` if past what was sent.
    #[must_use]
    pub fn advance(&mut self, offset: i32) -> bool {
        let Some(offset) = usize::try_from(offset)
            .ok()
            .filter(|&offset| offset <= self.tracked.len() - WINDOW)
        else {
            return false;
        };
        self.tracked.drain(..offset);
        true
    }

    /// `applyUpdate`: the signatures the client had seen when it signed, oldest first.
    /// `None` when the client and the server disagree, which vanilla disconnects for.
    pub fn apply(&mut self, offset: i32, acknowledged: [u8; 3], sum: u8) -> Option<Vec<Signature>> {
        let [a, b, c] = acknowledged;
        let bits = u32::from_le_bytes([a, b, c, 0]);
        if !self.advance(offset) || bits >> WINDOW != 0 {
            return None;
        }
        let mut seen = Vec::new();
        for (i, entry) in self.tracked.iter_mut().take(WINDOW).enumerate() {
            if bits & (1 << i) != 0 {
                let (signature, pending) = entry.as_mut()?;
                *pending = false;
                seen.push(**signature);
            } else if entry.take().is_some_and(|(_, pending)| !pending) {
                // Acknowledged before, and now left out.
                return None;
            }
        }
        (sum == 0 || sum == checksum(&seen)).then_some(seen)
    }
}

#[cfg(test)]
mod tests;
