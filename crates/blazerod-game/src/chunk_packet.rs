//! From a chunk and its light to the `level_chunk_with_light` and `light_update` packets.

use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::Arc;

use blazerod_data::packets::play::clientbound::{LEVEL_CHUNK_WITH_LIGHT, LIGHT_UPDATE};
use blazerod_data::{Block, BlockEntityType};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::{
    BlockEntityInfo, ChunkData, LevelChunkWithLight, LightArray, LightData, LightUpdate,
    SectionBytes,
};
use blazerod_protocol::{Encode, Error, VarInt};
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::heightmap::HeightmapType;
use blazerod_world::light::{ChunkLight, SectionLight};
use blazerod_world::saved_chunk::SavedChunk;
use blazerod_world::section::Section;

use crate::container;

/// The sections of a chunk, written at encoding time.
#[derive(Debug, Clone, Copy)]
struct Sections<'a>(&'a [Arc<Section>]);

impl SectionBytes for Sections<'_> {
    fn write(&self, out: &mut Vec<u8>) {
        self.0.iter().for_each(|section| section.write(out));
    }
}

/// A section outside the mask (`BitSet.toByteArray`, like those of the packet) is not sent; without
/// a mask, all of them are.
fn light_data<'a>(
    light: &'a ChunkLight,
    sky_filter: Option<&[u8]>,
    block_filter: Option<&[u8]>,
) -> LightData<'a> {
    fn arrays<'a>(
        sections: &'a [SectionLight],
        filter: Option<&[u8]>,
    ) -> impl Iterator<Item = Option<LightArray<'a>>> {
        sections.iter().enumerate().map(move |(i, section)| {
            let kept = filter.is_none_or(|f| f.get(i / 8).is_some_and(|b| b >> (i % 8) & 1 != 0));
            match section {
                _ if !kept => None,
                SectionLight::Absent => None,
                SectionLight::Uniform(level) => Some(LightArray::Uniform(*level)),
                SectionLight::Data(data) | SectionLight::Waiting(data) => {
                    Some(LightArray::Bytes(&data[..]))
                }
            }
        })
    }
    LightData::from_sections(
        arrays(&light.sky, sky_filter),
        arrays(&light.block, block_filter),
    )
}

/// The containers, spawners and signs of the chunk, the only block entities there are yet.
/// The client only learns that a container is there, which it draws. Of a spawner it
/// also gets the data, to turn the creature in the cage (`getUpdateTag`). `update`
/// makes it, once for a position however often a file lists it.
pub(crate) fn block_entities(
    chunk: &Chunk,
    saved: &SavedChunk,
    mut update: impl FnMut(&Compound) -> Tag,
) -> Vec<BlockEntityInfo> {
    let height = chunk.sections().len() as i32 * 16;
    let mut seen = HashSet::new();
    let sent = saved.block_entity_positions().filter_map(|[x, y, z]| {
        let inside = (chunk.min_y()..chunk.min_y() + height).contains(&y);
        let block = inside.then(|| chunk.block(x, y, z).block())?;
        if !seen.insert([x, y, z]) {
            return None;
        }
        let (kind, tag) = if block == Block::SPAWNER {
            let kind = BlockEntityType::from_name("minecraft:mob_spawner")?;
            (kind, saved.block_entity(x, y, z).map(&mut update))
        } else if block.name().ends_with("_sign") {
            let kind = if block.name().ends_with("hanging_sign") {
                "minecraft:hanging_sign"
            } else {
                "minecraft:sign"
            };
            let kind = BlockEntityType::from_name(kind)?;
            let held = saved.block_entity(x, y, z)?;
            (kind, Some(sign_update(held)))
        } else {
            (container::kind(block)?, None)
        };
        Some(BlockEntityInfo {
            packed_xz: (x << 4 | z) as u8,
            y: y as i16,
            kind,
            tag,
        })
    });
    sent.collect()
}

/// The text of a sign (`getUpdateTag`), and nothing else of its entry.
fn sign_update(entity: &Compound) -> Tag {
    let mut sent = Compound::new();
    for key in ["front_text", "back_text", "is_waxed"] {
        if let Some(tag) = entity.get(key) {
            sent.insert(key, tag.clone());
        }
    }
    Tag::Compound(sent)
}

/// What `SpawnerBlockEntity` saves of its own, without the list it picks from.
fn spawner_update(entity: &Compound) -> Tag {
    let withheld = [
        "x",
        "y",
        "z",
        "id",
        "keepPacked",
        "components",
        "SpawnPotentials",
    ];
    let mut sent = Compound::new();
    for (key, tag) in entity.iter() {
        if !withheld
            .iter()
            .any(|name| key.as_bytes() == name.as_bytes())
        {
            sent.insert(key.clone(), tag.clone());
        }
    }
    Tag::Compound(sent)
}

/// The packet of a chunk, which borrows its sections, heightmaps and light.
fn level_chunk<'a>(
    chunk: &'a Chunk,
    light: &'a ChunkLight,
    saved: Option<&SavedChunk>,
) -> LevelChunkWithLight<'a, Sections<'a>> {
    let heightmaps = HeightmapType::ALL
        .into_iter()
        .filter(|kind| kind.sent_to_client())
        .map(|kind| {
            let words = Cow::Borrowed(chunk.heightmap(kind).words());
            (i32::from(kind.id()), words)
        });
    LevelChunkWithLight {
        x: chunk.pos().x,
        z: chunk.pos().z,
        chunk: ChunkData {
            heightmaps: heightmaps.collect(),
            sections: Sections(chunk.sections()),
            block_entities: saved
                .map(|saved| block_entities(chunk, saved, spawner_update))
                .unwrap_or_default()
                .into(),
        },
        light: light_data(light, None, None),
    }
}

/// Appends to `out` the packet body, ID included, ready for framing.
///
/// # Errors
///
/// If the sections exceed the protocol limit.
pub fn encode_level_chunk(
    chunk: &Chunk,
    light: &ChunkLight,
    saved: Option<&SavedChunk>,
    out: &mut Vec<u8>,
) -> Result<(), Error> {
    VarInt(LEVEL_CHUNK_WITH_LIGHT).encode(out)?;
    level_chunk(chunk, light, saved).encode(out)
}

/// Like [`encode_level_chunk`] for `light_update`, limited to the sections of the `sky_filter` and
/// `block_filter` masks (`ClientboundLightUpdatePacketData`): bit `i` refers to entry `i` of
/// `light`.
///
/// # Errors
///
/// Like [`Encode::encode`].
pub fn encode_light_update(
    pos: ChunkPos,
    light: &ChunkLight,
    sky_filter: Option<&[u8]>,
    block_filter: Option<&[u8]>,
    out: &mut Vec<u8>,
) -> Result<(), Error> {
    VarInt(LIGHT_UPDATE).encode(out)?;
    LightUpdate {
        x: pos.x,
        z: pos.z,
        light: light_data(light, sky_filter, block_filter),
    }
    .encode(out)
}
