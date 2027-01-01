//! The chunks of a world, from its generator (`ChunkGenerator`): flat layers, or the
//! noise terrain of `blazerod-worldgen`.
//!
//! A noise chunk is generated to the status `terrain`: blocks, biomes, material rule and
//! carvers. Its features come after, with its neighbours ([`NoiseGenerator::decorate`]).

mod decorate;
mod made;
pub mod schedule;
mod structures;
pub mod templates;
pub mod unfinished;

pub use decorate::Held;

use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::iter;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex, PoisonError};

use blazerod_data::synced::{TAGS, WORLDGEN_BIOME};
use blazerod_data::{Block, BlockState, WORLDGEN};
use blazerod_nbt::{Compound, Tag, read_network};
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::flat::FlatGenerator;
use blazerod_world::saved_chunk::Unfinished;
use blazerod_world::section::{self, Biomes, Blocks, NoiseBiomes as SectionNoiseBiomes, Section};
use blazerod_worldgen::biome::{
    BiomeSource, ChunkBiomes, NoiseBiomes, SourceClimates, hash_seed, quantize, squared_distance,
};
use blazerod_worldgen::density::{Function, Registries};
use blazerod_worldgen::feature::Features;
use blazerod_worldgen::structure::{Placement, Structure, StructureState, Structures, nbt};
use blazerod_worldgen::terrain::{Biome, Carvers, ChunkBlocks, Rules, Terrain};
use serde_json::{Map, Value};

use crate::game::OVERWORLD;
use crate::map::preview::preview;
use crate::map::{MapData, PIXELS};

/// How many chunks of noise biomes are kept: the chunks around a chunk need them too.
const KEPT_BIOMES: usize = 4096;

/// The heights of a dimension and whether it has a sky: what its chunks are lit, saved
/// and read back with (`dimension_type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub min_y: i32,
    pub height: u16,
    pub sky_light: bool,
}

impl Shape {
    pub const OVERWORLD: Self = Self {
        min_y: -64,
        height: 384,
        sky_light: true,
    };
    pub const NETHER: Self = Self {
        min_y: 0,
        height: 256,
        sky_light: false,
    };
    pub const END: Self = Self {
        min_y: 0,
        height: 256,
        sky_light: true,
    };
}

/// Makes the chunks of a world. A chunk depends on its position only, so that any thread
/// may generate chunks in any order.
pub trait Generator: Send + Sync {
    /// The chunk, and what its file holds besides if it is not finished.
    fn generate(&self, pos: ChunkPos) -> (Chunk, Option<Arc<Unfinished>>);

    /// The shape of the dimension these chunks are of.
    fn shape(&self) -> Shape {
        Shape::OVERWORLD
    }

    /// [`Self::generate`] in a world part of which is saved already.
    fn generate_beside(&self, pos: ChunkPos, _: Stored<'_>) -> (Chunk, Option<Arc<Unfinished>>) {
        self.generate(pos)
    }

    /// The chunks for whose `structures` decorations have made something since the last
    /// call, which they could not write there.
    fn take_made(&self) -> Vec<ChunkPos> {
        Vec::new()
    }

    /// All the chunks for which something is still to be written.
    fn made_chunks(&self) -> Vec<ChunkPos> {
        Vec::new()
    }

    /// Whether something is kept for the chunk `pos`, asked before its file is read.
    fn keeps_made(&self, _: ChunkPos) -> bool {
        false
    }

    /// Writes it into the `structures` of the chunk `pos`, and says how much there is.
    fn write_made(&self, _: ChunkPos, _: &mut Compound) -> usize {
        0
    }

    /// The file of `pos` has the first `written` of it: they are not kept.
    fn forget_made(&self, _: ChunkPos, _written: usize) {}
}

/// The `structures` of a chunk which is saved, none for one which is not.
pub type Stored<'a> = &'a dyn Fn(ChunkPos) -> Option<Compound>;

impl Generator for FlatGenerator {
    fn generate(&self, pos: ChunkPos) -> (Chunk, Option<Arc<Unfinished>>) {
        (FlatGenerator::generate(self, pos), None)
    }
}

impl<G: Generator> Generator for Arc<G> {
    fn generate(&self, pos: ChunkPos) -> (Chunk, Option<Arc<Unfinished>>) {
        G::generate(self, pos)
    }

    fn generate_beside(
        &self,
        pos: ChunkPos,
        stored: Stored<'_>,
    ) -> (Chunk, Option<Arc<Unfinished>>) {
        G::generate_beside(self, pos, stored)
    }

    fn shape(&self) -> Shape {
        G::shape(self)
    }

    fn take_made(&self) -> Vec<ChunkPos> {
        G::take_made(self)
    }

    fn made_chunks(&self) -> Vec<ChunkPos> {
        G::made_chunks(self)
    }

    fn keeps_made(&self, pos: ChunkPos) -> bool {
        G::keeps_made(self, pos)
    }

