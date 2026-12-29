//! `status` state (`network/protocol/status`): server list.

mod json;

pub use json::{PlayerSample, Players, ServerStatus, Version};

use crate::McString;
use crate::packet::{packet, packet_set};
use crate::ping::{PingRequest, PongResponse};

packet! {
    /// `ServerboundStatusRequestPacket`, with no fields.
    pub struct StatusRequest {}
}

packet! {
    /// `ClientboundStatusResponsePacket`. The JSON text stays as is: the server writes it once with
    /// [`ServerStatus::to_json`] and reuses it.
    pub struct StatusResponse<'a> {
        pub json: McString<'a, 32767>,
    }
}

packet_set! {
    pub enum Serverbound in status::serverbound, complete {
        STATUS_REQUEST => StatusRequest(StatusRequest),
        PING_REQUEST => PingRequest(PingRequest),
    }
}

packet_set! {
    pub enum Clientbound<'a> in status::clientbound, complete {
        STATUS_RESPONSE => StatusResponse(StatusResponse<'a>),
        PONG_RESPONSE => PongResponse(PongResponse),
    }
}
