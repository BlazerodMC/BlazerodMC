//! `level_chunk_with_light` and `light_update` (`ClientboundLevelChunkWithLightPacket`,
//! `ClientboundLightUpdatePacket`).
//!
//! The data borrows from the caller: the game state writes its sections and light arrays directly
//! into the send buffer.

use std::borrow::Cow;

use blazerod_data::BlockEntityType;
use blazerod_nbt::Tag;

use crate::codec::write_length;
use crate::{BlockPos, ByteArray, Decode, Encode, Error, Reader, VarInt};

/// Limit of the section bytes (`ClientboundLevelChunkPacketData`).
pub const MAX_CHUNK_DATA: usize = 2 * 1024 * 1024;
/// Size of a `DataLayer`: half a byte per block of a section.
pub const LIGHT_ARRAY_LEN: usize = 2048;
/// `NbtAccounter.defaultQuota`.
const NBT_QUOTA: u64 = 2 * 1024 * 1024;

/// The sections of a chunk in network format, bottom to top.
pub trait SectionBytes {
    /// Appends the bytes to `out`, without a length.
    fn write(&self, out: &mut Vec<u8>);
}

impl SectionBytes for &[u8] {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self);
    }
}

/// Block entity of a chunk (`BlockEntityInfo`).
#[derive(Debug, Clone, PartialEq)]
pub struct BlockEntityInfo {
    /// `x` and `z` within the chunk: `x << 4 | z`.
    pub packed_xz: u8,
    pub y: i16,
    pub kind: BlockEntityType,
    /// A compound, or nothing.
    pub tag: Option<Tag>,
}

/// What follows the position in a block entity: its type, then a compound, or nothing.
fn write_entity(kind: BlockEntityType, tag: Option<&Tag>, out: &mut Vec<u8>) -> Result<(), Error> {
    VarInt(i32::from(kind.id())).encode(out)?;
    if !matches!(tag, None | Some(Tag::Compound(_))) {
        return Err(Error::Nbt(blazerod_nbt::Error::NotCompound));
    }
    blazerod_nbt::write_network(tag, out).map_err(Error::Nbt)
}

fn read_entity(reader: &mut Reader) -> Result<(BlockEntityType, Option<Tag>), Error> {
    let id = reader.var_int()?;
    let kind = u16::try_from(id)
        .ok()
        .and_then(BlockEntityType::from_id)
        .ok_or(Error::UnknownRegistryId(id))?;
    let (tag, len) = blazerod_nbt::read_network(reader.peek(), NBT_QUOTA).map_err(Error::Nbt)?;
    reader.take(len)?;
    if !matches!(tag, None | Some(Tag::Compound(_))) {
        return Err(Error::Nbt(blazerod_nbt::Error::NotCompound));
    }
    Ok((kind, tag))
}

/// `ClientboundBlockEntityDataPacket`: the data of one block entity, as it changes.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockEntityData {
    pub position: BlockPos,
    pub kind: BlockEntityType,
    pub tag: Option<Tag>,
}

impl Encode for BlockEntityData {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.position.encode(out)?;
        write_entity(self.kind, self.tag.as_ref(), out)
    }
}

impl<'a> Decode<'a> for BlockEntityData {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let position = BlockPos::decode(reader)?;
        let (kind, tag) = read_entity(reader)?;
        Ok(Self {
            position,
            kind,
            tag,
        })
    }
}

impl Encode for BlockEntityInfo {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.packed_xz.encode(out)?;
        self.y.encode(out)?;
        write_entity(self.kind, self.tag.as_ref(), out)
    }
}

impl<'a> Decode<'a> for BlockEntityInfo {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let packed_xz = u8::decode(reader)?;
        let y = i16::decode(reader)?;
        let (kind, tag) = read_entity(reader)?;
        Ok(Self {
            packed_xz,
            y,
            kind,
            tag,
        })
    }
}