    fn write_made(&self, pos: ChunkPos, structures: &mut Compound) -> usize {
        G::write_made(self, pos, structures)
    }

    fn forget_made(&self, pos: ChunkPos, written: usize) {
        G::forget_made(self, pos, written);
    }
}

/// The threads which search all the rings at once: half of the processors, as the
/// generation takes, so that the tick and the light keep theirs.
fn ring_threads(processors: usize) -> NonZeroUsize {
    NonZeroUsize::new(processors / 2).unwrap_or(NonZeroUsize::MIN)
}

/// The biomes drawn as water by the outlines of a map, by id.
fn water_on_map_outlines() -> &'static [u16] {
    let biomes = TAGS
        .iter()
        .find(|tags| tags.registry == "minecraft:worldgen/biome");
    biomes
        .and_then(|tags| {
            let tags = tags.tags.iter();
            tags.into_iter()
                .find(|tag| tag.0 == "minecraft:water_on_map_outlines")
        })
        .map_or(&[], |tag| tag.1)
}

/// The `minecraft:noise` generator of an overworld or of a Nether.
pub struct NoiseGenerator {
    /// See [`NoiseGenerator::missing`].
    missing: Vec<String>,
    /// Those of `missing` which are structures.
    missing_structures: Vec<String>,
    seed: i64,
    features: Features,
    terrain: Terrain,
    rules: Rules,
    carvers: Carvers,
    /// The state of each block of `rules`.
    states: Vec<BlockState>,
    source: BiomeSource,
    min_y: i32,
    height: u16,
    sky_light: bool,
    biomes: Mutex<HashMap<[i32; 2], Arc<NoiseBiomes>>>,
    /// What the carvers ask of the chunks around.
    climates: SourceClimates,
    /// `spawn_target` of the noise settings.
    spawn_target: Vec<SpawnTarget>,
    /// `None` in a world made without structures.
    structures: Option<StructureState>,
    /// Where the corridors of mineshafts are whose spawner has been set: a chunk too far
    /// from the start of one to write in its file says it here.
    spawned: Mutex<HashSet<[[i32; 3]; 2]>>,
    made: made::Made,
}

/// A climate where a world may start: the range wanted of each function, in the units of
/// `quantize`.
type SpawnTarget = Vec<(Function, [i64; 2])>;

impl std::fmt::Debug for NoiseGenerator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoiseGenerator").finish_non_exhaustive()
    }
}

/// What the land of these biomes lacks: the feature types which build nothing for want of
/// being written, and the structures which may start in them and start nowhere. Each by name,
/// sorted.
fn missing(
    features: &Features,
    structures: &Structures,
    biomes: &[u16],
) -> (Vec<String>, Vec<String>) {
    let here = |structure: &&Structure| {
        let may = |biome: &u16| structure.biomes.binary_search(biome).is_ok();
        !structure.written && biomes.iter().any(may)
    };
    let absent = structures.structures.iter().filter(here);
    let absent: Vec<String> = absent.map(|s| s.name.clone()).collect();
    let unwritten = features.unwritten().into_iter().map(str::to_owned);
    let mut missing: Vec<String> = unwritten.chain(absent.iter().cloned()).collect();
    missing.sort_unstable();
    missing.dedup();
    (missing, absent)
}

impl NoiseGenerator {
    /// What this dimension's land does not have yet. Empty: it is whole, and may be given to
    /// players, since a chunk carries no mark of what it lacks and is never finished later.
    #[must_use]
    pub fn missing(&self) -> &[String] {
        &self.missing
    }

    /// The structures of vanilla which may start in the biomes of this generator and neither
    /// do nor are said to be [`Self::missing`]: none, unless something switches them off
    /// without saying so.
    ///
    /// # Panics
    ///
    /// If the registries of vanilla cannot be read.
    #[must_use]
    pub fn unaccounted(&self) -> Vec<String> {
        let registries = registries().expect("registries");
        let biomes = biomes().expect("biomes");
        let all = Structures::load(&registries, &biomes).expect("structures");
        let here = self.source.possible_biomes();
        let starts = |name: &str| {
            let Some(state) = &self.structures else {
                return false;
            };
            let structures = state.structures();
            let sets = state.possible_sets().iter();
            let mut entries = sets.flat_map(|&set| &structures.sets[set].entries);
            entries.any(|entry| {
                let structure = &structures.structures[entry.structure];
                structure.name == name && structure.written
            })
        };
        let entries = all.sets.iter().flat_map(|set| &set.entries);
        let may = entries.map(|entry| &all.structures[entry.structure]);
        may.filter(|structure| structure.biomes.iter().any(|b| here.contains(b)))
            .map(|structure| structure.name.clone())
            .filter(|name| !self.missing.contains(name) && !starts(name))
            .collect()
    }

