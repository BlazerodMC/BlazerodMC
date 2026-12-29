//! Strings, identifiers, UUIDs, positions, arrays and options.

use blazerod_nbt::Tag;
use std::borrow::Cow;

use crate::codec::{check_length, write_length};
use crate::{Decode, Encode, Error, Reader};

/// Default maximum length of a string, in UTF-16 units.
pub const MAX_STRING_LENGTH: usize = 32767;

/// String of at most `MAX` UTF-16 units (`network/Utf8String`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McString<'a, const MAX: usize = MAX_STRING_LENGTH>(pub Cow<'a, str>);

fn write_string(out: &mut Vec<u8>, value: &str, max: usize) -> Result<(), Error> {
    check_length(value.encode_utf16().count(), max)?;
    // Vanilla's second check (at most 3 bytes per unit) is a given for a `str`.
    write_length(out, value.len(), usize::MAX)?;
    out.extend_from_slice(value.as_bytes());
    Ok(())
}

fn read_string<'a>(reader: &mut Reader<'a>, max: usize) -> Result<Cow<'a, str>, Error> {
    let len = reader.length(max.saturating_mul(3))?;
    let value = decode_utf8(reader.take(len)?);
    check_length(value.encode_utf16().count(), max)?;
    Ok(value)
}

/// Decodes like Java: each invalid sequence becomes U+FFFD. Only difference from `from_utf8_lossy`:
/// an encoded surrogate (`ED A0..BF xx`) gives a single U+FFFD, which changes the counted length.
fn decode_utf8(mut bytes: &[u8]) -> Cow<'_, str> {
    if let Ok(valid) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(valid);
    }
    let mut out = String::new();
    loop {
        let error = match std::str::from_utf8(bytes) {
            Ok(valid) => {
                out.push_str(valid);
                return Cow::Owned(out);
            }
            Err(error) => error,
        };
        let (valid, invalid) = bytes.split_at(error.valid_up_to());
        out.push_str(&String::from_utf8_lossy(valid));
        out.push(char::REPLACEMENT_CHARACTER);
        let skip = match invalid {
            [0xed, 0xa0..=0xbf, 0x80..=0xbf, ..] => 3,
            [0xed, 0xa0..=0xbf, ..] => 2,
            _ => error.error_len().unwrap_or(invalid.len()),
        };
        bytes = &invalid[skip..];
    }
}

impl<const MAX: usize> Encode for McString<'_, MAX> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        write_string(out, &self.0, MAX)
    }
}

impl<'a, const MAX: usize> Decode<'a> for McString<'a, MAX> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        read_string(reader, MAX).map(Self)
    }
}

/// Identifier `namespace:path` (`resources/Identifier`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Identifier(String);

impl Identifier {
    /// Without `:`, or with an empty namespace, the namespace is `minecraft`.
    pub fn parse(value: &str) -> Result<Self, Error> {
        let (namespace, path) = value.split_once(':').unwrap_or(("", value));
        let namespace = if namespace.is_empty() {
            "minecraft"
        } else {
            namespace
        };
        let common = |b: u8| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.');
        if namespace == ".."
            || !namespace.bytes().all(common)
            || !path.bytes().all(|b| common(b) || b == b'/')
        {
            return Err(Error::InvalidIdentifier);
        }
        Ok(Self(format!("{namespace}:{path}")))
    }

    /// The identifier a string tag holds (`Identifier.CODEC`).
    pub fn from_nbt(tag: &Tag) -> Option<Self> {
        match tag {
            Tag::String(value) => Self::parse(&value.to_string_lossy()).ok(),
            _ => None,
        }
    }

    /// Full form `namespace:path`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Encode for Identifier {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        write_string(out, &self.0, MAX_STRING_LENGTH)
    }
}

impl<'a> Decode<'a> for Identifier {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Self::parse(&read_string(reader, MAX_STRING_LENGTH)?)
    }
}

/// Identifier whose text is limited to `MAX` units (`Identifier.streamCodec`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BoundedIdentifier<const MAX: usize>(pub Identifier);

impl<const MAX: usize> Encode for BoundedIdentifier<MAX> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        write_string(out, &self.0.0, MAX)
    }
}

