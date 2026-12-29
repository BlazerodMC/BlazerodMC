//! Zero-copy reading, writing into a `Vec<u8>` and numeric types.

use crate::Error;

/// Read cursor over a received buffer.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    /// Number of unread bytes.
    pub fn remaining(&self) -> usize {
        self.data.len()
    }

    /// Reads `len` bytes without copying them.
    pub fn take(&mut self, len: usize) -> Result<&'a [u8], Error> {
        let (head, tail) = self
            .data
            .split_at_checked(len)
            .ok_or(Error::UnexpectedEnd)?;
        self.data = tail;
        Ok(head)
    }

    /// What remains, without advancing.
    pub(crate) fn peek(&self) -> &'a [u8] {
        self.data
    }

    /// Reads all that remains.
    pub fn rest(&mut self) -> &'a [u8] {
        std::mem::take(&mut self.data)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (head, tail) = self.data.split_first_chunk().ok_or(Error::UnexpectedEnd)?;
        self.data = tail;
        Ok(*head)
    }

    /// Groups of 7 bits, least significant first. As in vanilla, the bits that overflow the type
    /// are ignored and non-minimal forms accepted.
    fn var_bits(&mut self, max_bytes: u32) -> Result<u64, Error> {
        let mut value = 0;
        for i in 0..max_bytes {
            let [byte] = self.array()?;
            value |= u64::from(byte & 0x7f) << (7 * i);
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(Error::VarIntTooBig)
    }

    pub fn var_int(&mut self) -> Result<i32, Error> {
        Ok(self.var_bits(5)? as i32)
    }

    pub fn var_long(&mut self) -> Result<i64, Error> {
        Ok(self.var_bits(10)? as i64)
    }

    /// Reads a VarInt prefix bounded by `max`.
    pub(crate) fn length(&mut self, max: usize) -> Result<usize, Error> {
        let len = self.var_int()?;
        let len = usize::try_from(len).map_err(|_| Error::NegativeLength(len))?;
        check_length(len, max)?;
        Ok(len)
    }
}

pub(crate) fn check_length(len: usize, max: usize) -> Result<(), Error> {
    if len > max {
        return Err(Error::TooLong { len, max });
    }
    Ok(())
}

/// Writes a length prefix, limited to what a positive VarInt can carry.
pub(crate) fn write_length(out: &mut Vec<u8>, len: usize, max: usize) -> Result<(), Error> {
    check_length(len, max.min(i32::MAX as usize))?;
    write_var_bits(out, len as u64);
    Ok(())
}

fn write_var_bits(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Writing a value in network format. On error, `out` may contain the start of a value and must be
/// discarded.
pub trait Encode {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error>;
}

/// Reading a value, which can borrow the buffer.
pub trait Decode<'a>: Sized {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error>;
}

/// 32-bit variable-length integer (`network/VarInt`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VarInt(pub i32);

impl Encode for VarInt {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        write_var_bits(out, u64::from(self.0 as u32));
        Ok(())
    }
}

impl<'a> Decode<'a> for VarInt {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        reader.var_int().map(Self)
    }
}

/// 64-bit variable-length integer (`network/VarLong`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VarLong(pub i64);

impl Encode for VarLong {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        write_var_bits(out, self.0 as u64);
        Ok(())
    }
}

impl<'a> Decode<'a> for VarLong {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        reader.var_long().map(Self)
    }
}

impl Encode for bool {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        out.push(u8::from(*self));
        Ok(())
    }
}

impl<'a> Decode<'a> for bool {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        // Vanilla: any non-zero byte means true.
        Ok(u8::decode(reader)? != 0)
    }
}

macro_rules! big_endian {
    ($($t:ty)*) => {$(
        impl Encode for $t {
            fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
                out.extend_from_slice(&self.to_be_bytes());
                Ok(())
            }
        }

        impl<'a> Decode<'a> for $t {
            fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
                reader.array().map(Self::from_be_bytes)
            }
        }
    )*};
}

big_endian!(u8 i8 u16 i16 u32 i32 u64 i64 u128 f32 f64);