    /// From the entry of a dimension of the overworld's or the Nether's type in a world
    /// whose seed is `seed`, the dimension having `height` blocks from `min_y`. An error
    /// says what the entry holds which cannot be used.
    pub fn new(stem: &Compound, seed: i64, min_y: i32, height: u16) -> Result<Self, String> {
        Self::adjusted(stem, seed, min_y, height, |_| {})
    }

    /// [`Self::new`], with the structures of the datapack changed by `adjust` first.
    fn adjusted(
        stem: &Compound,
        seed: i64,
        min_y: i32,
        height: u16,
        adjust: fn(&mut Structures),
    ) -> Result<Self, String> {
        // The server knows the heights and the sky of this type only.
        if let Some(Tag::Compound(_)) = stem.get("type") {
            return Err("dimension types written in the world are not supported".into());
        }
        let kind = string(stem, "type").unwrap_or_default();
        let shape = match kind.as_str() {
            "minecraft:overworld" => Shape::OVERWORLD,
            "minecraft:the_nether" => Shape::NETHER,
            "minecraft:the_end" => Shape::END,
            _ => return Err(format!("dimension type {kind:?} is not supported")),
        };
        if (min_y, height) != (shape.min_y, shape.height) {
            return Err(format!("{kind} is not {height} blocks from {min_y}"));
        }
        let Some(Tag::Compound(generator)) = stem.get("generator") else {
            return Err("no generator".into());
        };
        if string(generator, "type").as_deref() != Some("minecraft:noise") {
            return Err("the generator is not minecraft:noise".into());
        }
        let Some(settings) = string(generator, "settings") else {
            return Err("noise settings written in the world are not supported".into());
        };
        let Some(source) = generator.get("biome_source") else {
            return Err("no biome_source".into());
        };
        let registries = registries()?;
        let biomes = biomes()?;
        let failed = |error| format!("{error}");
        let source = BiomeSource::from_json(&registries, &json(source)?, &biomes);
        let source = source.map_err(failed)?;
        let terrain = Terrain::new(&registries, &settings, seed, min_y, height.into());
        let terrain = terrain.map_err(failed)?;
        let rules = terrain.rules(&registries, &biomes).map_err(failed)?;
        let carvers = terrain.carvers(&registries, &biomes).map_err(failed)?;
        let states = rules.blocks().iter().map(|block| {
            let unknown = || format!("unknown block state of {}", block.id);
            let state = Block::from_name(&block.id).ok_or_else(unknown)?;
            let mut properties = block.properties.iter();
            properties.try_fold(state.default_state(), |state, (name, value)| {
                state.with_property(name, value).ok_or_else(unknown)
            })
        });
        let spawn_target = spawn_target(&registries, &settings, seed)?;
        let mut structures = Structures::load(&registries, &biomes).map_err(failed)?;
        adjust(&mut structures);
        let pooled = structures.pools.features();
        let features = terrain.features_with(&registries, &biomes, &source, &pooled);
        let features = features.map_err(failed)?;
        let (missing, missing_structures) =
            missing(&features, &structures, &source.possible_biomes());
        let mut generator = Self {
            missing,
            missing_structures,
            seed,
            features,
            spawn_target,
            states: states.collect::<Result<_, _>>()?,
            terrain,
            rules,
            carvers,
            source,
            min_y,
            height,
            sky_light: shape.sky_light,
            biomes: Mutex::default(),
            climates: SourceClimates::default(),
            structures: None,
            spawned: Mutex::default(),
            made: made::Made::default(),
        };
        let origin = generator.spawn_origin();
        // The rings of the strongholds take long: each is searched for when a chunk near it
        // is made, and all at once by the first `/locate`, while the server runs.
        // No ring is computed for what is not written.
        let state = generator.terrain.structures(
            structures::state(structures),
            &generator.source,
            [origin.x, origin.z],
            ring_threads(std::thread::available_parallelism().map_or(1, NonZeroUsize::get)),
        );
        generator.structures = Some(state);
        Ok(generator)
    }

    /// For a world whose `generate_structures` is off: no chunk gets a start.
    #[must_use]
    pub fn without_structures(mut self) -> Self {
        self.structures = None;
        // A world made without them does not lack them.
        let absent = std::mem::take(&mut self.missing_structures);
        self.missing.retain(|name| !absent.contains(name));
        self
    }

    /// `ChunkGenerator.getSeaLevel`: the client draws its horizon and its rain by it.
    #[must_use]
    pub fn sea_level(&self) -> i32 {
        self.terrain.sea_level()
    }

    /// `locate biome`: the closest block to `origin` of one of the `wanted` biomes, and
    /// which it is. A biome the source cannot give is not searched for.
    #[must_use]
    pub fn closest_biome(
        &self,
        origin: [i32; 3],
        wanted: &[u16],
    ) -> Option<([i32; 3], &'static str)> {
        let possible = self.source.possible_biomes();
        let wanted: Vec<u16> = possible
            .into_iter()
            .filter(|b| wanted.contains(b))
            .collect();
        if wanted.is_empty() {
            return None;
        }
        let allowed = |biome| wanted.contains(&biome);
        let (position, biome) = self.terrain.closest_biome(&self.source, origin, allowed)?;
        let names = &blazerod_data::synced::WORLDGEN_BIOME.registry.entries;
        Some((position, names.get(usize::from(biome))?))
    }

