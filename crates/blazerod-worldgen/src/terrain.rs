//! The first step of a chunk (`NoiseChunk`): which blocks are solid and which hold a
//! fluid, from `final_density` and the aquifers. Then the material rule chooses the
//! block of each solid position: stone, ores, grass ([`Terrain::blocks`]).

mod aquifer;
mod carver;
mod extensions;
mod material;
mod surface;

use serde_json::Value;
use std::collections::HashMap;

use crate::{
    biome::{BiomeSource, ChunkBiomes, NoiseBiomes, hash_seed},
    density::{LoadError, Output, Registries, Router, Volume},
    provider::Anchors,
    random::{LegacyRandom, PositionalFactory, RandomSource, XoroshiroRandom},
    structure::ground::Ground,
};
use aquifer::{Aquifer, ChunkAquifer, Fluids};
pub use carver::{Carvers, CarvingMask};
pub use material::{Biome, Rules};
pub use surface::ChunkBlocks;

/// `DimensionType.MIN_Y` and `MAX_Y`.
const MIN_Y: i32 = -2032;
const MAX_Y: i32 = 2031;
/// Below any block: the level of no fluid, and the floor under nothing.
const NO_LEVEL: i32 = MIN_Y << 4;

/// What fills one position after the first step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Substance {
    Air,
    /// Left to the material rules.
    Solid,
    /// [`Terrain::default_fluid`], when it is neither air nor still lava.
    DefaultFluid,
    Lava,
}

/// A block of [`ChunkBlocks`]: an index in [`Rules::blocks`], 0 being air.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Block(pub u16);

/// A block state as written in a datapack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockName {
    pub id: String,
    pub properties: Vec<(String, String)>,
}

impl BlockName {
    fn of(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            properties: Vec::new(),
        }
    }

    /// Whether the state has a fluid (`getFluidState`): water, lava, the plants which
    /// only grow under water and waterlogged states, by default for some.
    fn holds_fluid(&self) -> bool {
        let id = self.id.trim_start_matches("minecraft:");
        let property = self.properties.iter().find(|p| p.0 == "waterlogged");
        if let Some((_, waterlogged)) = property {
            return waterlogged == "true";
        }
        matches!(
            id,
            "water"
                | "lava"
                | "bubble_column"
                | "kelp"
                | "kelp_plant"
                | "seagrass"
                | "tall_seagrass"
                | "conduit"
                | "sea_pickle"
        ) || ["_coral", "_coral_fan", "_coral_wall_fan"]
            .iter()
            .any(|end| id.ends_with(end))
    }

    fn from_json(json: &Value) -> Option<Self> {
        let (id, properties) = match json {
            Value::String(id) => (id.as_str(), None),
            _ => (json.get("id")?.as_str()?, json.get("properties")),
        };
        let properties = match properties {
            Some(properties) => properties
                .as_object()?
                .iter()
                .map(|(key, value)| Some((key.clone(), value.as_str()?.to_owned())))
                .collect::<Option<_>>()?,
            None => Vec::new(),
        };
        let id = if id.contains(':') {
            id.to_owned()
        } else {
            format!("minecraft:{id}")
        };
        // `BlockState.CODEC`: an unknown block is refused, an unknown property or value
        // leaves the default one.
        let default = blazerod_data::Block::from_name(&id)?.default_state();
        let state = properties.iter().fold(default, |state, (name, value)| {
            state.with_property(name, value).unwrap_or(state)
        });
        let properties = if state == default {
            Vec::new()
        } else {
            let owned = |(name, value): (&str, &str)| (name.to_owned(), value.to_owned());
            state.properties().map(owned).collect()
        };
        Some(Self { id, properties })
    }
}

/// The state of a block state as written in a datapack (`BlockState.CODEC`).
pub(crate) fn block_state(json: &Value) -> Option<blazerod_data::BlockState> {
    let block = BlockName::from_json(json)?;
    let default = blazerod_data::Block::from_name(&block.id)?.default_state();
    let mut properties = block.properties.iter();
    properties.try_fold(default, |state, (name, value)| {
        state.with_property(name, value)
    })
}

