//! Cookie packets (`network/protocol/cookie`), whose body is common to the `login`, `configuration`
//! and `play` states.

use crate::packet::packet;
use crate::{ByteArray, Identifier};

packet! {
    /// `ClientboundCookieRequestPacket`.
    pub struct CookieRequest {
        pub key: Identifier,
    }
}

packet! {
    /// `ServerboundCookieResponsePacket`: `None` if the client does not have the cookie. The limit
    /// is that of `ClientboundStoreCookiePacket.PAYLOAD_STREAM_CODEC`.
    pub struct CookieResponse<'a> {
        pub key: Identifier,
        pub payload: Option<ByteArray<'a, 5120>>,
    }
}
