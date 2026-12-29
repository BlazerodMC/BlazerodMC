//! `handshake` state (`network/protocol/handshake`), in the serverbound direction only.

use crate::packet::{packet, packet_set};
use crate::{Decode, Encode, Error, McString, Reader, VarInt};

/// What the client wants to do after the handshake (`ClientIntent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientIntent {
    Status = 1,
    Login = 2,
    Transfer = 3,
}

impl Encode for ClientIntent {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(*self as i32).encode(out)
    }
}

impl<'a> Decode<'a> for ClientIntent {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        match reader.var_int()? {
            1 => Ok(Self::Status),
            2 => Ok(Self::Login),
            3 => Ok(Self::Transfer),
            id => Err(Error::UnknownIntent(id)),
        }
    }
}

packet! {
    /// `ClientIntentionPacket`: the first packet of any connection.
    pub struct Intention<'a> {
        pub protocol_version: VarInt,
        pub host_name: McString<'a, 1024>,
        pub port: u16,
        pub intent: ClientIntent,
    }
}

packet_set! {
    pub enum Serverbound<'a> in handshake::serverbound, complete {
        INTENTION => Intention(Intention<'a>),
    }
}
