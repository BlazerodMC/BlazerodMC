//! Ping packets (`network/protocol/ping`), common to several states.

use crate::packet::packet;

packet! {
    /// `ServerboundPingRequestPacket`.
    pub struct PingRequest {
        pub time: i64,
    }
}

packet! {
    /// `ClientboundPongResponsePacket`: sends back the received value.
    pub struct PongResponse {
        pub time: i64,
    }
}