/// The terrain of one dimension of a world: its noise settings and its seed. A chunk
/// depends on nothing else, so any threads may build chunks in any order.
#[derive(Debug)]
pub struct Terrain {
    router: Router,
    /// The blocks generated: the noise settings within the height of the dimension.
    min_y: i32,
    height: u32,
    default_fluid: BlockName,
    fluids: Fluids,
    aquifer: Option<Aquifer>,
    settings: String,
    seed: i64,
    /// The height of the dimension, and the one vertical anchors resolve against.
    dimension: (i32, u32),
    anchors: Anchors,
    sea_level: i32,
    /// `RandomState.random`, from which the others of the world are drawn.
    random: PositionalFactory,
    ore_random: PositionalFactory,
}

/// The blocks of one chunk.
#[derive(Debug)]
pub struct ChunkTerrain {
    min_y: i32,
    height: u32,
    /// `y` first, then `z`, then `x`.
    blocks: Vec<Substance>,
    fluid_updates: Vec<bool>,
}

impl ChunkTerrain {
    pub fn min_y(&self) -> i32 {
        self.min_y
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    fn index(&self, x: usize, y: i32, z: usize) -> usize {
        assert!(x < 16 && z < 16, "outside the chunk: {x}, {z}");
        let above = y.wrapping_sub(self.min_y) as u32;
        assert!(above < self.height, "outside the generated height: {y}");
        above as usize + (z + x * 16) * self.height as usize
    }

    /// The block at `x` and `z` within the chunk and at the height `y` of the world.
    /// Panics outside the generated blocks.
    pub fn block(&self, x: usize, y: i32, z: usize) -> Substance {
        self.blocks[self.index(x, y, z)]
    }

    /// Whether the fluid there has to be updated once the chunk is loaded.
    pub fn fluid_update(&self, x: usize, y: i32, z: usize) -> bool {
        self.fluid_updates[self.index(x, y, z)]
    }

    /// The height above the highest block of the column that `counts`, `min_y` if none
    /// does: `WORLD_SURFACE_WG` counts all but air, `OCEAN_FLOOR_WG` the blocks which
    /// block motion.
    pub fn height_of(&self, x: usize, z: usize, counts: impl Fn(Substance) -> bool) -> i32 {
        let start = self.index(x, self.min_y, z);
        let column = &self.blocks[start..start + self.height as usize];
        let above = column.iter().rposition(|&block| counts(block));
        self.min_y + above.map_or(0, |y| y as i32 + 1)
    }
}

impl Terrain {
    /// The terrain of the `settings` noise settings, in a dimension whose blocks go from
    /// `min_y` over `height`.
    pub fn new(
        registries: &Registries,
        settings: &str,
        seed: i64,
        min_y: i32,
        height: u32,
    ) -> Result<Self, LoadError> {
        // `DimensionType`: whole sections, at least one, within the heights of a world.
        let top = i64::from(min_y) + i64::from(height);
        if min_y % 16 != 0 || height % 16 != 0 || height == 0 {
            return Err(LoadError("dimension: not made of whole sections".into()));
        }
        if min_y < MIN_Y || top > i64::from(MAX_Y) + 1 {
            return Err(LoadError(
                "dimension: outside the heights of a world".into(),
            ));
        }
        let dimension = Some((min_y, height));
        let router = registries.router_within(settings, seed, dimension)?;
        let json = registries.settings(settings)?;
        let invalid = |what: &str| LoadError(format!("{settings}: {what}"));
        let number = |value: &Value, what| {
            let number = value.as_i64().and_then(|v| i32::try_from(v).ok());
            number.ok_or_else(|| invalid(what))
        };
        let noise_min = number(&json["noise"]["min_y"], "min_y")?;
        let noise_height = number(&json["noise"]["height"], "height")?;
        // `NoiseSettings.guardY`.
        // The density loader has bounded both: their sum cannot overflow.
        if noise_min % 16 != 0 || noise_height % 16 != 0 || noise_min + noise_height > MAX_Y + 1 {
            return Err(invalid("min_y and height do not make whole sections"));
        }
        // `NoiseSettings.clampToHeightAccessor`.
        let (dimension_min, dimension_height) = (min_y, height);
        let top = min_y.saturating_add_unsigned(height);
        let min_y = noise_min.max(min_y);
        let height = (noise_min + noise_height).min(top).saturating_sub(min_y);
        let default_fluid =
            BlockName::from_json(&json["default_fluid"]).ok_or_else(|| invalid("default_fluid"))?;
        let sea_level = number(&json["sea_level"], "sea_level")?;
        let fluids = Fluids::new(&default_fluid, sea_level);
        let legacy = json["legacy_random_source"].as_bool() == Some(true);
        let random = world_random(seed, legacy);
        let smallest = noise_height.min(i32::try_from(dimension_height).unwrap_or(i32::MAX));
        let anchors = Anchors {
            min_y,
            height: smallest,
            sea_level,
        };
        let aquifer = match json.get("aquifers") {
            Some(aquifers) => {
                let function = |key: &str| match aquifers.get(key) {
                    Some(json) => registries.function_within(json, settings, seed, dimension),
                    None => Err(invalid(key)),
                };
                let centres = random.from_hash_of("minecraft:aquifer").fork_positional();
                Some(Aquifer::new(function, centres)?)
            }
            None => None,
        };
        Ok(Self {
            router,
            min_y,
            height: u32::try_from(height).unwrap_or(0),
            default_fluid,
            fluids,
            aquifer,
            settings: settings.to_owned(),
            seed,
            dimension: (dimension_min, dimension_height),
            anchors,
            sea_level,
            random,
            ore_random: random.from_hash_of("minecraft:ore").fork_positional(),
        })
    }

