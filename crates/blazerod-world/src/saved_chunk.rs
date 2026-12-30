//! Saved chunk (`world/level/chunk/storage/SerializableChunkData`): [`read`] from the NBT of a
//! region file, [`SavedChunk::write`] to it.
//!
//! What is not handled here (block entities, structures, post-processing, `UpgradeData`,
//! blending, unknown root keys) is kept and rewritten, like what a section contains and is not
//! understood ([`preserved`]).

mod block_entities;
use block_entities::{BlockEntities, local};
mod generating;
pub use generating::bee_nest;
mod preserved;
mod write;

use std::{
    borrow::Cow,
    cell::{Cell, OnceCell},
    sync::Arc,
};

use blazerod_data::{Block, BlockState, ChunkStatus, Fluid, Registry};
use blazerod_nbt::{Compound, JavaString, Tag};

use crate::{
    ChunkPos, Error,
    chunk::Chunk,
    light::{ChunkLight, SectionLight},
    save::check_version,
    section::{Biomes, Blocks, Container, NoiseBiomes, Section},
    ticks::SavedTick,
};
use preserved::{Palette, Preserved};

/// What the dimension and the registries fix.
#[derive(Debug, Clone, Copy)]
pub struct Dimension<'a> {
    /// Multiple of 16.
    pub min_y: i32,
    /// Multiple of 16, non-zero.
    pub height: u16,
    pub sky_light: bool,
    /// The biome registry.
    pub biomes: &'a Registry,
}

impl Dimension<'_> {
    fn sections(&self) -> usize {
        usize::from(self.height / 16)
    }

    fn biome_count(&self) -> u16 {
        self.biomes.entries.len() as u16
    }

    /// The biome of a section without biomes and of an unknown name.
    fn plains(&self) -> u16 {
        self.biomes.id("minecraft:plains").unwrap_or(0)
    }
}

/// What a generated chunk holds besides its blocks when it has only reached the status
/// `terrain`.
#[derive(Debug)]
pub struct Unfinished {
    /// One entry per section.
    pub noise_biomes: Vec<NoiseBiomes>,
    /// Per section, the blocks to update once the chunk is loaded in full, packed as
    /// `ProtoChunk.packOffsetCoordinates`.
    pub post_processing: Vec<Vec<i16>>,
    /// The `structures` of the file, empty for a chunk which has none.
    pub structures: Compound,
}

/// A chunk and what its file contains besides.
#[derive(Debug, Clone)]
pub struct SavedChunk {
    /// Read-only: a block is changed through [`SavedChunk::set_block`].
    chunk: Chunk,
    pub light: ChunkLight,
    pub status: ChunkStatus,
    /// The position its file gave, when it is not the one it was asked at.
    pub misplaced: Option<ChunkPos>,
    /// `LastUpdate`: vanilla puts the game time there at each save.
    pub last_update: i64,
    pub inhabited_time: i64,
    /// `isLightOn`.
    pub light_correct: bool,
    /// One entry per section, or none. Saved as long as the chunk is not `full`.
    pub noise_biomes: Vec<NoiseBiomes>,
    /// `block_ticks`, typed as soon as read: an entry vanilla's codec refuses is dropped, as is one
    /// outside the chunk (`filterTickListForChunk`). Shared, so that handing it over costs nothing.
    block_ticks: Arc<[SavedTick]>,
    fluid_ticks: Arc<[SavedTick<Fluid>]>,
    block_entities: BlockEntities,
    /// The root keys taken back as is or almost: structures,
    /// post-processing, `UpgradeData`, blending, heightmaps, unknown keys.
    pub kept: Compound,
    /// Empty when everything is understood.
    preserved: Vec<Preserved>,
    /// A block has changed since loading.
    modified: bool,
    /// The light read no longer matches the blocks.
    relight: bool,
    /// The blocks of this unfinished chunk are no longer those of its file.
    finished: bool,
}

/// The keys that [`SavedChunk::write`] rebuilds.
const MANAGED: [&str; 12] = [
    "block_entities",
    "block_ticks",
    "fluid_ticks",
    "DataVersion",
    "xPos",
    "yPos",
    "zPos",
    "LastUpdate",
    "InhabitedTime",
    "status",
    "sections",
    "isLightOn",
];

/// The keys of a block section that [`SavedChunk::write`] rebuilds.
const SECTION_KEYS: [&str; 6] = [
    "Y",
    "block_states",
    "biomes",
    "noise_biomes",
    "BlockLight",
    "SkyLight",
];

/// Those of a light-only section, at the edge of the world.
const LIGHT_KEYS: [&str; 3] = ["Y", "BlockLight", "SkyLight"];

