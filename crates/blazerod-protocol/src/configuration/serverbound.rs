//! Packets sent by the client.

use super::KnownPack;
use crate::List;
use crate::packet::packet;

packet! {
    /// `ServerboundFinishConfigurationPacket`, with no fields.
    pub struct FinishConfiguration {}
}

packet! {
    /// `ServerboundSelectKnownPacks`.
    pub struct SelectKnownPacks<'a> {
        pub known_packs: List<KnownPack<'a>, 64>,
    }
}

packet! {
    /// `ServerboundAcceptCodeOfConductPacket`, with no fields.
    pub struct AcceptCodeOfConduct {}
}