    /// What vertical anchors resolve against.
    pub(crate) fn router(&self) -> &Router {
        &self.router
    }

    pub(crate) fn seed(&self) -> i64 {
        self.seed
    }

    pub(crate) fn anchors(&self) -> Anchors {
        self.anchors
    }

    /// The factory of `WorldGenRegion`'s own generator.
    pub(crate) fn region_random(&self) -> PositionalFactory {
        let mut named = self.random.from_hash_of("minecraft:worldgen_region_random");
        named.fork_positional()
    }

    /// The lowest block of the dimension and how many it has.
    pub(crate) fn height_range(&self) -> (i32, u32) {
        self.dimension
    }

    /// The lowest block generated and how many are: what a `VerticalAnchor` of a
    /// structure resolves against, 128 blocks in the Nether.
    pub(crate) fn generated_range(&self) -> (i32, u32) {
        (self.min_y, self.height)
    }

    pub(crate) fn dimension_height(&self) -> u32 {
        self.dimension.1
    }

    /// Whether `substance` is air, as heightmaps and aquifers ask (`isAir`): a datapack's
    /// default fluid may be `cave_air` or `void_air`.
    pub fn is_air(&self, substance: Substance) -> bool {
        self.fluids.is_air(substance)
    }

    /// The `sea_level` of the noise settings.
    #[must_use]
    pub fn sea_level(&self) -> i32 {
        self.sea_level
    }

    /// The block [`Substance::DefaultFluid`] stands for.
    pub fn default_fluid(&self) -> &BlockName {
        &self.default_fluid
    }

    /// `ServerLevel.findClosestBiome3d` as `locate` asks it: within 6400 blocks of `origin`,
    /// every 32 across and every 64 up and down.
    pub fn closest_biome(
        &self,
        source: &BiomeSource,
        [x, y, z]: [i32; 3],
        allowed: impl Fn(u16) -> bool,
    ) -> Option<([i32; 3], u16)> {
        let (min, height) = (
            self.dimension.0,
            i32::try_from(self.dimension.1).unwrap_or(0),
        );
        let ys = crate::biome::out_from(y, min + 1, min + height, 64);
        source.find_closest(&self.router, [x, z], 6400 / 32, 32, &ys, allowed)
    }