/// The `Heightmap.Types` names of the heightmaps of `HeightmapType::ALL`, in its order.
const HEIGHTMAPS: [&str; 4] = [
    "WORLD_SURFACE",
    "OCEAN_FLOOR",
    "MOTION_BLOCKING",
    "MOTION_BLOCKING_NO_LEAVES",
];

fn corrupt(what: &str) -> Error {
    Error::Corrupt(format!("chunk: {what}"))
}

/// `CompoundTag.getIntOr` and `getLongOr`: any number is fine.
fn number(tag: Option<&Tag>) -> Option<i64> {
    Some(match *tag? {
        Tag::Byte(v) => v.into(),
        Tag::Short(v) => v.into(),
        Tag::Int(v) => v.into(),
        Tag::Long(v) => v,
        // `FloatTag.longValue`: `Math.floor`.
        Tag::Float(v) => f64::from(v).floor() as i64,
        Tag::Double(v) => v.floor() as i64,
        _ => return None,
    })
}

/// `getByteOr`: integers are truncated, floats clamped.
fn byte(tag: Option<&Tag>) -> i8 {
    let value = number(tag).unwrap_or(0);
    match tag {
        Some(Tag::Float(_) | Tag::Double(_)) => value.clamp(-128, 127) as i8,
        _ => value as i8,
    }
}

fn compound<'a>(tag: &'a Compound, key: &str) -> Option<&'a Compound> {
    match tag.get(key) {
        Some(Tag::Compound(value)) => Some(value),
        _ => None,
    }
}

fn list<'a>(tag: &'a Compound, key: &str) -> &'a [Tag] {
    match tag.get(key) {
        Some(Tag::List(values)) => values,
        _ => &[],
    }
}

fn compounds<'a>(tag: &'a Compound, key: &str) -> impl Iterator<Item = &'a Compound> {
    list(tag, key).iter().filter_map(|tag| match tag {
        Tag::Compound(value) => Some(value),
        _ => None,
    })
}

/// `Identifier.parse` to look up in a registry: `minecraft` without a namespace.
fn full_name(name: &str) -> String {
    match name.split_once(':') {
        Some(("", path)) => format!("minecraft:{path}"),
        Some(_) => name.to_owned(),
        None => format!("minecraft:{name}"),
    }
}

/// The unknown palette entries of a chunk, logged in one line. Vanilla writes one per container.
#[derive(Default)]
struct Unknown {
    count: Cell<usize>,
    /// A `block_states` entry whose read state does not say everything.
    inexact: Cell<bool>,
    first: OnceCell<String>,
}

impl Unknown {
    fn add(&self, name: Option<&JavaString>) {
        self.count.set(self.count.get() + 1);
        self.first.get_or_init(|| match name {
            Some(name) => name.to_string_lossy(),
            None => "an entry without a name".into(),
        });
    }

    fn log(&self, pos: ChunkPos) {
        if let Some(first) = self.first.get() {
            log::error!(
                "Recoverable errors when loading chunk [{}, {}]: {} unknown palette entries, \
                 first: {first}",
                pos.x,
                pos.z,
                self.count.get()
            );
        }
    }
}

/// A palette entry (`BlockState.CODEC`): a name, or `{id, properties}`. A missing or invalid
/// property takes its default value, and an unknown block becomes air, as in vanilla.
fn block_state(tag: &Tag, unknown: &Unknown) -> u16 {
    let (name, properties) = match tag {
        Tag::String(name) => (Some(name), None),
        Tag::Compound(entry) => match entry.get("id") {
            Some(Tag::String(name)) => (Some(name), compound(entry, "properties")),
            _ => (None, None),
        },
        _ => (None, None),
    };
    let block = name.and_then(|n| Block::from_name(&full_name(&n.to_string_lossy())));
    let Some(block) = block else {
        unknown.add(name);
        unknown.inexact.set(true);
        return Block::AIR.default_state().id();
    };
    let mut state = block.default_state();
    for (name, value) in properties.into_iter().flat_map(Compound::iter) {
        if let Tag::String(value) = value {
            let (name, value) = (name.to_string_lossy(), value.to_string_lossy());
            // `IntegerProperty` reads with `Integer.parseInt`, which accepts `+7` and `007`.
            let value = value.parse::<i32>().map_or(value, |v| v.to_string());
            state = state.with_property(&name, &value).unwrap_or(state);
        }
    }
    if !preserved::is_understood(tag, state) {
        unknown.inexact.set(true);
    }
    state.id()
}

fn biome(tag: &Tag, dimension: &Dimension, unknown: &Unknown) -> u16 {
    let name = match tag {
        Tag::String(name) => Some(name),
        _ => None,
    };
    let id = name.and_then(|n| dimension.biomes.id(&full_name(&n.to_string_lossy())));
    id.unwrap_or_else(|| {
        unknown.add(name);
        dimension.plains()
    })
}

