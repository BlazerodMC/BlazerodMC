//! Packets sent by the server.

use super::MAX_QUERY_PAYLOAD;
use crate::packet::packet;
use crate::profile::GameProfile;
use crate::{ByteArray, Identifier, McString, Rest, Uuid, VarInt};

packet! {
    /// `ClientboundLoginDisconnectPacket`. The text component stays in JSON: its validity is not
    /// checked here.
    pub struct LoginDisconnect<'a> {
        pub reason: McString<'a, 262_144>,
    }
}

packet! {
    /// `ClientboundKeyPacket`.
    pub struct Key<'a> {
        /// [`crate::crypto::KeyExchange::salt`].
        pub salt: i64,
        /// [`crate::crypto::SERVER_NAME`], like vanilla.
        pub server_id: McString<'a, 20>,
        /// X25519 key in X.509 format ([`crate::crypto::KeyExchange::public_key`]).
        pub public_key: ByteArray<'a, 384>,
        pub should_authenticate: bool,
    }
}

packet! {
    /// `ClientboundLoginFinishedPacket`.
    pub struct LoginFinished<'a> {
        pub profile: GameProfile<'a>,
        pub session_id: Uuid,
        /// [`super::OPTION_ENCRYPTION`] and [`super::OPTION_COMPRESSION`].
        pub options: u8,
    }
}

packet! {
    /// `ClientboundSetupCompressionPacket`.
    pub struct SetupCompression {
        pub threshold: VarInt,
    }
}

packet! {
    /// `ClientboundCustomQueryPacket`. Vanilla ignores the content on reception.
    pub struct CustomQuery<'a> {
        pub transaction_id: VarInt,
        pub channel: Identifier,
        pub payload: Rest<'a, MAX_QUERY_PAYLOAD>,
    }
}

packet! {
    /// `ClientboundApplyOptionsPacket`.
    pub struct ApplyOptions {
        /// [`super::OPTION_ENCRYPTION`] and [`super::OPTION_COMPRESSION`].
        pub options: u8,
    }
}
