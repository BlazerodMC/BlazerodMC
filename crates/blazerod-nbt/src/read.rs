//! Reading, with the accounting of `NbtAccounter`.

use crate::{Compound, Error, JavaString, MAX_DEPTH, Tag};

/// Reads a document with a named root (`NbtIo.read`) and returns the number of bytes consumed. As
/// in vanilla, the root name is skipped without being checked.
pub fn read_named(data: &[u8], quota: u64) -> Result<(Compound, usize), Error> {
    let mut reader = Reader::new(data, quota);
    if reader.u8()? != 10 {
        return Err(Error::NotCompound);
    }
    let name_length = u16::from_be_bytes(reader.array()?);
    reader.take(usize::from(name_length))?;
    let root = reader.compound()?;
    Ok((root, data.len() - reader.data.len()))
}

/// Reads a value without a root name (`NbtIo.readAnyTag`, used by `FriendlyByteBuf.readNbt`) and
/// returns the number of bytes consumed. `None` corresponds to a lone `TAG_End`.
pub fn read_network(data: &[u8], quota: u64) -> Result<(Option<Tag>, usize), Error> {
    read_network_limited(data, quota, MAX_DEPTH)
}

/// [`read_network`] with the depth of an `NbtAccounter(quota, maxDepth)`: at most `max_depth`
/// nested lists and compounds.
pub fn read_network_limited(
    data: &[u8],
    quota: u64,
    max_depth: usize,
) -> Result<(Option<Tag>, usize), Error> {
    let mut reader = Reader::new(data, quota);
    reader.max_depth = max_depth;
    let tag = match reader.u8()? {
        0 => None,
        id => Some(reader.payload(id)?),
    };
    Ok((tag, data.len() - reader.data.len()))
}

struct Reader<'a> {
    data: &'a [u8],
    /// Remaining quota bytes.
    quota: u64,
    depth: usize,
    max_depth: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], quota: u64) -> Self {
        Self {
            data,
            quota,
            depth: 0,
            max_depth: MAX_DEPTH,
        }
    }

    fn account(&mut self, bytes: u64) -> Result<(), Error> {
        self.quota = self.quota.checked_sub(bytes).ok_or(Error::TooBig)?;
        Ok(())
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], Error> {
        let (taken, rest) = self.data.split_at_checked(length).ok_or(Error::Eof)?;
        self.data = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        let (taken, rest) = self.data.split_first_chunk().ok_or(Error::Eof)?;
        self.data = rest;
        Ok(*taken)
    }

    fn u8(&mut self) -> Result<u8, Error> {
        Ok(self.array::<1>()?[0])
    }

    fn length(&mut self) -> Result<u32, Error> {
        u32::try_from(i32::from_be_bytes(self.array()?)).map_err(|_| Error::NegativeLength)
    }

    /// Fixed-size value, counted as `cost` quota bytes.
    fn scalar<const N: usize>(&mut self, cost: u64) -> Result<[u8; N], Error> {
        self.account(cost)?;
        self.array()
    }

    /// Values of an array. The announced size is checked against the quota and the remaining data
    /// before any allocation.
    fn values<const N: usize, T>(&mut self, convert: fn([u8; N]) -> T) -> Result<Vec<T>, Error> {
        self.account(24)?;
        let length = self.length()?;
        self.account(u64::from(length) * N as u64)?;
        let size = (length as usize).checked_mul(N).ok_or(Error::Eof)?;
        let (chunks, _) = self.take(size)?.as_chunks::<N>();
        Ok(chunks.iter().map(|&chunk| convert(chunk)).collect())
    }

    fn string(&mut self) -> Result<JavaString, Error> {
        let length = u16::from_be_bytes(self.array()?);
        JavaString::decode(self.take(usize::from(length))?)
    }

    fn payload(&mut self, id: u8) -> Result<Tag, Error> {
        Ok(match id {
            1 => Tag::Byte(i8::from_be_bytes(self.scalar(9)?)),
            2 => Tag::Short(i16::from_be_bytes(self.scalar(10)?)),
            3 => Tag::Int(i32::from_be_bytes(self.scalar(12)?)),
            4 => Tag::Long(i64::from_be_bytes(self.scalar(16)?)),
            // `FloatTag.valueOf` and `DoubleTag.valueOf` replace -0.0 with 0.0.
            5 => {
                let value = f32::from_be_bytes(self.scalar(12)?);
                Tag::Float(if value == 0.0 { 0.0 } else { value })
            }
            6 => {
                let value = f64::from_be_bytes(self.scalar(16)?);
                Tag::Double(if value == 0.0 { 0.0 } else { value })
            }
            7 => Tag::ByteArray(self.values(i8::from_be_bytes)?),
            8 => {
                self.account(36)?;
                let value = self.string()?;
                self.account(2 * value.len_utf16() as u64)?;
                Tag::String(value)
            }
            9 => Tag::List(self.list()?),
            10 => Tag::Compound(self.compound()?),
            11 => Tag::IntArray(self.values(i32::from_be_bytes)?),
            12 => Tag::LongArray(self.values(i64::from_be_bytes)?),
            _ => return Err(Error::InvalidType(id)),
        })
    }

    fn enter(&mut self) -> Result<(), Error> {
        if self.depth >= self.max_depth {
            return Err(Error::TooDeep);
        }
        self.depth += 1;
        Ok(())
    }

    fn list(&mut self) -> Result<Vec<Tag>, Error> {
        self.enter()?;
        self.account(36)?;
        let id = self.u8()?;
        let count = self.length()?;
        if id == 0 && count > 0 {
            return Err(Error::MissingListType);
        }
        self.account(4 * u64::from(count))?;
        // No preallocation: `count` is not reliable.
        let mut list = Vec::new();
        for _ in 0..count {
            list.push(match self.payload(id)? {
                Tag::Compound(compound) => compound.unwrap_element(),
                tag => tag,
            });
        }
        list.shrink_to_fit();
        self.depth -= 1;
        Ok(list)
    }

    fn compound(&mut self) -> Result<Compound, Error> {
        self.enter()?;
        self.account(48)?;
        let mut compound = Compound::new();
        loop {
            let id = self.u8()?;
            if id == 0 {
                break;
            }
            let key = self.string()?;
            self.account(28 + 2 * key.len_utf16() as u64)?;
            // A repeated key replaces the value and does not count the entry again.
            if compound.insert(key, self.payload(id)?).is_none() {
                self.account(36)?;
            }
        }
        compound.shrink_to_fit();
        self.depth -= 1;
        Ok(compound)
    }
}