/// The number of elements of a list or an array, without converting them.
fn length(tag: &Tag) -> Option<usize> {
    Some(match tag {
        Tag::List(values) => values.len(),
        Tag::ByteArray(values) => values.len(),
        Tag::IntArray(values) => values.len(),
        Tag::LongArray(values) => values.len(),
        _ => return None,
    })
}

/// The elements of a list or an array (`NbtOps.getStream`).
fn elements(tag: &Tag) -> Option<Cow<'_, [Tag]>> {
    Some(match tag {
        Tag::List(values) => Cow::Borrowed(values),
        Tag::ByteArray(values) => values.iter().map(|&v| Tag::Byte(v)).collect(),
        Tag::IntArray(values) => values.iter().map(|&v| Tag::Int(v)).collect(),
        Tag::LongArray(values) => values.iter().map(|&v| Tag::Long(v)).collect(),
        _ => return None,
    })
}

/// `Codec.LONG_STREAM`, `None` if the value is unreadable. No more than `max` numbers are
/// converted: no container asks for that many.
fn longs(tag: &Tag, max: usize) -> Option<Vec<u64>> {
    fn take<T: Copy>(values: &[T], max: usize, long: impl Fn(T) -> i64) -> Vec<u64> {
        let values = values.iter().take(max);
        values.map(|&v| long(v).cast_unsigned()).collect()
    }
    Some(match tag {
        Tag::LongArray(values) => take(values, max, |v| v),
        Tag::IntArray(values) => take(values, max, i64::from),
        Tag::ByteArray(values) => take(values, max, i64::from),
        Tag::List(values) => {
            let long = |value| number(Some(value)).map(i64::cast_unsigned);
            return values.iter().take(max).map(long).collect();
        }
        _ => return None,
    })
}

/// `{palette, data}` (`PalettedContainer.codec`).
fn container<const LEN: usize, const MIN: u8, const MAX: u8>(
    tag: &Compound,
    registry: u16,
    id: impl Fn(&Tag) -> u16,
) -> Result<Container<LEN, MIN, MAX>, Error> {
    let palette = tag.get("palette");
    // Before converting and translating the entries, whose number comes from the file.
    if let Some(entries) = palette.and_then(length)
        && entries > usize::from(registry)
    {
        return Err(Error::Unsupported(format!(
            "chunk: {entries} palette entries for a registry of {registry}"
        )));
    }
    let palette = palette.and_then(elements);
    let palette = palette.ok_or_else(|| corrupt("missing palette"))?;
    let palette: Vec<u16> = palette.iter().map(id).collect();
    // Optional: an unreadable value counts as absent.
    let words = tag.get("data").and_then(|data| longs(data, LEN + 1));
    let words = words.unwrap_or_default();
    Container::from_packed(&palette, &words, registry)
}

/// A biome container. Vanilla only checks its shape at load: an empty palette or an index outside
/// it only fails on use. These cases are rejected here without being considered corrupted.
fn biome_container<const LEN: usize, const MIN: u8, const MAX: u8>(
    tag: &Compound,
    dimension: &Dimension,
    unknown: &Unknown,
) -> Result<Container<LEN, MIN, MAX>, Error> {
    let count = dimension.biome_count();
    container(tag, count, |t| biome(t, dimension, unknown)).map_err(|error| {
        let Some(palette) = tag.get("palette").and_then(length) else {
            return error;
        };
        let words = tag.get("data").and_then(|data| longs(data, LEN + 1));
        let words = words.map_or(0, |w| w.len());
        // `SimpleBitStorage` rejects a wrong number of words right at reading.
        let bits = palette.next_power_of_two().trailing_zeros().max(MIN.into());
        let fits = palette <= 1 || words == LEN.div_ceil(64 / bits as usize);
        match error {
            Error::Corrupt(message) if fits => Error::Unsupported(message),
            error => error,
        }
    })
}

fn light(section: &Compound, key: &str) -> Result<Option<SectionLight>, Error> {
    let Some(Tag::ByteArray(bytes)) = section.get(key) else {
        return Ok(None);
    };
    let bytes: &[i8; 2048] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| corrupt("DataLayer should be 2048 bytes"))?;
    let bytes = bytes.map(i8::cast_unsigned);
    // A single level: no array, in memory as in the packet (`ARCHITECTURE.md`).
    let first = bytes[0];
    Ok(Some(
        if first >> 4 == first & 15 && bytes == [first; 2048] {
            SectionLight::Uniform(first & 15)
        } else {
            SectionLight::Data(Arc::new(bytes))
        },
    ))
}

