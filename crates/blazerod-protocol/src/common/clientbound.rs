//! Packets sent by the server.

pub use super::KeepAlive;
use super::{BRAND, wire_enum};
use crate::packet::packet;
use crate::{
    ByteArray, Decode, Encode, Error, Identifier, List, McString, Reader, Rest, TextComponentNbt,
    Uuid, VarInt,
};

/// Limit of a payload of unknown channel.
const MAX_PAYLOAD: usize = 1_048_576;

/// `ClientboundCustomPayloadPacket`.
#[derive(Debug, Clone, PartialEq)]
pub enum CustomPayload<'a> {
    Brand(McString<'a>),
    /// Other channel. Vanilla's `DiscardedPayload` writes no content and its client ignores it: it
    /// is meant for mods.
    Discarded {
        channel: Identifier,
        data: Rest<'a, MAX_PAYLOAD>,
    },
}

impl Encode for CustomPayload<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        match self {
            Self::Brand(brand) => {
                Identifier::parse(BRAND)?.encode(out)?;
                brand.encode(out)
            }
            Self::Discarded { channel, data } => {
                channel.encode(out)?;
                data.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for CustomPayload<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let channel = Identifier::decode(reader)?;
        Ok(match channel.as_str() {
            BRAND => Self::Brand(Decode::decode(reader)?),
            _ => Self::Discarded {
                channel,
                data: Decode::decode(reader)?,
            },
        })
    }
}

packet! {
    /// `ClientboundCustomReportDetailsPacket`.
    pub struct CustomReportDetails<'a> {
        pub details: List<(McString<'a, 128>, McString<'a, 4096>), 32>,
    }
}

packet! {
    /// `ClientboundDisconnectPacket`.
    pub struct Disconnect<'a> {
        pub reason: TextComponentNbt<'a>,
    }
}

packet! {
    /// `ClientboundPingPacket`.
    pub struct Ping {
        pub id: i32,
    }
}

packet! {
    /// `ClientboundPostEffectsPacket`.
    pub struct PostEffects {
        pub post_effects: List<Identifier>,
    }
}

packet! {
    /// `ClientboundResourcePackPopPacket`: `None` removes all packs.
    pub struct ResourcePackPop {
        pub id: Option<Uuid>,
    }
}

packet! {
    /// `ClientboundResourcePackPushPacket`.
    pub struct ResourcePackPush<'a> {
        pub id: Uuid,
        pub url: McString<'a>,
        pub hash: McString<'a, 40>,
        pub required: bool,
        pub prompt: Option<TextComponentNbt<'a>>,
    }
}

wire_enum! {
    /// `ServerLinks.KnownLinkType`.
    KnownLinkType: zero {
        BugReport, CommunityGuidelines, Support, Status, Feedback, Community, Website, Forums,
        News, Announcements
    }
}

/// Label of a link: vanilla's `Either`, true for a known type.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkLabel<'a> {
    Known(KnownLinkType),
    Custom(TextComponentNbt<'a>),
}

impl Encode for LinkLabel<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        match self {
            Self::Known(kind) => {
                true.encode(out)?;
                kind.encode(out)
            }
            Self::Custom(name) => {
                false.encode(out)?;
                name.encode(out)
            }
        }
    }
}

impl<'a> Decode<'a> for LinkLabel<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Ok(if bool::decode(reader)? {
            Self::Known(Decode::decode(reader)?)
        } else {
            Self::Custom(Decode::decode(reader)?)
        })
    }
}

packet! {
    /// `ClientboundServerLinksPacket`.
    pub struct ServerLinks<'a> {
        pub links: List<(LinkLabel<'a>, McString<'a>)>,
    }
}

packet! {
    /// `ClientboundStoreCookiePacket`.
    pub struct StoreCookie<'a> {
        pub key: Identifier,
        pub payload: ByteArray<'a, 5120>,
    }
}

packet! {
    /// `ClientboundTransferPacket`.
    pub struct Transfer<'a> {
        pub host: McString<'a>,
        pub port: VarInt,
        pub properties: List<(McString<'a>, McString<'a>)>,
    }
}

packet! {
    /// The tags of a registry: name, then element numbers.
    pub struct RegistryTags {
        pub registry: Identifier,
        pub tags: List<(Identifier, List<VarInt>)>,
    }
}

packet! {
    /// `ClientboundUpdateTagsPacket`. Since the content is the same for all players, the server
    /// encodes the packet once and reuses the bytes.
    pub struct UpdateTags {
        pub registries: List<RegistryTags>,
    }
}

packet! {
    /// `ClientboundClearDialogPacket`, with no fields.
    pub struct ClearDialog {}
}
