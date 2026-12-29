//! NBT carried in its network form, already encoded.

use crate::{Decode, Encode, Error, Reader};

/// A network NBT value (`ByteBufCodecs.tagCodec`), never `TAG_End`, kept as is. `QUOTA` is that of
/// `NbtAccounter`: unlimited by default, like the "trusted" codecs. The structure is checked on
/// decoding, not on encoding, and the meaning of the content never.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawNbt<'a, const QUOTA: u64 = { u64::MAX }>(pub &'a [u8]);

/// Text component, in NBT (`ComponentSerialization`, "trusted" codec). Temporary form, to be
/// replaced by the `blazerod-text` type.
pub type TextComponentNbt<'a> = RawNbt<'a>;

impl<const QUOTA: u64> Encode for RawNbt<'_, QUOTA> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        if matches!(self.0.first(), None | Some(0)) {
            return Err(Error::MissingNbt);
        }
        out.extend_from_slice(self.0);
        Ok(())
    }
}

impl<'a, const QUOTA: u64> Decode<'a> for RawNbt<'a, QUOTA> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let (tag, len) = blazerod_nbt::read_network(reader.peek(), QUOTA).map_err(Error::Nbt)?;
        tag.ok_or(Error::MissingNbt)?;
        reader.take(len).map(Self)
    }
}