/// `PostProcessing` as vanilla rewrites it: a list of `short` per section.
fn post_processing(root: &Compound, sections: usize) -> Result<Tag, Error> {
    let saved = list(root, "PostProcessing");
    let offsets = |tag: Option<&Tag>| match tag {
        Some(Tag::List(values)) => values
            .iter()
            // `getShortOr`: clamped for a float, truncated for an integer.
            .map(|value| {
                let number = number(Some(value)).unwrap_or(0);
                Tag::Short(match value {
                    Tag::Float(_) | Tag::Double(_) => number.clamp(-32768, 32767) as i16,
                    _ => number as i16,
                })
            })
            .collect(),
        _ => Vec::new(),
    };
    if (sections..saved.len()).any(|i| !offsets(saved.get(i)).is_empty()) {
        return Err(corrupt("PostProcessing above the world"));
    }
    let lists = (0..sections).map(|i| Tag::List(offsets(saved.get(i))));
    Ok(Tag::List(lists.collect()))
}

/// The kept keys, with what vanilla writes when they are missing.
fn kept(root: &Compound, sections: usize, full: bool) -> Result<Compound, Error> {
    let mut kept = Compound::new();
    for (key, value) in root.iter() {
        let managed = MANAGED.iter().any(|&m| *key == *m);
        // `UpgradeData` is only read if it is a compound.
        if !managed && !(*key == *"UpgradeData" && !matches!(value, Tag::Compound(_))) {
            kept.insert(key.clone(), value.clone());
        }
    }
    let only_compounds =
        |key| Tag::List(compounds(root, key).cloned().map(Tag::Compound).collect());
    // Vanilla moves the entities of a `full` chunk to `entities/`, which does not exist here: they
    // stay in the chunk.
    if !full {
        kept.insert("entities", only_compounds("entities"));
    }
    kept.insert("PostProcessing", post_processing(root, sections)?);
    if compound(root, "structures").is_none() {
        let mut structures = Compound::new();
        structures.insert("starts", Tag::Compound(Compound::new()));
        structures.insert("References", Tag::Compound(Compound::new()));
        kept.insert("structures", Tag::Compound(structures));
    }
    Ok(kept)
}

/// Removes from the kept keys what writing rebuilds identically: the heightmaps the chunk holds,
/// and an empty `PostProcessing`. `early`: before `terrain`, where the presence of a heightmap
/// counts.
fn slim(kept: &Compound, early: bool) -> Compound {
    let mut slim = Compound::new();
    for (key, value) in kept.iter() {
        let value = match value {
            Tag::Compound(maps) if !early && *key == *"Heightmaps" => {
                let others = preserved::rest(maps, &HEIGHTMAPS);
                if others.is_empty() {
                    continue;
                }
                Tag::Compound(others)
            }
            Tag::List(lists) if *key == *"PostProcessing" => {
                let empty = |list: &Tag| matches!(list, Tag::List(l) if l.is_empty());
                if lists.iter().all(empty) {
                    continue;
                }
                value.clone()
            }
            _ => value.clone(),
        };
        slim.insert(key.clone(), value);
    }
    slim
}

/// `SavedTick.codec`: `None` for what it refuses, a block or a fluid which `of` does not know
/// included.
fn saved_tick<T>(tag: &Compound, of: fn(&str) -> Option<T>) -> Option<SavedTick<T>> {
    // `Codec.INT`: `Number.intValue`, which truncates.
    let int = |key| match *tag.get(key)? {
        Tag::Float(v) => Some(v as i32),
        Tag::Double(v) => Some(v as i32),
        _ => number(tag.get(key)).map(|v| v as i32),
    };
    let Some(Tag::String(name)) = tag.get("i") else {
        return None;
    };
    Some(SavedTick {
        kind: of(&full_name(&name.to_string_lossy()))?,
        pos: [int("x")?, int("y")?, int("z")?],
        delay: int("t")?,
        // `TickPriority.byValue`.
        priority: int("p")?.clamp(-3, 3) as i8,
    })
}

/// Those of the list `key` which are in the chunk `pos`.
fn saved_ticks<T>(
    root: &Compound,
    key: &str,
    pos: ChunkPos,
    of: fn(&str) -> Option<T>,
) -> Arc<[SavedTick<T>]> {
    compounds(root, key)
        .filter_map(|tag| saved_tick(tag, of))
        .filter(|tick| (tick.pos[0] >> 4, tick.pos[2] >> 4) == (pos.x, pos.z))
        .collect()
}

impl SavedChunk {
    #[must_use]
    pub fn chunk(&self) -> &Chunk {
        &self.chunk
    }

