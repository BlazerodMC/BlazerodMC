//! Minecraft binary NBT, from `net.minecraft.nbt` (26.4.1).
//!
//! No decompression here; SNBT is in [`snbt`]. The deliberate deviation from vanilla is noted on [`Compound`].

mod compound;
mod mutf8;
mod read;
pub mod snbt;
mod write;

pub use compound::Compound;
pub use mutf8::JavaString;
pub use read::{read_named, read_network, read_network_limited};
pub use write::{write_named, write_network};

/// Network quota (`NbtAccounter.defaultQuota`).
pub const DEFAULT_QUOTA: u64 = 2_097_152;
/// `NbtAccounter.uncompressedQuota`, which vanilla applies only to `level.dat`
/// (`LevelStorageSource`). Chunks, players and saved data are read without limit (`u64::MAX`).
pub const UNCOMPRESSED_QUOTA: u64 = 104_857_600;
/// Maximum number of nested lists and compounds (`NbtAccounter`).
pub const MAX_DEPTH: usize = 512;

/// An NBT value. `TAG_End` is not a value: see [`read_network`].
#[derive(Debug, Clone)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<i8>),
    String(JavaString),
    /// The elements can be of different types: they are then wrapped in `{"": value}` compounds in
    /// binary (`ListTag`).
    List(Vec<Tag>),
    Compound(Compound),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    /// The value of a number, as `Codec.INT` reads it (`Number.intValue`).
    #[must_use]
    pub fn as_int(&self) -> Option<i32> {
        Some(match self {
            Tag::Byte(v) => (*v).into(),
            Tag::Short(v) => (*v).into(),
            Tag::Int(v) => *v,
            Tag::Long(v) => *v as i32,
            Tag::Float(v) => *v as i32,
            Tag::Double(v) => *v as i32,
            _ => return None,
        })
    }

    /// `Number.floatValue`.
    #[must_use]
    pub fn as_float(&self) -> Option<f32> {
        Some(match self {
            Tag::Byte(v) => (*v).into(),
            Tag::Short(v) => (*v).into(),
            Tag::Int(v) => *v as f32,
            Tag::Long(v) => *v as f32,
            Tag::Float(v) => *v,
            Tag::Double(v) => *v as f32,
            _ => return None,
        })
    }

    /// `Number.doubleValue`.
    #[must_use]
    pub fn as_double(&self) -> Option<f64> {
        Some(match self {
            Tag::Byte(v) => (*v).into(),
            Tag::Short(v) => (*v).into(),
            Tag::Int(v) => (*v).into(),
            Tag::Long(v) => *v as f64,
            Tag::Float(v) => (*v).into(),
            Tag::Double(v) => *v,
            _ => return None,
        })
    }

    /// Binary identifier of the type (`TagTypes`).
    pub fn id(&self) -> u8 {
        match self {
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Double(_) => 6,
            Tag::ByteArray(_) => 7,
            Tag::String(_) => 8,
            Tag::List(_) => 9,
            Tag::Compound(_) => 10,
            Tag::IntArray(_) => 11,
            Tag::LongArray(_) => 12,
        }
    }
}

/// Vanilla `equals`: the `record`s `FloatTag` and `DoubleTag` consider all NaNs equal. -0.0 equals
/// 0.0, because `valueOf` only produces 0.0.
impl PartialEq for Tag {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Tag::Byte(a), Tag::Byte(b)) => a == b,
            (Tag::Short(a), Tag::Short(b)) => a == b,
            (Tag::Int(a), Tag::Int(b)) => a == b,
            (Tag::Long(a), Tag::Long(b)) => a == b,
            (Tag::Float(a), Tag::Float(b)) => a == b || (a.is_nan() && b.is_nan()),
            (Tag::Double(a), Tag::Double(b)) => a == b || (a.is_nan() && b.is_nan()),
            (Tag::ByteArray(a), Tag::ByteArray(b)) => a == b,
            (Tag::String(a), Tag::String(b)) => a == b,
            (Tag::List(a), Tag::List(b)) => a == b,
            (Tag::Compound(a), Tag::Compound(b)) => a == b,
            (Tag::IntArray(a), Tag::IntArray(b)) => a == b,
            (Tag::LongArray(a), Tag::LongArray(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Tag {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Truncated data.
    Eof,
    /// Unknown type identifier.
    InvalidType(u8),
    /// Non-empty list of `TAG_End`.
    MissingListType,
    NegativeLength,
    /// Quota exceeded.
    TooBig,
    /// More than [`MAX_DEPTH`] levels.
    TooDeep,
    /// Invalid Modified UTF-8.
    InvalidString,
    /// The root of a named document is not a compound.
    NotCompound,
    /// String of more than 65,535 bytes, impossible to write on the network.
    StringTooLong,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "invalid NBT: {self:?}")
    }
}

impl std::error::Error for Error {}