    /// The biomes of blocks which no chunk holds (`BiomeManager.getBiome`). `zoom_seed` is
    /// [`hash_seed`] of the seed of the world.
    #[must_use]
    pub fn block_biomes<'a>(&'a self, source: &'a BiomeSource, zoom_seed: i64) -> BlockBiomes<'a> {
        BlockBiomes {
            terrain: self,
            source,
            zoom_seed,
            quarts: HashMap::new(),
        }
    }

    /// The biomes of the quarts of a chunk over the height of the dimension.
    pub fn noise_biomes(&self, source: &BiomeSource, chunk_x: i32, chunk_z: i32) -> NoiseBiomes {
        let chunk = [chunk_x, chunk_z];
        let (min_quart_y, quarts) = (self.dimension.0 >> 2, self.dimension.1 / 4);
        NoiseBiomes {
            chunk,
            min_quart_y,
            quarts,
            biomes: source.fill(
                &self.router,
                chunk.map(|c| c.wrapping_mul(4)),
                4,
                min_quart_y,
                quarts,
            ),
        }
    }

    /// The biomes of one column of quarts, from the bottom of the dimension up: what
    /// [`Self::noise_biomes`] holds there, without the fifteen other columns of the
    /// chunk. `[x, z]` are quarts.
    #[must_use]
    pub fn biome_column(&self, source: &BiomeSource, column: [i32; 2]) -> Vec<u16> {
        let (min_quart_y, quarts) = (self.dimension.0 >> 2, self.dimension.1 / 4);
        source.fill(&self.router, column, 1, min_quart_y, quarts)
    }

    /// The biomes of the blocks of a chunk, from the [`Self::noise_biomes`] of it and
    /// its neighbours: `around[(z + 1) * 3 + x + 1]` for the offsets `x` and `z`.
    /// Panics if they are not those chunks.
    pub fn biomes(&self, chunk_x: i32, chunk_z: i32, around: [&NoiseBiomes; 9]) -> ChunkBiomes {
        let (min_y, height) = self.dimension;
        ChunkBiomes::zoomed(
            hash_seed(self.seed),
            [chunk_x, chunk_z],
            min_y,
            height,
            around,
        )
    }

    pub fn chunk(&self, chunk_x: i32, chunk_z: i32) -> ChunkTerrain {
        self.first_step(chunk_x, chunk_z, None).0
    }

    /// [`Self::chunk`], with the aquifers of the chunk, which carvers ask again.
    fn first_step(
        &self,
        chunk_x: i32,
        chunk_z: i32,
        ground: Option<&Ground>,
    ) -> (ChunkTerrain, Option<ChunkAquifer<'_>>) {
        let volume = Volume {
            min: [
                chunk_x.wrapping_mul(16),
                self.min_y,
                chunk_z.wrapping_mul(16),
            ],
            size: [16, self.height, 16],
        };
        self.fill(volume, ground)
    }

    /// `ChunkGenerator.getBaseHeight` for `WORLD_SURFACE_WG`: the height above the highest
    /// block the noise puts in a column which is not air, the bottom of the dimension if
    /// there is none. Without carvers and material rule.
    #[must_use]
    pub fn base_height(&self, x: i32, z: i32) -> i32 {
        self.column_height(x, z, |block| !self.is_air(block))
    }

    /// The same for `OCEAN_FLOOR_WG`: above the highest solid block, under any fluid.
    #[must_use]
    pub fn ocean_floor_height(&self, x: i32, z: i32) -> i32 {
        self.column_height(x, z, |block| block == Substance::Solid)
    }

