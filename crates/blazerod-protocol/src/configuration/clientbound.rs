//! Packets sent by the server.

use super::KnownPack;
use crate::packet::packet;
use crate::{Identifier, List, McString, RawNbt};

packet! {
    /// `ClientboundFinishConfigurationPacket`, with no fields.
    pub struct FinishConfiguration {}
}

packet! {
    /// `ClientboundResetChatPacket`, with no fields.
    pub struct ResetChat {}
}

packet! {
    /// `RegistrySynchronization.PackedRegistryEntry`.
    pub struct RegistryEntry<'a> {
        pub id: Identifier,
        /// `None`: the client has the entry in a known pack.
        pub data: Option<RawNbt<'a, { blazerod_nbt::DEFAULT_QUOTA }>>,
    }
}

packet! {
    /// `ClientboundRegistryDataPacket`. Since the content is the same for all players, the server
    /// encodes the packet once and reuses the bytes.
    pub struct RegistryData<'a> {
        pub registry: Identifier,
        pub entries: List<RegistryEntry<'a>>,
    }
}

packet! {
    /// `ClientboundUpdateEnabledFeaturesPacket`.
    pub struct UpdateEnabledFeatures {
        pub features: List<Identifier>,
    }
}

packet! {
    /// `ClientboundSelectKnownPacks`.
    pub struct SelectKnownPacks<'a> {
        pub known_packs: List<KnownPack<'a>>,
    }
}

packet! {
    /// `ClientboundShowDialogPacket.CONTEXT_FREE_STREAM_CODEC`: the whole dialog. The `play` state
    /// can also refer to it by its number.
    pub struct ShowDialog<'a> {
        pub dialog: RawNbt<'a>,
    }
}

packet! {
    /// `ClientboundCodeOfConductPacket`.
    pub struct CodeOfConduct<'a> {
        pub code_of_conduct: McString<'a>,
    }
}