    /// `locate structure`: the closest to `origin` of the `wanted` structures, as
    /// `ChunkGenerator.findNearestMapStructure`, and which it is. Only those written here
    /// start anywhere.
    #[must_use]
    pub fn closest_structure(
        &self,
        origin: [i32; 3],
        wanted: &[&str],
    ) -> Option<([i32; 3], &'static str)> {
        self.closest_structure_within(origin, wanted, 100, &|_| None)
    }

    /// The same no further than `radius` squares of the grid of each set, in a world part
    /// of which is saved: there a chunk answers by the starts it holds (`StructureCheck`),
    /// not by the seed.
    #[must_use]
    pub fn closest_structure_within(
        &self,
        origin: [i32; 3],
        wanted: &[&str],
        radius: i32,
        stored: Stored<'_>,
    ) -> Option<([i32; 3], &'static str)> {
        self.search_structure(origin, wanted, radius, stored, &mut 0)
    }

    /// [`Self::closest_structure_within`], counting in `tried` the chunks asked for their starts.
    fn search_structure(
        &self,
        origin: [i32; 3],
        wanted: &[&str],
        radius: i32,
        stored: Stored<'_>,
        tried: &mut usize,
    ) -> Option<([i32; 3], &'static str)> {
        let state = self.structures.as_ref()?;
        let structures = state.structures();
        let biomes = self.source.possible_biomes();
        let name = |index: usize| {
            let structure = &structures.structures[index];
            // None of its biomes is in this world: it starts nowhere, and vanilla does
            // not look (`ChunkGeneratorStructureState.generatePositions`).
            if !biomes.iter().any(|b| structure.biomes.contains(b)) {
                return None;
            }
            let name = structure.name.as_str();
            blazerod_data::WORLDGEN
                .iter()
                .filter(|(registry, _)| *registry == "worldgen/structure")
                .flat_map(|(_, entries)| entries.iter())
                .map(|&(known, _)| known)
                .find(|&known| known == name && wanted.contains(&known))
        };
        let asked = |set: usize| {
            let entries = &structures.sets[set].entries;
            entries.iter().any(|e| name(e.structure).is_some())
        };
        // Which of the wanted the set starts in a chunk it may start in.
        let started = |set: usize, chunk: [i32; 2], tried: &mut usize| {
            if !state.is_structure_chunk(set, chunk) {
                return None;
            }
            *tried += 1;
            let [x, z] = chunk;
            if let Some(held) = stored(ChunkPos { x, z }) {
                let mut entries = structures.sets[set].entries.iter();
                entries.find_map(|entry| {
                    name(entry.structure).filter(|name| nbt::has_start(&held, name))
                })
            } else {
                let starts = self.terrain.structure_starts(state, &self.source, chunk);
                starts.iter().find_map(|start| name(start.structure))
            }
        };
        let squared = |position: [i32; 3]| -> f64 {
            let along = |axis| f64::from(position[axis]) - f64::from(origin[axis]);
            (0..3).map(along).map(|d| d * d).sum()
        };
        // The rings first, all of their chunks, however far: the nearest by the middle
        // of the chunk at height 32.
        let mut ringed: Option<([i32; 3], &'static str)> = None;
        let mut spreads = Vec::new();
        for &set in state.possible_sets() {
            if !asked(set) {
                continue;
            }
            let placed = &structures.sets[set];
            match &placed.placement {
                Placement::RandomSpread(spreading, spread) => {
                    spreads.push((set, placed, spreading.salt, *spread));
                }
                Placement::ConcentricRings(..) => {
                    let middle = |[x, z]: [i32; 2]| {
                        let [x, z] = [x, z].map(|c| c.wrapping_mul(16).wrapping_add(8));
                        squared([x, 32, z])
                    };
                    let mut nearest = f64::MAX;
                    let mut first = None;
                    for &chunk in state.ring_positions(set).unwrap_or_default() {
                        if middle(chunk) < nearest
                            && let Some(start) = started(set, chunk, tried)
                        {
                            nearest = middle(chunk);
                            first = Some((placed.placement.locate_pos(chunk), start));
                        }
                    }
                    if let Some(first) = first
                        && ringed.is_none_or(|ringed| squared(first.0) < squared(ringed.0))
                    {
                        ringed = Some(first);
                    }
                }
                Placement::DimensionOrigin => {}
            }
        }
        if spreads.is_empty() {
            return ringed;
        }
        let [x, z] = [origin[0] >> 4, origin[2] >> 4];
        for radius in 0..=radius {
            let mut found: Option<([i32; 3], &'static str)> = None;
            for &(set, placed, salt, spread) in &spreads {
                // The first of the set on this square, in vanilla's order.
                let first = square(radius).find_map(|[dx, dz]| {
                    let sector = [x + spread.spacing * dx, z + spread.spacing * dz];
                    let chunk = spread.potential_chunk(state.seed(), salt, sector);
                    let start = started(set, chunk, tried)?;
                    Some((placed.placement.locate_pos(chunk), start))
                });
                if let Some(first) = first
                    && found.is_none_or(|found| squared(first.0) < squared(found.0))
                {
                    found = Some(first);
                }
            }
            if let Some(found) = found {
                let nearer = ringed.filter(|ringed| squared(ringed.0) <= squared(found.0));
                return nearer.or(Some(found));
            }
        }
        ringed
    }

    /// What a new exploration map of `scale` around `center` shows: the coasts, from the
    /// biomes at sea level.
    #[must_use]
    pub fn preview_map(&self, center: [i32; 2], scale: u8) -> Box<[u8; PIXELS]> {
        let seed = hash_seed(self.seed);
        let water = water_on_map_outlines();
        let level = self.sea_level();
        let center = MapData::new(OVERWORLD, center.map(f64::from), scale).center;
        let mut biomes = self.terrain.block_biomes(&self.source, seed);
        preview(center, scale, |x, z| {
            let biome = biomes.get([x, level, z]);
            biome.is_some_and(|biome| water.contains(&biome))
        })
    }

    /// The chunk around which the first spawn is looked for
    /// (`NoiseBasedChunkGenerator.getOrigin`).
    #[must_use]
    pub fn spawn_origin(&self) -> ChunkPos {
        let [x, z] = if self.spawn_target.is_empty() {
            [0, 0]
        } else {
            self.best_climate()
        };
        ChunkPos {
            x: x >> 4,
            z: z >> 4,
        }
    }

    /// `NoiseSpawnFinder`: the block whose climate is the closest to a spawn target,
    /// searched along two spirals.
    fn best_climate(&self) -> [i32; 2] {
        let fitness = |[x, z]: [i32; 2]| {
            let [quart_x, quart_z] = [x, z].map(|block| block >> 2 << 2);
            let targets = self.spawn_target.iter().map(|target| {
                let distances = target.iter().map(|(function, [min, max])| {
                    let value = quantize(function.sample(quart_x, 0, quart_z));
                    squared_distance(value, (*min, *max))
                });
                distances.sum::<i64>()
            });
            let from_origin = i64::from(x).pow(2) + i64::from(z).pow(2);
            let climate = targets.min().unwrap_or(i64::MAX);
            climate.wrapping_mul(2048 * 2048).wrapping_add(from_origin)
        };
        closest(fitness)
    }

    fn noise_biomes(&self, x: i32, z: i32) -> Arc<NoiseBiomes> {
        let kept = || self.biomes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(biomes) = kept().get(&[x, z]) {
            return biomes.clone();
        }
        // Outside the lock: two threads may compute the same, to the same values.
        let biomes = Arc::new(self.terrain.noise_biomes(&self.source, x, z));
        let mut kept = kept();
        if kept.len() >= KEPT_BIOMES {
            kept.clear();
        }
        kept.insert([x, z], biomes.clone());
        biomes
    }

    fn section(&self, y: i32, blocks: &ChunkBlocks, biomes: &ChunkBiomes) -> (Section, Vec<i16>) {
        let count = WORLDGEN_BIOME.registry.entries.len() as u16;
        let biomes = biomes.section(y);
        let mut contained = Biomes::new(biomes[0], count);
        // Most sections have one biome, and need no more than that.
        if biomes.iter().any(|&biome| biome != biomes[0]) {
            // The order of the writes is that of the palette.
            for x in 0..16 {
                for dy in 0..16 {
                    for z in 0..16 {
                        let index = section::index(x, dy, z);
                        contained.set(index, biomes[index]);
                    }
                }
            }
        }
        let air = Block::AIR.default_state();
        let mut states = Blocks::new(air.id(), BlockState::COUNT);
        let mut post_process = Vec::new();
        let terrain = blocks.terrain();
        let above = y - terrain.min_y();
        if above >= 0 && (above as u32) < terrain.height() {
            let layers = above as usize..above as usize + 16;
            // In the order vanilla writes them, which is that of the palette.
            for x in 0..16 {
                for z in 0..16 {
                    let (column, marks) = blocks.column(x, z);
                    let cells = column[layers.clone()].iter().zip(&marks[layers.clone()]);
                    for (dy, (&block, &mark)) in cells.enumerate().rev() {
                        if block.0 != 0 {
                            let state = self.states[usize::from(block.0)];
                            states.set(section::index(x, dy, z), state.id());
                        }
                        if mark {
                            // `ProtoChunk.packOffsetCoordinates`.
                            post_process.push((x | dy << 4 | z << 8) as i16);
                        }
                    }
                }
            }
        }
        (Section::from_parts(states, contained), post_process)
    }

    /// The noise biomes of one section of a chunk, as its file holds them.
    fn section_noise_biomes(biomes: &NoiseBiomes, y: i32) -> SectionNoiseBiomes {
        let count = WORLDGEN_BIOME.registry.entries.len() as u16;
        let mut section = SectionNoiseBiomes::new(biomes.get(0, y, 0), count);
        for index in 0..64 {
            let [x, z, dy] = [index & 3, index >> 2 & 3, index >> 4].map(|c| c as i32);
            section.set(index, biomes.get(x, y + dy, z));
        }
        section
    }
}

impl Generator for NoiseGenerator {
    fn take_made(&self) -> Vec<ChunkPos> {
        self.made.take_new()
    }

    fn made_chunks(&self) -> Vec<ChunkPos> {
        self.made.chunks()
    }

    fn keeps_made(&self, pos: ChunkPos) -> bool {
        self.made.keeps(pos)
    }

    fn write_made(&self, pos: ChunkPos, structures: &mut Compound) -> usize {
        self.made.write(pos, structures)
    }

    fn forget_made(&self, pos: ChunkPos, written: usize) {
        self.made.forget(pos, written);
    }

    fn shape(&self) -> Shape {
        Shape {
            min_y: self.min_y,
            height: self.height,
            sky_light: self.sky_light,
        }
    }

    fn generate(&self, pos: ChunkPos) -> (Chunk, Option<Arc<Unfinished>>) {
        self.generate_beside(pos, &|_| None)
    }

    fn generate_beside(
        &self,
        pos: ChunkPos,
        stored: Stored<'_>,
    ) -> (Chunk, Option<Arc<Unfinished>>) {
        let around: [Arc<NoiseBiomes>; 9] = std::array::from_fn(|i| {
            self.noise_biomes(pos.x + i as i32 % 3 - 1, pos.z + i as i32 / 3 - 1)
        });
        let own = around[4].clone();
        let around = std::array::from_fn(|i| &*around[i]);
        let biomes = self.terrain.biomes(pos.x, pos.z, around);
        // Carved while the terrain is filled, before the heightmaps of the chunk.
        let mask = self.terrain.carving_mask_kept(
            &self.carvers,
            &self.source,
            &self.climates,
            pos.x,
            pos.z,
        );
        let ground = self.ground(pos, stored);
        let blocks = self.terrain.shaped_blocks(
            &self.rules,
            [pos.x, pos.z],
            &biomes,
            &mask,
            ground.as_ref(),
        );
        let count = i32::from(self.height / 16);
        let mut unfinished = Unfinished {
            noise_biomes: Vec::new(),
            post_processing: Vec::new(),
            structures: self.new_structures(pos, stored),
        };
        let sections = (0..count).map(|i| {
            let y = self.min_y + i * 16;
            let noise = Self::section_noise_biomes(&own, y >> 2);
            unfinished.noise_biomes.push(noise);
            let (section, post_process) = self.section(y, &blocks, &biomes);
            unfinished.post_processing.push(post_process);
            Arc::new(section)
        });
        let chunk = Chunk::new(pos, self.min_y, sections.collect());
        (chunk, Some(Arc::new(unfinished)))
    }
}

/// The registries of the vanilla datapack.
pub(crate) fn registries() -> Result<Registries, String> {
    let registry = |(name, entries): &(&str, &[(&str, &str)])| {
        let entries = entries.iter();
        let entries = entries.map(|(name, json)| ((*name).to_owned(), Value::from(*json)));
        ((*name).to_owned(), Value::Object(entries.collect()))
    };
    let entries = Value::Object(WORLDGEN.iter().map(registry).collect::<Map<_, _>>());
    Registries::from_entries(&entries).map_err(|error| error.to_string())
}

/// The point of the least fitness found by two spirals, a wide and coarse one around the origin,
/// then a fine one around the best of the first. The first of equals is kept.
fn closest(fitness: impl Fn([i32; 2]) -> i64) -> [i32; 2] {
    let mut best = [0, 0];
    for (largest, step) in [(2048.0, 512.0), (512.0, 32.0)] {
        let points = iter::once(best).chain(spiral(best, largest, step));
        best = points.min_by_key(|&point| fitness(point)).unwrap_or(best);
    }
    best
}

/// Points on circles around `centre`, `step` apart from each other and from circle to circle,
/// out to the radius `largest`.
fn spiral(centre: [i32; 2], largest: f32, step: f32) -> impl Iterator<Item = [i32; 2]> {
    // In single precision, but for the sine, the cosine and the end of a turn.
    let turns = iter::successors(Some((0.0_f32, step)), move |&(angle, radius)| {
        let angle = angle + step / radius;
        Some(if f64::from(angle) > TAU {
            (0.0, radius + step)
        } else {
            (angle, radius)
        })
    });
    turns
        .take_while(move |&(_, radius)| radius <= largest)
        .map(move |(angle, radius)| {
            let (sin, cos) = f64::from(angle).sin_cos();
            let [x, z] = [sin, cos].map(|part| (part * f64::from(radius)) as i32);
            [centre[0] + x, centre[1] + z]
        })
}

/// `spawn_target` of these noise settings, with its functions for this seed.
fn spawn_target(
    registries: &Registries,
    settings: &str,
    seed: i64,
) -> Result<Vec<SpawnTarget>, String> {
    let short = |name: &'static str| name.strip_prefix("minecraft:").unwrap_or(name);
    let wanted = settings.strip_prefix("minecraft:").unwrap_or(settings);
    let entry = WORLDGEN
        .iter()
        .filter(|(registry, _)| *registry == "worldgen/noise_settings")
        .flat_map(|(_, entries)| entries.iter())
        .find(|(name, _)| short(name) == wanted);
    let unreadable = || format!("unreadable spawn_target of {settings}");
    let (_, json) = entry.ok_or_else(unreadable)?;
    let json: Value = serde_json::from_str(json).map_err(|_| unreadable())?;
    let points = json.get("spawn_target").and_then(Value::as_array);
    let points = points.ok_or_else(unreadable)?.iter().map(|point| {
        let parameters = point.as_object().ok_or_else(unreadable)?;
        let parameters = parameters.iter().map(|(name, range)| {
            // `Climate.Parameter`: a range, or one value.
            let bounds = match range.as_array().map(Vec::as_slice) {
                Some([min, max]) => [min.as_f64(), max.as_f64()],
                _ => [range.as_f64(); 2],
            };
            let [Some(min), Some(max)] = bounds else {
                return Err(unreadable());
            };
            let function = Value::from(name.as_str());
            let function = registries.function(&function, settings, seed);
            let function = function.map_err(|error| error.to_string())?;
            Ok((function, [min, max].map(|v| quantize(v as f32))))
        });
        parameters.collect()
    });
    points.collect()
}

/// Every biome, in the order of the registry, as the material rule reads it.
fn biomes() -> Result<Vec<Biome>, String> {
    let entries = WORLDGEN_BIOME.registry.entries.iter();
    let biomes = entries.zip(WORLDGEN_BIOME.values).map(|(name, entry)| {
        let unreadable = || format!("unreadable biome {name}");
        let Ok((Some(Tag::Compound(biome)), _)) = read_network(entry.nbt, u64::MAX) else {
            return Err(unreadable());
        };
        let Some(Tag::Float(temperature)) = biome.get("temperature") else {
            return Err(unreadable());
        };
        Ok(Biome {
            name: (*name).to_owned(),
            temperature: *temperature,
            frozen: string(&biome, "temperature_modifier").as_deref() == Some("frozen"),
        })
    });
    biomes.collect()
}

fn string(compound: &Compound, key: &str) -> Option<String> {
    match compound.get(key)? {
        Tag::String(value) => Some(value.to_string_lossy()),
        _ => None,
    }
}

/// The NBT of a world as the JSON the codecs of the datapack read.
fn json(tag: &Tag) -> Result<Value, String> {
    Ok(match tag {
        Tag::Byte(value) => (*value).into(),
        Tag::Short(value) => (*value).into(),
        Tag::Int(value) => (*value).into(),
        Tag::Long(value) => (*value).into(),
        Tag::Float(value) => (*value).into(),
        Tag::Double(value) => (*value).into(),
        Tag::String(value) => value.to_string_lossy().into(),
        Tag::List(values) => values.iter().map(json).collect::<Result<_, _>>()?,
        Tag::Compound(compound) => {
            let entries = compound.iter();
            let entries = entries.map(|(key, value)| Ok((key.to_string_lossy(), json(value)?)));
            Value::Object(entries.collect::<Result<_, String>>()?)
        }
        _ => return Err("an array in the biome source".into()),
    })
}

/// The border of the square of `radius`, in the order `getNearestGeneratedStructure`
/// walks it.
fn square(radius: i32) -> impl Iterator<Item = [i32; 2]> {
    (-radius..=radius).flat_map(move |x| {
        let edge = x.abs() == radius;
        let step = if edge { 1 } else { (2 * radius).max(1) };
        let along = (-radius..=radius).step_by(step as usize);
        along.map(move |z| [x, z])
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_rings_leave_half_of_the_processors_alone() {
        let threads = [1, 2, 3, 4, 20].map(|processors| super::ring_threads(processors).get());
        assert_eq!(threads, [1, 1, 1, 2, 10]);
    }

    use blazerod_nbt::{Compound, Tag};
    use blazerod_world::ChunkPos;

    use super::{Generator, NoiseGenerator, Shape, Structures, biomes, closest, registries};

    fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
        let mut compound = Compound::new();
        for (key, value) in entries {
            compound.insert(key, value);
        }
        compound
    }

    /// The entry of a dimension of this type, of noise.
    fn stem(kind: &str, settings: &str) -> Compound {
        let text = |text: &str| Tag::String(text.into());
        let source = compound([
            ("type", text("minecraft:multi_noise")),
            ("preset", text("minecraft:nether")),
        ]);
        let generator = compound([
            ("type", text("minecraft:noise")),
            ("settings", text(settings)),
            ("biome_source", Tag::Compound(source)),
        ]);
        compound([
            ("type", text(kind)),
            ("generator", Tag::Compound(generator)),
        ])
    }

    /// Every structure of vanilla which may start in the Nether is there or is said to be
    /// missing, and so is every feature type which is not written.
    #[test]
    fn what_the_land_of_the_nether_lacks_is_said() {
        let nether = stem("minecraft:the_nether", "minecraft:nether");
        let generator = NoiseGenerator::new(&nether, 1, 0, 256).unwrap();
        let biomes = biomes().unwrap();
        let structures = Structures::load(&registries().unwrap(), &biomes).unwrap();
        let here = generator.source.possible_biomes();
        let mut found = Vec::new();
        for set in &structures.sets {
            for entry in &set.entries {
                let structure = &structures.structures[entry.structure];
                if !structure.biomes.iter().any(|b| here.contains(b)) {
                    continue;
                }
                found.push(structure.name.as_str());
                let said = generator.missing().contains(&structure.name);
                assert_eq!(said, !structure.written, "{}", structure.name);
            }
        }
        found.sort_unstable();
        let nether_s = [
            "minecraft:bastion_remnant",
            "minecraft:fortress",
            "minecraft:nether_fossil",
            "minecraft:ruined_portal_nether",
        ];
        assert_eq!(found, nether_s);
        for unwritten in generator.features.unwritten() {
            assert!(
                generator.missing().iter().any(|m| m == unwritten),
                "{unwritten}"
            );
        }
    }

    /// The Nether's chunks are 256 high from 0, without a sky: bedrock under and over 128
    /// blocks of land with a sea of lava, air above.
    #[test]
    fn a_nether_is_made_with_its_shape() {
        let nether = stem("minecraft:the_nether", "minecraft:nether");
        let generator = NoiseGenerator::new(&nether, 1, 0, 256).unwrap();
        assert_eq!(generator.shape(), Shape::NETHER);
        let (chunk, unfinished) = generator.generate(ChunkPos { x: 3, z: -5 });
        assert_eq!((chunk.min_y(), chunk.sections().len()), (0, 16));
        assert!(unfinished.is_some());
        let mut lava = 0;
        for x in 0..16 {
            for z in 0..16 {
                let at = |y| chunk.block(x, y, z).block();
                assert_eq!(at(0), blazerod_data::Block::BEDROCK);
                assert_eq!(at(127), blazerod_data::Block::BEDROCK);
                assert!((128..256).all(|y| chunk.block(x, y, z).air()));
                lava += (1..32)
                    .filter(|&y| at(y) == blazerod_data::Block::LAVA)
                    .count();
                assert!((32..127).all(|y| at(y) != blazerod_data::Block::LAVA));
            }
        }
        assert!(lava > 0);
    }

    /// The End's land is made from its stem, and says what it still lacks.
    #[test]
    fn the_end_is_made_and_says_what_it_lacks() {
        let text = |value: &str| Tag::String(value.into());
        let source = compound([("type", text("minecraft:the_end"))]);
        let generator = compound([
            ("type", text("minecraft:noise")),
            ("settings", text("minecraft:end")),
            ("biome_source", Tag::Compound(source)),
        ]);
        let stem = compound([
            ("type", text("minecraft:the_end")),
            ("generator", Tag::Compound(generator)),
        ]);
        let generator = NoiseGenerator::new(&stem, 1, 0, 256).unwrap();
        assert_eq!(generator.shape(), Shape::END);
        let (chunk, _) = generator.generate(ChunkPos { x: 0, z: 0 });
        assert_eq!((chunk.min_y(), chunk.sections().len()), (0, 16));
        let stone =
            (0..128).filter(|&y| chunk.block(8, y, 8).block() == blazerod_data::Block::END_STONE);
        assert!(stone.count() > 0);
        assert!(!generator.missing().is_empty());
    }

    #[test]
    fn a_dimension_of_another_type_or_height_is_refused() {
        let refused = |kind: &str, min_y, height| {
            let stem = stem(kind, "minecraft:nether");
            NoiseGenerator::new(&stem, 1, min_y, height).err().unwrap()
        };
        assert!(refused("minecraft:overworld_caves", -64, 384).contains("not supported"));
        for (min_y, height) in [(-64, 384), (0, 128), (16, 256)] {
            let error = refused("minecraft:the_nether", min_y, height);
            assert!(error.contains("blocks from"), "{error}");
        }
    }

    #[test]
    fn the_first_of_equal_points_is_kept() {
        assert_eq!(closest(|_| 0), [0, 0]);
        // All equal but the origin: the first point of the first spiral.
        assert_eq!(closest(|point| i64::from(point == [0, 0])), [0, 512]);
    }
}