    /// The block ticks to write.
    #[must_use]
    pub fn block_ticks(&self) -> &Arc<[SavedTick]> {
        &self.block_ticks
    }

    /// The fluid ticks to write.
    #[must_use]
    pub fn fluid_ticks(&self) -> &Arc<[SavedTick<Fluid>]> {
        &self.fluid_ticks
    }

    pub fn set_fluid_ticks(&mut self, ticks: Arc<[SavedTick<Fluid>]>) {
        self.fluid_ticks = ticks;
    }

    pub fn set_block_ticks(&mut self, ticks: Arc<[SavedTick]>) {
        self.block_ticks = ticks;
    }
}

/// Reads the chunk requested at `pos`. A chunk saved elsewhere is moved, as in vanilla.
///
/// # Errors
///
/// [`Error::Unsupported`] for another `DataVersion`, which is not converted, or for a palette that
/// vanilla reads but does not write: nothing is to be regenerated. [`Error::Corrupt`] when vanilla
/// also treats the chunk as absent.
///
/// # Panics
///
/// If `dimension` is not valid (see [`Chunk::new`]).
pub fn read(root: &Compound, pos: ChunkPos, dimension: &Dimension) -> Result<SavedChunk, Error> {
    check_version(number(root.get("DataVersion")).unwrap_or(-1))?;
    let Some(Tag::String(status)) = root.get("status") else {
        return Err(corrupt("missing level data"));
    };
    let status =
        ChunkStatus::from_name(&full_name(&status.to_string_lossy())).unwrap_or(ChunkStatus::EMPTY);
    let int = |key| number(root.get(key)).unwrap_or(0) as i32;
    let (x, z) = (int("xPos"), int("zPos"));
    let misplaced = ((x, z) != (pos.x, pos.z)).then_some(ChunkPos { x, z });
    if misplaced.is_some() {
        log::error!(
            "Chunk file at [{}, {}] is in the wrong location; relocating. (got [{x}, {z}])",
            pos.x,
            pos.z
        );
    }

    let count = dimension.sections();
    let min_section = dimension.min_y >> 4;
    let air = Block::AIR.default_state().id();
    let mut sections: Vec<Option<Arc<Section>>> = vec![None; count];
    let mut noise: Vec<Option<NoiseBiomes>> = vec![None; count];
    let absent = || vec![SectionLight::Absent; count + 2].into_boxed_slice();
    let mut lights = ChunkLight {
        sky: absent(),
        block: absent(),
    };
    let unknown = Unknown::default();
    let mut preserved: Vec<Preserved> = Vec::new();
    for tag in compounds(root, "sections") {
        let y = i32::from(byte(tag.get("Y")));
        let index = usize::try_from(y - min_section).ok();
        let index = index.filter(|&i| i < count);
        // Light goes one section lower and higher than blocks.
        let light_index = usize::try_from(y - min_section + 1).ok();
        let light_index = light_index.filter(|&i| i < count + 2);
        let mut rest = match (index, light_index) {
            (Some(_), _) => preserved::rest(tag, &SECTION_KEYS),
            (None, Some(_)) => preserved::rest(tag, &LIGHT_KEYS),
            // Outside the world, everything is taken back.
            (None, None) => tag.clone(),
        };
        let mut palette = None;
        if light_index.is_some() {
            // The last section of a height wins.
            preserved.retain(|p| p.y != y);
        }
        if let Some(index) = index {
            unknown.inexact.set(false);
            let blocks: Blocks = match compound(tag, "block_states") {
                Some(c) => container(c, BlockState::COUNT, |t| block_state(t, &unknown))?,
                None => Blocks::new(air, BlockState::COUNT),
            };
            if unknown.inexact.get() {
                palette = tag.get("block_states").and_then(Palette::new);
            }
            let before = unknown.count.get();
            let biomes: Biomes = match compound(tag, "biomes") {
                Some(c) => biome_container(c, dimension, &unknown)?,
                None => Biomes::new(dimension.plains(), dimension.biome_count()),
            };
            // Biomes of which one is unknown are taken back as is: nothing changes them.
            if let Some(value) = tag.get("biomes").filter(|_| unknown.count.get() != before) {
                rest.insert("biomes", value.clone());
            }
            sections[index] = Some(Arc::new(Section::from_parts(blocks, biomes)));
            if let Some(c) = compound(tag, "noise_biomes") {
                match biome_container(c, dimension, &unknown) {
                    Ok(biomes) => noise[index] = Some(biomes),
                    // Vanilla throws away those of a `full` chunk without reading them.
                    Err(Error::Unsupported(_)) if status == ChunkStatus::FULL => {}
                    Err(error) => return Err(error),
                }
            }
        }
        let block = light(tag, "BlockLight")?;
        let sky = light(tag, "SkyLight")?;
        if let Some(index) = light_index {
            if let Some(block) = block {
                lights.block[index] = block;
            }
            if let Some(sky) = sky.filter(|_| dimension.sky_light) {
                lights.sky[index] = sky;
            }
        }
        if !rest.is_empty() || palette.is_some() {
            preserved.push(Preserved {
                y,
                tag: rest,
                blocks: palette,
            });
        }
    }

    unknown.log(pos);
    let kept = kept(root, count, status == ChunkStatus::FULL)?;
    let empty = Arc::new(Section::new(dimension.plains(), dimension.biome_count()));
    let sections: Vec<_> = sections
        .into_iter()
        .map(|s| s.unwrap_or_else(|| empty.clone()))
        .collect();
    let saved = compound(&kept, "Heightmaps");
    let words = HEIGHTMAPS.map(|name| match saved?.get(name) {
        Some(Tag::LongArray(words)) => Some(words.as_slice()),
        _ => None,
    });
    let chunk = Chunk::with_heightmaps(pos, dimension.min_y, sections, words);
    let noise_biomes = if noise.iter().all(Option::is_none) {
        Vec::new()
    } else {
        let default = NoiseBiomes::new(dimension.plains(), dimension.biome_count());
        noise
            .into_iter()
            .map(|n| n.unwrap_or_else(|| default.clone()))
            .collect()
    };
    let kept = slim(&kept, status < ChunkStatus::TERRAIN);
    let block_ticks = saved_ticks(root, "block_ticks", pos, Block::from_name);
    let fluid_ticks = saved_ticks(root, "fluid_ticks", pos, Fluid::from_name);
    Ok(SavedChunk {
        block_ticks,
        fluid_ticks,
        block_entities: BlockEntities::read(compounds(root, "block_entities").cloned()),
        modified: false,
        relight: false,
        finished: false,
        chunk,
        light: lights,
        status,
        misplaced,
        last_update: number(root.get("LastUpdate")).unwrap_or(0),
        inhabited_time: number(root.get("InhabitedTime")).unwrap_or(0),
        light_correct: byte(root.get("isLightOn")) != 0,
        noise_biomes,
        kept,
        preserved,
    })
}