    fn column_height(&self, x: i32, z: i32, counts: impl Fn(Substance) -> bool) -> i32 {
        if self.height == 0 {
            return self.dimension.0;
        }
        let top = self
            .base_column(x, z)
            .iter()
            .rposition(|&block| counts(block));
        top.map_or(self.dimension.0, |y| self.min_y + y as i32 + 1)
    }

    /// `ChunkGenerator.getBaseColumn`: what the noise puts in a column, from the bottom
    /// of the generated blocks up.
    pub(crate) fn base_column(&self, x: i32, z: i32) -> Vec<Substance> {
        if self.height == 0 {
            return Vec::new();
        }
        let volume = Volume {
            min: [x, self.min_y, z],
            size: [1, self.height, 1],
        };
        self.fill(volume, None).0.blocks
    }

    /// The blocks of `volume`, `y` first, then `z`, then `x`.
    fn fill(
        &self,
        volume: Volume,
        ground: Option<&Ground>,
    ) -> (ChunkTerrain, Option<ChunkAquifer<'_>>) {
        let densities = match ground {
            Some(ground) => {
                let added = |block| ground.density(block);
                self.router
                    .fill_shaped(Output::FinalDensity, volume, &added)
            }
            None => self.router.fill(Output::FinalDensity, volume),
        };
        let mut aquifer = self
            .aquifer
            .as_ref()
            .filter(|_| self.height > 0)
            .map(|aquifer| aquifer.chunk(&self.fluids, volume));
        let mut blocks = Vec::with_capacity(densities.len());
        let mut fluid_updates = Vec::with_capacity(densities.len());
        let mut densities = densities.into_iter();
        for x in 0..volume.size[0] as i32 {
            for z in 0..volume.size[2] as i32 {
                for (y, density) in
                    (self.min_y..).zip(densities.by_ref().take(self.height as usize))
                {
                    let block = [volume.min[0] + x, y, volume.min[2] + z];
                    let density = f64::from(density);
                    let (substance, update) = self.substance(&mut aquifer, block, density);
                    blocks.push(substance);
                    let still = matches!(substance, Substance::Air | Substance::Solid);
                    fluid_updates.push(update && !still);
                }
            }
        }
        let terrain = ChunkTerrain {
            min_y: self.min_y,
            height: self.height,
            blocks,
            fluid_updates,
        };
        (terrain, aquifer)
    }

    /// What fills a block of this density, and whether the fluid there may flow.
    fn substance(
        &self,
        aquifer: &mut Option<ChunkAquifer<'_>>,
        block: [i32; 3],
        density: f64,
    ) -> (Substance, bool) {
        match aquifer {
            Some(aquifer) => aquifer.substance(block, density),
            None if density > 0.0 => (Substance::Solid, false),
            None => (self.fluids.global(block[1]).at(block[1]), false),
        }
    }
}

/// `RandomState.random`.
fn world_random(seed: i64, legacy: bool) -> PositionalFactory {
    if legacy {
        LegacyRandom::new(seed).fork_positional()
    } else {
        XoroshiroRandom::new(seed).fork_positional()
    }
}

/// The biomes of blocks which no chunk holds (`BiomeManager.getBiome`), for many blocks close to
/// each other: a quart is computed once, and only if a block asks for it.
pub struct BlockBiomes<'a> {
    terrain: &'a Terrain,
    source: &'a BiomeSource,
    zoom_seed: i64,
    quarts: HashMap<[i32; 3], u16>,
}

impl BlockBiomes<'_> {
    pub fn get(&mut self, [x, y, z]: [i32; 3]) -> Option<u16> {
        let quart @ [x, y, z] = crate::biome::zoom(self.zoom_seed, x, y, z);
        if let Some(&biome) = self.quarts.get(&quart) {
            return Some(biome);
        }
        let found = self.source.fill(&self.terrain.router, [x, z], 1, y, 1);
        let biome = *found.first()?;
        self.quarts.insert(quart, biome);
        Some(biome)
    }

    /// How many quarts have been computed.
    #[must_use]
    pub fn computed(&self) -> usize {
        self.quarts.len()
    }
}
