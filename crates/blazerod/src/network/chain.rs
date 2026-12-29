//! `SignedMessageChain.Decoder`: the messages of a chat session, each one signed with its
//! place in the chain. Run by the connection, off the tick and in the order of arrival.

use aws_lc_rs::signature::{RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey};
use blazerod_game::game::{ChatKey, SignedChat};
use blazerod_protocol::signed_chat::{Signature, SignedMessage};

/// `MESSAGE_EXPIRES_AFTER_SERVER`, in milliseconds.
const EXPIRES_AFTER: i64 = 5 * 60 * 1000;

pub struct Chain {
    sender: u128,
    session: u128,
    public_key: Vec<u8>,
    expires_at: i64,
    /// Of the next message; none once the chain is broken.
    index: Option<i32>,
    last_timestamp: i64,
}

/// A message as the client sent it.
pub struct Sent<'a> {
    pub signature: Option<&'a Signature>,
    pub content: &'a str,
    pub timestamp: i64,
    pub salt: i64,
    pub last_seen: &'a [Signature],
}

impl Chain {
    /// `key` is one the services signed for `sender`.
    pub fn new(sender: u128, key: &ChatKey) -> Self {
        Self {
            sender,
            session: key.session_id,
            public_key: key.public_key.clone(),
            expires_at: key.expires_at,
            index: Some(0),
            last_timestamp: 0,
        }
    }

    /// `setChainBroken`: nothing more is read until another session.
    pub fn break_off(&mut self) {
        self.index = None;
    }

    /// `unpack`, at `now` in milliseconds. An error is the translation key of its reason.
    /// Only a message which passes every other check costs a verification, and a wrong
    /// signature breaks the chain.
    pub fn unpack(&mut self, sent: &Sent, now: i64) -> Result<SignedChat, &'static str> {
        let Some(signature) = sent.signature else {
            return Err("chat.disabled.missingProfileKey");
        };
        if self.expires_at < now {
            return Err("chat.disabled.expiredProfileKey");
        }
        let Some(index) = self.index else {
            return Err("chat.disabled.chain_broken");
        };
        if sent.timestamp < self.last_timestamp {
            self.break_off();
            return Err("chat.disabled.out_of_order_chat");
        }
        self.last_timestamp = sent.timestamp;
        let payload = SignedMessage {
            sender: self.sender,
            session: self.session,
            index,
            salt: sent.salt,
            timestamp: sent.timestamp,
            content: sent.content,
            last_seen: sent.last_seen,
        }
        .payload();
        let key = UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, &self.public_key);
        if key.verify(&payload, signature).is_err() {
            self.break_off();
            return Err("chat.disabled.invalid_signature");
        }
        let expired = sent.timestamp.saturating_add(EXPIRES_AFTER) < now;
        if expired {
            log::warn!(
                "Received expired chat: '{}'. Is the client/server system time unsynchronized?",
                sent.content
            );
        }
        self.index = index.checked_add(1);
        Ok(SignedChat {
            signature: Box::new(*signature),
            index,
            timestamp: sent.timestamp,
            salt: sent.salt,
            last_seen: sent.last_seen.to_vec(),
            expired,
        })
    }
}

#[cfg(test)]
mod tests;
