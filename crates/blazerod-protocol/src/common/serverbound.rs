//! Packets sent by the client.

pub use super::KeepAlive;
use super::{BRAND, wire_enum};
use crate::packet::packet;
use crate::{
    BoundedIdentifier, Decode, Encode, Error, Identifier, List, McString, Reader, Rest, Uuid,
    VarInt,
};

/// Channel of the mod list.
const MOD_LIST: &str = "minecraft:mod_list";
/// Limit of a payload of unknown channel.
const MAX_PAYLOAD: usize = 32767;
/// Limit, prefix excluded, of a click action payload.
const MAX_CLICK_PAYLOAD: usize = 65536;
/// NBT quota and depth of a click action payload.
const CLICK_QUOTA: u64 = 32768;
const CLICK_DEPTH: usize = 16;

wire_enum! {
    /// `ChatVisiblity`.
    ChatVisibility: wrap { Full, System, Hidden }
}
wire_enum! {
    /// `HumanoidArm`.
    MainHand: zero { Left, Right }
}
wire_enum! {
    /// `ParticleStatus`.
    ParticleStatus: wrap { All, Decreased, Minimal }
}
wire_enum! {
    /// `ServerboundResourcePackPacket.Action`.
    ResourcePackAction: strict {
        SuccessfullyLoaded, Declined, FailedDownload, Accepted, Downloaded, InvalidUrl,
        FailedReload, Discarded
    }
}

packet! {
    /// `ServerboundClientInformationPacket` (`ClientInformation`).
    pub struct ClientInformation<'a> {
        pub language: McString<'a, 16>,
        pub view_distance: i8,
        pub chat_visibility: ChatVisibility,
        pub chat_colors: bool,
        /// Displayed skin parts, one bit each.
        pub model_customisation: u8,
        pub main_hand: MainHand,
        pub text_filtering: bool,
        pub allows_listing: bool,
        pub particle_status: ParticleStatus,
    }
}

packet! {
    /// `ServerboundPongPacket`.
    pub struct Pong {
        pub id: i32,
    }
}

packet! {
    /// `ServerboundResourcePackPacket`.
    pub struct ResourcePack {
        pub id: Uuid,
        pub action: ResourcePackAction,
    }
}

packet! {
    /// `PropertyMap` of a mod, at most 32 properties.
    pub struct ModEntry<'a> {
        pub id: BoundedIdentifier<256>,
        pub properties: List<(BoundedIdentifier<64>, McString<'a, 128>), 32>,
    }
}

/// `ServerboundCustomPayloadPacket`.
#[derive(Debug, Clone, PartialEq)]
pub enum CustomPayload<'a> {
    Brand(McString<'a>),
    ModList(List<ModEntry<'a>, 8192>),
    /// Unknown channel: vanilla ignores the content, kept here.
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
            Self::ModList(mods) => {
                Identifier::parse(MOD_LIST)?.encode(out)?;
                mods.encode(out)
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
            MOD_LIST => Self::ModList(Decode::decode(reader)?),
            _ => Self::Discarded {
                channel,
                data: Decode::decode(reader)?,
            },
        })
    }
}

/// `ServerboundCustomClickActionPacket`. The payload is a network NBT value, `None` for `TAG_End`.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomClickAction<'a> {
    pub id: Identifier,
    pub payload: Option<&'a [u8]>,
}

impl Encode for CustomClickAction<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.id.encode(out)?;
        let payload = self.payload.unwrap_or(&[0]);
        if payload.is_empty() {
            return Err(Error::MissingNbt);
        }
        if payload.len() > MAX_CLICK_PAYLOAD {
            return Err(Error::TooLong {
                len: payload.len(),
                max: MAX_CLICK_PAYLOAD,
            });
        }
        VarInt(payload.len() as i32).encode(out)?;
        out.extend_from_slice(payload);
        Ok(())
    }
}

impl<'a> Decode<'a> for CustomClickAction<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let id = Identifier::decode(reader)?;
        let len = reader.length(MAX_CLICK_PAYLOAD)?;
        let slice = reader.take(len)?;
        let (tag, used) = blazerod_nbt::read_network_limited(slice, CLICK_QUOTA, CLICK_DEPTH)
            .map_err(Error::Nbt)?;
        // Vanilla ignores what follows the value in the slice.
        let payload = tag.map(|_| &slice[..used]);
        Ok(Self { id, payload })
    }
}