impl<'a, const MAX: usize> Decode<'a> for BoundedIdentifier<MAX> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Identifier::parse(&read_string(reader, MAX)?).map(Self)
    }
}

/// UUID: the 64 most significant bits are transmitted first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Uuid(pub u128);

impl Encode for Uuid {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.0.encode(out)
    }
}

impl<'a> Decode<'a> for Uuid {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        u128::decode(reader).map(Self)
    }
}

/// Block position packed into 64 bits: x (26), z (26), y (12), like `core/BlockPos.asLong`. An
/// out-of-range coordinate is truncated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Encode for BlockPos {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        let x = (self.x as u64 & 0x3ff_ffff) << 38;
        let z = (self.z as u64 & 0x3ff_ffff) << 12;
        (x | z | (self.y as u64 & 0xfff)).encode(out)
    }
}

impl<'a> Decode<'a> for BlockPos {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let packed = i64::decode(reader)?;
        // Arithmetic shifts sign-extend each field.
        Ok(Self {
            x: (packed >> 38) as i32,
            y: (packed << 52 >> 52) as i32,
            z: (packed << 26 >> 38) as i32,
        })
    }
}

/// Bytes prefixed by their length, at most `MAX`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteArray<'a, const MAX: usize = { i32::MAX as usize }>(pub &'a [u8]);

impl<const MAX: usize> Encode for ByteArray<'_, MAX> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        write_length(out, self.0.len(), MAX)?;
        out.extend_from_slice(self.0);
        Ok(())
    }
}

impl<'a, const MAX: usize> Decode<'a> for ByteArray<'a, MAX> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let len = reader.length(MAX)?;
        reader.take(len).map(Self)
    }
}

/// Fixed-size array, without a length prefix.
impl<const N: usize> Encode for [u8; N] {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        out.extend_from_slice(self);
        Ok(())
    }
}

impl<'a, const N: usize> Decode<'a> for [u8; N] {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let bytes = reader.take(N)?;
        bytes.try_into().map_err(|_| Error::UnexpectedEnd)
    }
}

/// Everything that remains of the packet, at most `MAX` bytes, without a length prefix. Only as the
/// last field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rest<'a, const MAX: usize>(pub &'a [u8]);

impl<const MAX: usize> Encode for Rest<'_, MAX> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        check_length(self.0.len(), MAX)?;
        out.extend_from_slice(self.0);
        Ok(())
    }
}

impl<'a, const MAX: usize> Decode<'a> for Rest<'a, MAX> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        check_length(reader.remaining(), MAX)?;
        Ok(Self(reader.rest()))
    }
}

/// Pair without a separator: the entry of a map (`ByteBufCodecs.map`), written as a [`List`] of
/// pairs. The wire order is preserved, repeated keys included.
impl<A: Encode, B: Encode> Encode for (A, B) {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.0.encode(out)?;
        self.1.encode(out)
    }
}

impl<'a, A: Decode<'a>, B: Decode<'a>> Decode<'a> for (A, B) {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Ok((A::decode(reader)?, B::decode(reader)?))
    }
}

/// List prefixed by its element count, at most `MAX`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List<T, const MAX: usize = { i32::MAX as usize }>(pub Vec<T>);

impl<T: Encode, const MAX: usize> Encode for List<T, MAX> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        write_length(out, self.0.len(), MAX)?;
        self.0.iter().try_for_each(|item| item.encode(out))
    }
}

impl<'a, T: Decode<'a>, const MAX: usize> Decode<'a> for List<T, MAX> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let count = reader.length(MAX)?;
        // No reservation based on `count`, which cannot be verified: the vector grows with the
        // elements actually read.
        let mut items = Vec::new();
        for _ in 0..count {
            items.push(T::decode(reader)?);
        }
        Ok(Self(items))
    }
}

impl<T: Encode> Encode for Option<T> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.is_some().encode(out)?;
        self.iter().try_for_each(|value| value.encode(out))
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Option<T> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        bool::decode(reader)?.then(|| T::decode(reader)).transpose()
    }
}

/// For a field too large to sit in every packet of an enum.
impl<T: Encode + ?Sized> Encode for Box<T> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        (**self).encode(out)
    }
}

impl<'a, T: Decode<'a>> Decode<'a> for Box<T> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        T::decode(reader).map(Box::new)
    }
}
