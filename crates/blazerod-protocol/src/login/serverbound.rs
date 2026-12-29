//! Packets sent by the client.

use super::MAX_QUERY_PAYLOAD;
use crate::packet::packet;
use crate::profile::PlayerName;
use crate::{ByteArray, Rest, Uuid, VarInt};

packet! {
    /// `ServerboundHelloPacket`.
    pub struct Hello<'a> {
        pub name: PlayerName<'a>,
        pub profile_id: Uuid,
    }
}

packet! {
    /// `ServerboundKeyPacket`, to be passed to [`crate::crypto::KeyExchange::finish`], which checks
    /// the key: here only its length is bounded.
    pub struct Key<'a> {
        pub public_key: ByteArray<'a, 384>,
        /// Integrity digest, without a length prefix.
        pub signature: [u8; 32],
    }
}

packet! {
    /// `ServerboundCustomQueryAnswerPacket`.
    pub struct CustomQueryAnswer<'a> {
        pub transaction_id: VarInt,
        /// Everything else, presence byte included: vanilla ignores it without reading it and even
        /// accepts an empty remainder.
        pub payload: Rest<'a, MAX_QUERY_PAYLOAD>,
    }
}

packet! {
    /// `ServerboundLoginAcknowledgedPacket`, with no fields.
    pub struct LoginAcknowledged {}
}

packet! {
    /// `ServerboundOptionsAppliedPacket`, with no fields.
    pub struct OptionsApplied {}
}