#[cfg(test)]
mod tests {
    use log::Level;

    use super::*;
    use crate::logged;

    #[test]
    fn nothing_is_retained_for_a_chunk_which_is_understood() {
        let dimension = Dimension {
            min_y: 0,
            height: 32,
            sky_light: true,
            biomes: &blazerod_data::synced::WORLDGEN_BIOME.registry,
        };
        let entry = |id| write::block_entry(id);
        let mut states = Compound::new();
        // A name alone, and a state with all its properties.
        let log = Block::OAK_LOG.default_state();
        let log = log.with_property("axis", "x").unwrap();
        states.insert("palette", Tag::List(vec![entry(log.id()), entry(log.id())]));
        states.insert("data", Tag::LongArray(vec![0; 256]));
        let mut section = Compound::new();
        section.insert("Y", Tag::Byte(1));
        section.insert("block_states", Tag::Compound(states));
        let mut root = Compound::new();
        root.insert("DataVersion", Tag::Int(crate::save::DATA_VERSION));
        root.insert("status", Tag::String("full".into()));
        root.insert("sections", Tag::List(vec![Tag::Compound(section)]));
        let pos = ChunkPos { x: 0, z: 0 };
        let saved = read(&root, pos, &dimension).unwrap();
        assert!(saved.preserved.is_empty());
        let written = saved.write(&dimension);
        // What writing rebuilds is not kept, but is indeed written.
        assert!(saved.kept.get("Heightmaps").is_none());
        assert!(saved.kept.get("PostProcessing").is_none());
        let maps = compound(&written, "Heightmaps").map(Compound::len);
        assert_eq!(maps, Some(4));
        assert_eq!(list(&written, "PostProcessing").len(), 2);
        assert!(
            read(&written, pos, &dimension)
                .unwrap()
                .preserved
                .is_empty()
        );
    }

    const ORIGIN: ChunkPos = ChunkPos { x: 0, z: 0 };

    /// Read back, a layer is an array, where the engine says a single level for the same.
    #[test]
    fn a_layer_of_one_level_holds_the_same_as_its_array() {
        let empty = Arc::new(Section::new(0, 1));
        let chunk = Chunk::new(ORIGIN, 0, vec![empty]);
        let light = |layer: SectionLight| {
            let mut light = ChunkLight::absent(1);
            light.sky[0] = layer;
            light
        };
        let array = SectionLight::Data(Arc::new([0x33; 2048]));
        let saved = SavedChunk::new(chunk.clone(), light(array.clone()));
        assert!(saved.has_levels_of(&light(SectionLight::Uniform(3))));
        assert!(!saved.has_levels_of(&light(SectionLight::Uniform(2))));
        assert!(!saved.has_levels_of(&light(SectionLight::Absent)));
        let saved = SavedChunk::new(chunk, light(SectionLight::Uniform(3)));
        assert!(saved.has_levels_of(&light(array)));
    }

