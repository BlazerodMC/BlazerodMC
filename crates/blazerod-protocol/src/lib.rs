//! Network protocol of Minecraft: Java Edition: basic types, packets, frames and login
//! cryptography.

#![forbid(unsafe_code)]

mod codec;
pub mod commands;
pub mod common;
pub mod configuration;
pub mod cookie;
pub mod crypto;
mod frame;
pub mod handshake;
pub mod legacy;
pub mod login;
mod nbt;
mod packet;
pub mod ping;
pub mod play;
pub mod profile;
pub mod signed_chat;
pub mod status;
mod types;

pub use codec::{Decode, Encode, Reader, VarInt, VarLong};
pub use frame::{
    FrameDecoder, FrameEncoder, KEPT_CAPACITY, MAX_FRAME_LENGTH, MAX_UNCOMPRESSED_LENGTH,
};
pub use nbt::{RawNbt, TextComponentNbt};
pub use types::{
    BlockPos, BoundedIdentifier, ByteArray, Identifier, List, MAX_STRING_LENGTH, McString, Rest,
    Uuid,
};

/// Target version (`version.json` of the jar, `docs/VERSION.md`).
pub const VERSION_NAME: &str = "26.4.1";
/// `protocol_version` of the target version.
pub const PROTOCOL_VERSION: i32 = 779;

/// Data rejected on decoding or encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The buffer ends before the end of the value.
    UnexpectedEnd,
    /// VarInt of more than 5 bytes or VarLong of more than 10.
    VarIntTooBig,
    NegativeLength(i32),
    /// Length or element count above the limit.
    TooLong {
        len: usize,
        max: usize,
    },
    InvalidIdentifier,
    /// Unknown packet ID in this state and direction.
    UnknownPacket(i32),
    /// Bytes remaining after the last field of a packet.
    TrailingBytes(usize),
    UnknownIntent(i32),
    /// Enumeration value that vanilla rejects.
    UnknownVariant(i32),
    /// Rejected NBT.
    Nbt(blazerod_nbt::Error),
    /// `TAG_End` where an NBT value is required.
    MissingNbt,
    /// Frame length encoded on more than 3 bytes.
    FrameLengthTooWide,
    EmptyFrame,
    /// Compressed packet whose announced size is below the threshold.
    BelowThreshold(i32),
    /// The decompressed size differs from the announced size.
    SizeMismatch {
        declared: usize,
        actual: usize,
    },
    /// Identifier absent from a registry.
    UnknownRegistryId(i32),
    /// The id of a component whose value cannot be read here.
    UnreadableComponent(i32),
    /// Command tree with a cycle, or a rank that the root reaches and that refers to nothing.
    InvalidCommandTree,
    /// Invalid zlib stream.
    Zlib,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "protocol error: {self:?}")
    }
}

impl std::error::Error for Error {}