/// `ClientboundLevelChunkPacketData`. When decoded, `sections` borrows the received bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkData<'a, S = &'a [u8]> {
    /// Identifier of `Heightmap.Types` and words of the heightmap. Vanilla writes them in any order
    /// and accepts any identifier.
    pub heightmaps: Vec<(i32, Cow<'a, [u64]>)>,
    pub sections: S,
    pub block_entities: Cow<'a, [BlockEntityInfo]>,
}

impl<S: SectionBytes> Encode for ChunkData<'_, S> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        write_length(out, self.heightmaps.len(), usize::MAX)?;
        for (kind, words) in &self.heightmaps {
            VarInt(*kind).encode(out)?;
            write_length(out, words.len(), usize::MAX)?;
            out.extend(words.iter().flat_map(|word| word.to_be_bytes()));
        }
        // The length precedes the bytes but is only known afterwards: it is appended at the end and
        // then moved in front of them, without an intermediate buffer.
        let start = out.len();
        self.sections.write(out);
        let len = out.len() - start;
        write_length(out, len, MAX_CHUNK_DATA)?;
        let prefix = out.len() - start - len;
        out[start..].rotate_right(prefix);
        write_length(out, self.block_entities.len(), usize::MAX)?;
        self.block_entities.iter().try_for_each(|e| e.encode(out))
    }
}

impl<'a> Decode<'a> for ChunkData<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        // As in vanilla, a negative number of heightmaps runs no iteration (`ByteBufCodecs.map`).
        let count = reader.var_int()?;
        // No reservation based on the announced counts, here as below.
        let mut heightmaps = Vec::new();
        for _ in 0..count {
            let kind = reader.var_int()?;
            let len = reader.length(reader.remaining() / 8)?;
            let (words, _) = reader.take(len * 8)?.as_chunks();
            let words = words.iter().map(|&w| u64::from_be_bytes(w)).collect();
            heightmaps.push((kind, Cow::Owned(words)));
        }
        let ByteArray::<MAX_CHUNK_DATA>(sections) = Decode::decode(reader)?;
        let count = reader.length(i32::MAX as usize)?;
        let mut block_entities = Vec::new();
        for _ in 0..count {
            block_entities.push(BlockEntityInfo::decode(reader)?);
        }
        Ok(Self {
            heightmaps,
            sections,
            block_entities: Cow::Owned(block_entities),
        })
    }
}

/// A sent light array.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightArray<'a> {
    /// All 4,096 blocks at the same level, from 0 to 15.
    Uniform(u8),
    /// At most [`LIGHT_ARRAY_LEN`] bytes. A vanilla client requires exactly that many.
    Bytes(&'a [u8]),
}

impl Encode for LightArray<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        match *self {
            Self::Uniform(level) => {
                write_length(out, LIGHT_ARRAY_LEN, LIGHT_ARRAY_LEN)?;
                out.resize(out.len() + LIGHT_ARRAY_LEN, (level & 15) * 0x11);
                Ok(())
            }
            Self::Bytes(bytes) => ByteArray::<LIGHT_ARRAY_LEN>(bytes).encode(out),
        }
    }
}

/// `ClientboundLightUpdatePacketData`. Bit `i` of a mask refers to section `i` counted from the one
/// below the world. The masks are `BitSet.toByteArray`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LightData<'a> {
    pub sky_mask: Vec<u8>,
    pub block_mask: Vec<u8>,
    pub empty_sky_mask: Vec<u8>,
    pub empty_block_mask: Vec<u8>,
    /// One array per bit of `sky_mask`, bottom to top.
    pub sky: Vec<LightArray<'a>>,
    pub block: Vec<LightArray<'a>>,
}

fn set_bit(mask: &mut Vec<u8>, index: usize) {
    mask.resize(mask.len().max(index / 8 + 1), 0);
    mask[index / 8] |= 1 << (index % 8);
}