    fn two_sections() -> Dimension<'static> {
        Dimension {
            min_y: 0,
            height: 32,
            sky_light: true,
            biomes: &blazerod_data::synced::WORLDGEN_BIOME.registry,
        }
    }

    fn root(status: &str, sections: Vec<Compound>) -> Compound {
        let mut root = Compound::new();
        root.insert("DataVersion", Tag::Int(crate::save::DATA_VERSION));
        root.insert("status", Tag::String(status.into()));
        let sections = sections.into_iter().map(Tag::Compound).collect();
        root.insert("sections", Tag::List(sections));
        root
    }

    /// A section at height 0, of a single block.
    fn filled(name: &str) -> Compound {
        let mut states = Compound::new();
        states.insert("palette", Tag::List(vec![Tag::String(name.into())]));
        let mut section = Compound::new();
        section.insert("Y", Tag::Byte(0));
        section.insert("block_states", Tag::Compound(states));
        section
    }

    fn rewritten(root: &Compound) -> Compound {
        let dimension = two_sections();
        read(root, ORIGIN, &dimension).unwrap().write(&dimension)
    }

    fn first_section(root: &Compound) -> &Compound {
        compounds(root, "sections").next().expect("a section")
    }

    #[test]
    fn a_light_array_of_one_level_is_read_without_it() {
        let dimension = two_sections();
        let mut section = filled("stone");
        let mut mixed = vec![0; 2048];
        mixed[2047] = 1;
        section.insert("SkyLight", Tag::ByteArray(vec![0; 2048]));
        section.insert("BlockLight", Tag::ByteArray(vec![0x77; 2048]));
        let mut other = Compound::new();
        other.insert("Y", Tag::Byte(1));
        other.insert("SkyLight", Tag::ByteArray(mixed));
        // Two different nibbles: not a single level.
        other.insert("BlockLight", Tag::ByteArray(vec![0x10; 2048]));
        let root = root("full", vec![section, other]);
        let saved = read(&root, ORIGIN, &dimension).unwrap();
        assert_eq!(saved.light.sky[1], SectionLight::Uniform(0));
        assert_eq!(saved.light.block[1], SectionLight::Uniform(7));
        assert!(matches!(saved.light.sky[2], SectionLight::Data(_)));
        assert!(matches!(saved.light.block[2], SectionLight::Data(_)));
        let again = saved.write(&dimension);
        let read_again = read(&again, ORIGIN, &dimension).unwrap();
        // The layer of zeros under a dark bottom is not written back.
        let mut expected = saved.light.clone();
        expected.sky[1] = SectionLight::Absent;
        assert_eq!(read_again.light, expected);
        assert_eq!(read_again.write(&dimension), again);
    }

    #[test]
    fn a_layer_of_zeros_is_left_out_where_it_reads_back_the_same() {
        const SECTIONS: usize = 7;
        let dimension = Dimension {
            height: 16 * SECTIONS as u16,
            ..two_sections()
        };
        let empty = Arc::new(Section::new(0, 1));
        let chunk = Chunk::new(ORIGIN, 0, vec![empty; SECTIONS]);
        let dark = || SectionLight::Uniform(0);
        let array = |bottom: u8, rest: u8| {
            let mut data = [rest; 2048];
            data[..128].fill(bottom);
            SectionLight::Data(Arc::new(data))
        };
        let mut light = ChunkLight::absent(SECTIONS);
        // From the bottom up.
        light.sky = [
            dark(),
            array(0x11, 0),
            dark(),
            SectionLight::Absent,
            array(0, 0x11),
            dark(),
            SectionLight::Uniform(15),
            dark(),
            dark(),
        ]
        .into();
        light.block[0] = dark();
        light.block[1] = array(0, 0);
        light.block[2] = SectionLight::Uniform(3);
        light.block[8] = dark();
        let saved = SavedChunk::new(chunk, light.clone());
        let root = saved.write(&dimension);
        let written = |key: &str| -> Vec<i8> {
            let sections = compounds(&root, "sections").filter(|s| s.get(key).is_some());
            sections
                .map(|s| match s.get("Y") {
                    Some(&Tag::Byte(y)) => y,
                    _ => panic!("no Y"),
                })
                .collect()
        };
        // A section `Y` has the layer of index `Y + 1`.
        assert_eq!(written("SkyLight"), [-1, 0, 3, 4, 5, 7]);
        assert_eq!(written("BlockLight"), [0, 1]);
        let read_back = read(&root, ORIGIN, &dimension).unwrap();
        assert_eq!(read_back.light.sky[2], SectionLight::Absent);
        // Neither the file read back nor the one just written is behind the engine.
        assert!(read_back.has_levels_of(&light));
        assert!(saved.has_levels_of(&read_back.light));
    }

    /// Without an unknown property alongside to have the section kept.
    #[test]
    fn a_name_alone_unknown_is_written_back() {
        let dimension = two_sections();
        let section = filled("mod:ore");
        let mut saved = read(&root("full", vec![section.clone()]), ORIGIN, &dimension).unwrap();
        saved.set_block(0, 0, 0, Block::STONE.default_state());
        let written = saved.write(&dimension);
        let states = compound(first_section(&written), "block_states").unwrap();
        let ore = Tag::String("mod:ore".into());
        assert!(list(states, "palette").contains(&ore));
    }

    #[test]
    fn a_post_processing_with_one_list_in_use_is_written_back() {
        let mut saved = root("full", Vec::new());
        let lists = vec![Tag::List(Vec::new()), Tag::List(vec![Tag::Short(7)])];
        saved.insert("PostProcessing", Tag::List(lists.clone()));
        assert_eq!(list(&rewritten(&saved), "PostProcessing"), lists);
    }

    #[test]
    fn heightmaps_of_unknown_name_are_written_back() {
        let mut maps = Compound::new();
        maps.insert("mod:surface", Tag::LongArray(vec![5]));
        let mut saved = root("full", Vec::new());
        saved.insert("Heightmaps", Tag::Compound(maps));
        let written = rewritten(&saved);
        let maps = compound(&written, "Heightmaps").unwrap();
        assert_eq!(maps.get("mod:surface"), Some(&Tag::LongArray(vec![5])));
        assert_eq!(maps.len(), 5);
    }

    /// Before `terrain`, a heightmap is only written if the file had it.
    #[test]
    fn an_early_chunk_keeps_its_heightmaps() {
        let mut maps = Compound::new();
        maps.insert("WORLD_SURFACE", Tag::LongArray(vec![0; 5]));
        let mut saved = root("minecraft:biomes", Vec::new());
        saved.insert("Heightmaps", Tag::Compound(maps));
        let written = rewritten(&saved);
        let maps = compound(&written, "Heightmaps").unwrap();
        assert!(maps.get("WORLD_SURFACE").is_some());
    }

    #[test]
    fn the_last_section_of_a_height_wins() {
        let mut first = filled("mod:ore");
        first.insert("mod:key", Tag::Int(1));
        let written = rewritten(&root("full", vec![first, filled("minecraft:stone")]));
        let section = first_section(&written);
        assert_eq!(section.get("mod:key"), None);
        let states = compound(section, "block_states").unwrap();
        let stone = Tag::String("minecraft:stone".into());
        assert_eq!(list(states, "palette"), [stone]);
    }

    #[test]
    fn what_vanilla_recovers_from_is_logged_once() {
        logged::install();
        let dimension = Dimension {
            min_y: 0,
            height: 32,
            sky_light: true,
            biomes: &blazerod_data::synced::WORLDGEN_BIOME.registry,
        };
        let text = |value: &str| Tag::String(value.into());
        let mut states = Compound::new();
        states.insert("palette", Tag::List(vec![text("mod:a")]));
        let mut biomes = Compound::new();
        biomes.insert("palette", Tag::List(vec![text("mod:b")]));
        let section = |y| {
            let mut section = Compound::new();
            section.insert("Y", Tag::Byte(y));
            section.insert("block_states", Tag::Compound(states.clone()));
            section.insert("biomes", Tag::Compound(biomes.clone()));
            Tag::Compound(section)
        };
        let mut root = Compound::new();
        root.insert("DataVersion", Tag::Int(crate::save::DATA_VERSION));
        root.insert("status", text("full"));
        root.insert("xPos", Tag::Int(9));
        root.insert("sections", Tag::List(vec![section(0), section(1)]));
        read(&root, ChunkPos { x: 1, z: 2 }, &dimension).unwrap();
        logged::assert_logged(
            Level::Error,
            "Chunk file at [1, 2] is in the wrong location; relocating. (got [9, 0])",
        );
        logged::assert_logged(
            Level::Error,
            "Recoverable errors when loading chunk [1, 2]: 4 unknown palette entries, first: mod:a",
        );
        assert_eq!(logged::count(), 2);
    }
}