impl<'a> LightData<'a> {
    /// Each iterator starts at the section below the world. `None`: nothing to send for the
    /// section. `Uniform(0)`: empty section, signaled without an array (`DataLayer.isEmpty`).
    #[must_use]
    pub fn from_sections(
        sky: impl IntoIterator<Item = Option<LightArray<'a>>>,
        block: impl IntoIterator<Item = Option<LightArray<'a>>>,
    ) -> Self {
        fn fill<'a>(
            sections: impl IntoIterator<Item = Option<LightArray<'a>>>,
            mask: &mut Vec<u8>,
            empty: &mut Vec<u8>,
            arrays: &mut Vec<LightArray<'a>>,
        ) {
            for (index, section) in sections.into_iter().enumerate() {
                match section {
                    None => {}
                    Some(LightArray::Uniform(0)) => set_bit(empty, index),
                    Some(array) => {
                        set_bit(mask, index);
                        arrays.push(array);
                    }
                }
            }
        }
        let mut data = Self::default();
        fill(
            sky,
            &mut data.sky_mask,
            &mut data.empty_sky_mask,
            &mut data.sky,
        );
        fill(
            block,
            &mut data.block_mask,
            &mut data.empty_block_mask,
            &mut data.block,
        );
        data
    }
}

impl Encode for LightData<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        for mask in [
            &self.sky_mask,
            &self.block_mask,
            &self.empty_sky_mask,
            &self.empty_block_mask,
        ] {
            ByteArray::<{ i32::MAX as usize }>(mask).encode(out)?;
        }
        for arrays in [&self.sky, &self.block] {
            write_length(out, arrays.len(), usize::MAX)?;
            arrays.iter().try_for_each(|array| array.encode(out))?;
        }
        Ok(())
    }
}

impl<'a> Decode<'a> for LightData<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let mask = |reader: &mut Reader<'a>| -> Result<Vec<u8>, Error> {
            let ByteArray::<{ i32::MAX as usize }>(bytes) = Decode::decode(reader)?;
            Ok(bytes.to_vec())
        };
        let arrays = |reader: &mut Reader<'a>| -> Result<Vec<LightArray<'a>>, Error> {
            let count = reader.length(i32::MAX as usize)?;
            let mut arrays = Vec::new();
            for _ in 0..count {
                let ByteArray::<LIGHT_ARRAY_LEN>(bytes) = Decode::decode(reader)?;
                arrays.push(LightArray::Bytes(bytes));
            }
            Ok(arrays)
        };
        Ok(Self {
            sky_mask: mask(reader)?,
            block_mask: mask(reader)?,
            empty_sky_mask: mask(reader)?,
            empty_block_mask: mask(reader)?,
            sky: arrays(reader)?,
            block: arrays(reader)?,
        })
    }
}

/// `ClientboundLevelChunkWithLightPacket`.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelChunkWithLight<'a, S = &'a [u8]> {
    pub x: i32,
    pub z: i32,
    pub chunk: ChunkData<'a, S>,
    pub light: LightData<'a>,
}

impl<S: SectionBytes> Encode for LevelChunkWithLight<'_, S> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        self.x.encode(out)?;
        self.z.encode(out)?;
        self.chunk.encode(out)?;
        self.light.encode(out)
    }
}

impl<'a> Decode<'a> for LevelChunkWithLight<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Ok(Self {
            x: i32::decode(reader)?,
            z: i32::decode(reader)?,
            chunk: Decode::decode(reader)?,
            light: Decode::decode(reader)?,
        })
    }
}

/// `ClientboundLightUpdatePacket`: here the coordinates are VarInts.
#[derive(Debug, Clone, PartialEq)]
pub struct LightUpdate<'a> {
    pub x: i32,
    pub z: i32,
    pub light: LightData<'a>,
}

impl Encode for LightUpdate<'_> {
    fn encode(&self, out: &mut Vec<u8>) -> Result<(), Error> {
        VarInt(self.x).encode(out)?;
        VarInt(self.z).encode(out)?;
        self.light.encode(out)
    }
}

impl<'a> Decode<'a> for LightUpdate<'a> {
    fn decode(reader: &mut Reader<'a>) -> Result<Self, Error> {
        Ok(Self {
            x: reader.var_int()?,
            z: reader.var_int()?,
            light: Decode::decode(reader)?,
        })
    }
}
