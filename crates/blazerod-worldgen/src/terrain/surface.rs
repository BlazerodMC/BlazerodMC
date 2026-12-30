//! The walk down each column which applies the material rule
//! (`ChunkTerrainBuilder.fillColumn` and `MaterialRuleContext`).

use std::{borrow::Cow, ops::Range};

use super::{
    Block, BlockName, CarvingMask, ChunkTerrain, MAX_Y, MIN_Y, NO_LEVEL, Substance, Terrain,
    aquifer::ChunkAquifer,
    extensions::Extensions,
    material::{Biome, Condition, Rule, Rules},
};
use crate::{
    biome::ChunkBiomes,
    climate::Climate,
    density::{LoadError, Output, Registries, Volume},
    noise::{Noise, NoiseStack, PerlinNoise},
    random::RandomSource,
    structure::ground::Ground,
};

const AIR: Block = Block(0);
const DEFAULT_FLUID: Block = Block(1);
const LAVA: Block = Block(2);

/// What `MaterialSystem` and `Biome` draw once for a world.
#[derive(Debug)]
pub(super) struct System {
    surface: NoiseStack<PerlinNoise>,
    secondary: NoiseStack<PerlinNoise>,
    band_offset: NoiseStack<PerlinNoise>,
    /// Indices in [`BANDS`].
    bands: [u8; 192],
    climate: Climate,
    extensions: Extensions,
}

const BANDS: [&str; 7] = [
    "minecraft:terracotta",
    "minecraft:orange_terracotta",
    "minecraft:yellow_terracotta",
    "minecraft:brown_terracotta",
    "minecraft:red_terracotta",
    "minecraft:white_terracotta",
    "minecraft:light_gray_terracotta",
];
const PLAIN: u8 = 0;
const ORANGE: u8 = 1;
const YELLOW: u8 = 2;
const BROWN: u8 = 3;
const RED: u8 = 4;
const WHITE: u8 = 5;
const LIGHT_GRAY: u8 = 6;

/// The clay bands of a world (`MaterialSystem.generateBands`): which of [`BANDS`] each
/// of 192 heights takes. Plain terracotta, then each layer over the ones before it: the
/// orange cells, the yellow, brown and red stripes, the white cells and their edges.
fn bands(random: &mut impl RandomSource) -> [u8; 192] {
    let mut bands = [PLAIN; 192];
    scatter_orange(&mut bands, random);
    // A colour and its narrowest stripe; a stripe is up to two cells wider.
    for (band, narrowest) in [(YELLOW, 1), (BROWN, 2), (RED, 1)] {
        for _ in 0..random.next_int_between(6, 15) {
            let width = narrowest + random.next_int_bounded(3) as usize;
            let from = random.next_int_bounded(192) as usize;
            let to = bands.len().min(from + width);
            bands[from..to].fill(band);
        }
    }
    mark_white(&mut bands, random);
    bands
}

/// Single orange cells up the whole height, with one to five other cells below each.
fn scatter_orange(bands: &mut [u8], random: &mut impl RandomSource) {
    let mut rest = bands;
    while !rest.is_empty() {
        let plain = 1 + random.next_int_bounded(5) as usize;
        let Some([orange, above @ ..]) = std::mem::take(&mut rest).get_mut(plain..) else {
            break;
        };
        *orange = ORANGE;
        rest = above;
    }
}

/// Nine to fifteen white cells from the bottom up, 4 to 19 apart, as far as the height
/// goes. The cell below and the one above may each turn light gray.
fn mark_white(bands: &mut [u8], random: &mut impl RandomSource) {
    let mut height = 0;
    for _ in 0..random.next_int_between(9, 15) {
        let Some((under, [white, over @ ..])) = bands.split_at_mut_checked(height) else {
            break;
        };
        *white = WHITE;
        // The lowest cell is never edged.
        let below = under.iter_mut().skip(1).next_back();
        for edge in [below, over.first_mut()].into_iter().flatten() {
            if random.next_bool() {
                *edge = LIGHT_GRAY;
            }
        }
        height += 4 + random.next_int_bounded(16) as usize;
    }
}

impl System {
    pub fn new(registries: &Registries, terrain: &Terrain) -> Result<Self, LoadError> {
        let noise = |name: &str| {
            let parameters = registries.noise(name);
            let parameters = parameters.ok_or_else(|| LoadError(format!("unknown noise: {name}")));
            Ok::<_, LoadError>(parameters?.create(&mut terrain.random.from_hash_of(name)))
        };
        Ok(Self {
            surface: noise("minecraft:surface")?,
            secondary: noise("minecraft:surface_secondary")?,
            band_offset: noise("minecraft:clay_bands_offset")?,
            bands: bands(&mut terrain.random.from_hash_of("minecraft:clay_bands")),
            climate: Climate::new(),
            extensions: Extensions::new(noise)?,
        })
    }

    pub fn band_blocks() -> impl Iterator<Item = BlockName> {
        BANDS.into_iter().map(BlockName::of)
    }
}

/// The blocks of one chunk after the material rule.
#[derive(Debug)]
pub struct ChunkBlocks {
    terrain: ChunkTerrain,
    blocks: Vec<Block>,
    post_process: Vec<bool>,
}

impl ChunkBlocks {
    /// The blocks before the material rule.
    pub fn terrain(&self) -> &ChunkTerrain {
        &self.terrain
    }

    /// The block at `x` and `z` within the chunk and at the height `y` of the world.
    /// Panics outside the generated blocks.
    pub fn block(&self, x: usize, y: i32, z: usize) -> Block {
        self.blocks[self.terrain.index(x, y, z)]
    }

    /// The blocks at `x` and `z` within the chunk, from [`ChunkTerrain::min_y`] up, and
    /// whether each has to be processed once the chunk is loaded.
    pub fn column(&self, x: usize, z: usize) -> (&[Block], &[bool]) {
        let start = self.terrain.index(x, self.terrain.min_y(), z);
        let range = start..start + self.terrain.height() as usize;
        (&self.blocks[range.clone()], &self.post_process[range])
    }

    /// Whether the block has to be processed once the chunk is loaded: its fluid flows.
    pub fn post_process(&self, x: usize, y: i32, z: usize) -> bool {
        self.post_process[self.terrain.index(x, y, z)]
    }
}

/// What the rules look at, at one block of a column.
struct Context<'a, B> {
    rules: &'a Rules,
    terrain: &'a Terrain,
    biome_at: B,
    chunk: [i32; 2],
    /// The height of the volume which holds every block of the chunk.
    filled: u32,
    /// Changes with each column, and with each block.
    column_stamp: u64,
    block_stamp: u64,
    block: [i32; 3],
    gradient: [i32; 2],
    surface_depth: i32,
    stone_above: i32,
    stone_below: i32,
    water_height: i32,
    biome: Option<usize>,
    secondary: Option<f64>,
    min_surface: Option<i32>,
    /// The last value of each noise, read over the column and at the block, with its
    /// stamp.
    noises: Vec<[(u64, f64); 2]>,
    densities: Vec<Option<Vec<f32>>>,
    preliminary: Option<Vec<f32>>,
}

impl<B: FnMut(i32, i32, i32) -> usize> Context<'_, B> {
    /// Moves to a block of ground: what was read at the last one is forgotten.
    fn enter(&mut self, block: [i32; 3], stone_above: i32, stone_below: i32, water: i32) {
        self.block_stamp += 1;
        self.block = block;
        self.biome = None;
        self.stone_above = stone_above;
        self.stone_below = stone_below;
        self.water_height = water;
    }

    fn biome(&mut self) -> usize {
        let [x, y, z] = self.block;
        let biome_at = &mut self.biome_at;
        *self.biome.get_or_insert_with(|| biome_at(x, y, z))
    }

    fn noise(&mut self, noise: usize, three_d: bool) -> f64 {
        let stamp = if three_d {
            self.block_stamp
        } else {
            self.column_stamp
        };
        let slot = &mut self.noises[noise][usize::from(three_d)];
        if slot.0 != stamp {
            let [x, y, z] = self.block.map(f64::from);
            let y = if three_d { y } else { 0.0 };
            let value = self.rules.noises[noise].sample(x, y, z);
            *slot = (stamp, f64::from(value));
        }
        slot.1
    }

    /// `getMinSurfaceLevel`.
    fn min_surface(&mut self) -> i32 {
        if let Some(level) = self.min_surface {
            return level;
        }
        let [x, _, z] = self.block;
        let chunk = self.chunk;
        let values = self.preliminary.get_or_insert_with(|| {
            let volume = Volume {
                min: [chunk[0], 0, chunk[1]],
                size: [16, 1, 16],
            };
            self.terrain.router.fill(Output::ChunkSurfaceLevel, volume)
        });
        let index = (z - chunk[1]) as usize + (x - chunk[0]) as usize * 16;
        let level = (values[index].floor() as i32)
            .wrapping_add(self.surface_depth)
            .wrapping_sub(8);
        self.min_surface = Some(level);
        level
    }

    /// The value of the function `density` at the block, over the chunk or at its point.
    fn density(&mut self, density: usize, over_chunk: bool) -> f32 {
        let function = &self.rules.densities[density];
        let [x, y, z] = self.block;
        if !over_chunk {
            return function.sample(x, y, z);
        }
        let flat = function.flat();
        let (min_y, height) = if flat {
            (0, 1)
        } else {
            (self.terrain.min_y, self.filled)
        };
        let chunk = self.chunk;
        let values = self.densities[density].get_or_insert_with(|| {
            function.fill(Volume {
                min: [chunk[0], min_y, chunk[1]],
                size: [16, height, 16],
            })
        });
        let above = if flat { 0 } else { (y - min_y) as usize };
        // The pillars of eroded badlands rise above the volume.
        if above >= height as usize {
            return function.sample(x, y, z);
        }
        let column = (z - chunk[1]) as usize + (x - chunk[0]) as usize * 16;
        values[above + column * height as usize]
    }

    fn test(&mut self, condition: usize) -> bool {
        let [x, y, z] = self.block;
        let depth = self.surface_depth;
        match &self.rules.conditions[condition] {
            Condition::Biome(flags) => {
                let biome = self.biome();
                flags.get(biome) == Some(&true)
            }
            &Condition::NoiseThreshold {
                noise,
                min,
                max,
                three_d,
            } => {
                let value = self.noise(noise, three_d);
                value >= min && value <= max
            }
            &Condition::VerticalGradient {
                random,
                true_at_and_below,
                false_at_and_above,
            } => {
                if y <= true_at_and_below {
                    return true;
                }
                if y >= false_at_and_above {
                    return false;
                }
                let low = f64::from(true_at_and_below);
                let t = (f64::from(y) - low) / (f64::from(false_at_and_above) - low);
                let probability = 1.0 + t * (0.0 - 1.0);
                f64::from(random.at(x, y, z).next_float()) < probability
            }
            &Condition::Y {
                anchor,
                depth_multiplier,
                add_stone_depth,
            } => {
                let stone = if add_stone_depth { self.stone_above } else { 0 };
                y.wrapping_add(stone) >= anchor.wrapping_add(depth.wrapping_mul(depth_multiplier))
            }
            &Condition::Water {
                offset,
                depth_multiplier,
                add_stone_depth,
            } => {
                let stone = if add_stone_depth { self.stone_above } else { 0 };
                let water = self.water_height;
                water == i32::MIN
                    || y.wrapping_add(stone)
                        >= water
                            .wrapping_add(offset)
                            .wrapping_add(depth.wrapping_mul(depth_multiplier))
            }
            &Condition::StoneDepth {
                offset,
                add_surface_depth,
                secondary_range,
                ceiling,
            } => {
                let stone = if ceiling {
                    self.stone_below
                } else {
                    self.stone_above
                };
                let surface = if add_surface_depth { depth } else { 0 };
                let secondary = if secondary_range == 0 {
                    0
                } else {
                    let noise = &self.rules.surface.secondary;
                    let value = *self.secondary.get_or_insert_with(|| {
                        f64::from(noise.sample(f64::from(x), 0.0, f64::from(z)))
                    });
                    ((value - -1.0) / (1.0 - -1.0) * f64::from(secondary_range)) as i32
                };
                stone
                    <= 1_i32
                        .wrapping_add(offset)
                        .wrapping_add(surface)
                        .wrapping_add(secondary)
            }
            Condition::Temperature => {
                let biome = self.biome();
                let biome = self.rules.biomes.get(biome);
                biome.is_some_and(|b| {
                    let system = &self.rules.surface;
                    let sea_level = self.terrain.sea_level;
                    // `coldEnoughToSnow`.
                    system
                        .climate
                        .temperature(b.temperature, b.frozen, [x, y, z], sea_level)
                        < 0.15
                })
            }
            Condition::Steep => self.gradient[0] <= -4 || self.gradient[1] >= 4,
            Condition::Hole => depth <= 0,
            Condition::AbovePreliminarySurface => y >= self.min_surface(),
            &Condition::Not(target) => !self.test(target),
        }
    }

    fn apply(&mut self, rule: usize) -> Option<Block> {
        let rules = self.rules;
        match &rules.rules[rule] {
            &Rule::Block(block) => Some(block),
            Rule::Bandlands => {
                let system = &rules.surface;
                let [x, y, z] = self.block;
                let offset = system.band_offset.sample(f64::from(x), 0.0, f64::from(z)) * 4.0;
                // Java's `Math.round`; a height below -192 would be out of the bands.
                let offset = (f64::from(offset) + 0.5).floor() as i32;
                let index = y.wrapping_add(offset).wrapping_add(192).rem_euclid(192);
                Some(rules.bands[usize::from(system.bands[index as usize])])
            }
            Rule::Sequence(sequence) => sequence.iter().find_map(|&rule| self.apply(rule)),
            &Rule::Condition { condition, then } => {
                if self.test(condition) {
                    self.apply(then)
                } else {
                    None
                }
            }
            &Rule::OreVein {
                ore,
                raw_ore,
                filler,
                raw_ore_chance,
                density,
                richness,
                gap,
                gap_over_chunk,
            } => {
                let density = self.density(density, true);
                if density <= 0.0 {
                    return None;
                }
                let [x, y, z] = self.block;
                let mut random = self.terrain.ore_random.at(x, y, z);
                if random.next_float() > density {
                    return None;
                }
                let richness = self.density(richness, true);
                if random.next_float() < richness && self.density(gap, gap_over_chunk) < 0.0 {
                    let raw = random.next_float() < raw_ore_chance;
                    Some(if raw { raw_ore } else { ore })
                } else {
                    Some(filler)
                }
            }
        }
    }
}

/// What a stretch of a column is made of, for the walk down it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Matter {
    Air,
    Fluid,
    Ground,
}

impl From<Substance> for Matter {
    fn from(substance: Substance) -> Self {
        match substance {
            Substance::Air => Self::Air,
            Substance::DefaultFluid | Substance::Lava => Self::Fluid,
            Substance::Solid => Self::Ground,
        }
    }
}

/// What the walk down a column keeps of the blocks it has passed.
struct Passed {
    /// The blocks of ground since the last air, counted through fluids.
    ground: i32,
    /// The height above the highest fluid since the last air; `i32::MIN` without one.
    water: i32,
    /// The ground was carved open from its top, and everything since is carved too.
    opened: bool,
}

/// The blocks of one column, from the lowest generated one.
struct Written<'a> {
    blocks: &'a mut [Block],
    post_process: &'a mut [bool],
    fluid_updates: &'a [bool],
}

impl Terrain {
    /// Writes a column, one stretch of the same matter after the other from the highest
    /// (`ChunkTerrainBuilder.fillColumn`). `substances` is the column before the
    /// material rule, up to its highest block; `carved` answers for a height of the
    /// world.
    fn walk<B: FnMut(i32, i32, i32) -> usize>(
        &self,
        context: &mut Context<'_, B>,
        aquifer: &mut Option<ChunkAquifer<'_>>,
        [x, z]: [i32; 2],
        substances: &[Substance],
        carved: impl Fn(i32) -> bool,
        written: Written<'_>,
    ) {
        let height_of = |index: usize| self.min_y + index as i32;
        let all_carved = |mut run: Range<usize>| run.all(|index| carved(height_of(index)));
        let mut passed = Passed {
            ground: 0,
            water: i32::MIN,
            opened: false,
        };
        let mut end = substances.len();
        for run in substances
            .chunk_by(|&a, &b| Matter::from(a) == Matter::from(b))
            .rev()
        {
            let run_of = end - run.len()..end;
            end = run_of.start;
            match Matter::from(run[0]) {
                Matter::Air => {
                    passed.ground = 0;
                    passed.water = i32::MIN;
                    passed.opened = passed.opened && all_carved(run_of);
                }
                Matter::Fluid => {
                    if passed.water == i32::MIN {
                        passed.water = height_of(run_of.end);
                    }
                    for (index, &substance) in run_of.clone().zip(run) {
                        written.blocks[index] = match substance {
                            Substance::Lava => LAVA,
                            _ => DEFAULT_FLUID,
                        };
                        written.post_process[index] = written.fluid_updates[index];
                    }
                    passed.opened = passed.opened && all_carved(run_of);
                }
                Matter::Ground => {
                    // Ground which reaches the lowest block goes on for ever below it.
                    let floor = match run_of.start {
                        0 => NO_LEVEL,
                        start => start as i32,
                    };
                    for index in run_of.rev() {
                        passed.ground += 1;
                        let position = [x, height_of(index), z];
                        let below = index as i32 - floor + 1;
                        context.enter(position, passed.ground, below, passed.water);
                        let carved = carved(position[1]);
                        if let Some((block, flows)) =
                            self.settle(context, aquifer, &mut passed, carved)
                        {
                            written.blocks[index] = block;
                            written.post_process[index] = flows;
                        }
                    }
                }
            }
        }
    }

    /// What a block of ground becomes, and whether that has to flow: what carving
    /// leaves there, or else what the rule gives it. `None` if nothing is written.
    fn settle<B: FnMut(i32, i32, i32) -> usize>(
        &self,
        context: &mut Context<'_, B>,
        aquifer: &mut Option<ChunkAquifer<'_>>,
        passed: &mut Passed,
        carved: bool,
    ) -> Option<(Block, bool)> {
        let rules = context.rules;
        let mut ruled = context.apply(rules.root);
        if carved && let Some(hole) = self.hollow(rules, aquifer, context.block, ruled) {
            passed.opened |= passed.ground == 1;
            return Some(hole);
        }
        // Dirt which was uncovered takes the block of a surface.
        if std::mem::take(&mut passed.opened) && ruled.is_some_and(|b| rules.dirt[usize::from(b.0)])
        {
            context.stone_above = 1;
            ruled = context.apply(rules.root);
        }
        ruled.map(|block| (block, rules.fluid[usize::from(block.0)]))
    }

    /// What takes the place of a carved block of ground, and whether that has to flow.
    /// `None` if the ground stays: carvers leave the block of the rule, or the aquifers
    /// put a wall there.
    fn hollow(
        &self,
        rules: &Rules,
        aquifer: &mut Option<ChunkAquifer<'_>>,
        position: [i32; 3],
        ground: Option<Block>,
    ) -> Option<(Block, bool)> {
        if ground.is_some_and(|b| rules.uncarvable[usize::from(b.0)]) {
            return None;
        }
        match self.substance(aquifer, position, 0.0) {
            (Substance::Air, _) => Some((AIR, false)),
            (Substance::DefaultFluid, flows) => Some((DEFAULT_FLUID, flows)),
            (Substance::Lava, flows) => Some((LAVA, flows)),
            (Substance::Solid, _) => None,
        }
    }

    /// The iceberg of one column, from the height of its surface down to `lowest`.
    fn freeze(
        &self,
        rules: &Rules,
        biome: &Biome,
        [x, z]: [i32; 2],
        [lowest, surface_y]: [i32; 2],
        column: &mut [Block],
        carved: impl Fn(i32) -> bool,
    ) {
        let system = &rules.surface;
        let sea = [x, self.sea_level, z];
        // `shouldMeltFrozenOceanIcebergSlightly`.
        let warmth =
            system
                .climate
                .temperature(biome.temperature, biome.frozen, sea, self.sea_level);
        let mut random = self.random.at(x, 0, z);
        let extensions = &system.extensions;
        let iceberg = extensions.iceberg([x, z], self.sea_level, warmth > 0.1, &mut random);
        let Some(iceberg) = iceberg else {
            return;
        };
        let mut snow_depth = 0;
        for y in (lowest..=surface_y.max(iceberg.top.wrapping_add(1))).rev() {
            // Above the generated blocks there is air, and nothing is written.
            let place = column.get_mut((y - self.min_y) as usize);
            let block = place.as_ref().map_or(AIR, |block| **block);
            let id = rules.blocks[usize::from(block.0)].id.as_str();
            let air = matches!(
                id,
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            );
            let ice = air && y < iceberg.top && random.next_double() > 0.01
                || id == "minecraft:water"
                    && y > iceberg.bottom
                    && y < self.sea_level
                    && random.next_double() > 0.15;
            if !ice {
                continue;
            }
            let snow = snow_depth <= iceberg.max_snow_depth && y > iceberg.min_snow_height;
            snow_depth += u32::from(snow);
            // What was carved stays open: the draws are made all the same.
            if let Some(place) = place
                && !carved(y)
            {
                *place = if snow {
                    rules.snow_block
                } else {
                    rules.packed_ice
                };
            }
        }
    }

    /// Air, the default fluid and lava: the first of [`Rules::blocks`].
    pub(super) fn fixed_blocks(&self) -> Vec<BlockName> {
        let lava = BlockName::of("minecraft:lava");
        vec![
            BlockName::of("minecraft:air"),
            self.default_fluid.clone(),
            lava,
        ]
    }

    /// The blocks of a chunk, whose biomes are indices in the list given to
    /// [`Terrain::rules`]. Panics if `biomes` are those of another chunk.
    pub fn blocks(
        &self,
        rules: &Rules,
        chunk_x: i32,
        chunk_z: i32,
        biomes: &ChunkBiomes,
    ) -> ChunkBlocks {
        let nothing = CarvingMask::empty();
        self.carved_blocks(rules, chunk_x, chunk_z, biomes, &nothing)
    }

    /// [`Self::blocks`] with what [`Terrain::carving_mask`] marks for this chunk
    /// hollowed out: the aquifers decide what fills the holes.
    pub fn carved_blocks(
        &self,
        rules: &Rules,
        chunk_x: i32,
        chunk_z: i32,
        biomes: &ChunkBiomes,
        mask: &CarvingMask,
    ) -> ChunkBlocks {
        self.shaped_blocks(rules, [chunk_x, chunk_z], biomes, mask, None)
    }

    /// [`Self::carved_blocks`] with the ground shaped for the structures of the chunk.
    pub fn shaped_blocks(
        &self,
        rules: &Rules,
        [chunk_x, chunk_z]: [i32; 2],
        biomes: &ChunkBiomes,
        mask: &CarvingMask,
        ground: Option<&Ground>,
    ) -> ChunkBlocks {
        assert_eq!(biomes.chunk, [chunk_x, chunk_z], "biomes of another chunk");
        let biome_at = |x, y, z| usize::from(biomes.get(x, y, z));
        let (terrain, mut aquifer) = self.first_step(chunk_x, chunk_z, ground);
        let height = terrain.height as usize;
        let mut blocks = vec![AIR; terrain.blocks.len()];
        let mut post_process = vec![false; terrain.blocks.len()];
        // The height above the highest block of each column.
        let tops: [i32; 256] = std::array::from_fn(|i| {
            let column = &terrain.blocks[i * height..][..height];
            let top = column.iter().rposition(|&s| s != Substance::Air);
            top.map_or(-1, |y| y as i32)
        });
        let chunk = [chunk_x.wrapping_mul(16), chunk_z.wrapping_mul(16)];
        let highest = tops.iter().copied().max().unwrap_or(-1);
        let mut context = Context {
            rules,
            terrain: self,
            biome_at,
            chunk,
            filled: (highest + 1).max(1) as u32,
            column_stamp: 0,
            block_stamp: 0,
            block: [0; 3],
            gradient: [0; 2],
            surface_depth: 0,
            stone_above: 0,
            stone_below: 0,
            water_height: 0,
            biome: None,
            secondary: None,
            min_surface: None,
            noises: vec![[(0, 0.0); 2]; rules.noises.len()],
            densities: vec![None; rules.densities.len()],
            preliminary: None,
        };
        for (i, &top) in tops.iter().enumerate() {
            let (x, z) = (i / 16, i % 16);
            let [block_x, block_z] = [
                chunk[0].wrapping_add(x as i32),
                chunk[1].wrapping_add(z as i32),
            ];
            let at = |x: usize, z: usize| tops[x * 16 + z];
            context.column_stamp += 1;
            context.gradient = [
                at((x + 1).min(15), z) - at(x.saturating_sub(1), z),
                at(x, (z + 1).min(15)) - at(x, z.saturating_sub(1)),
            ];
            let noise = &rules.surface.surface;
            let noise = noise.sample(f64::from(block_x), 0.0, f64::from(block_z));
            let random = self.random.at(block_x, 0, block_z).next_double();
            context.surface_depth = (f64::from(noise) * 2.75 + 3.0 + random * 0.25) as i32;
            context.secondary = None;
            context.min_surface = None;

            // `ChunkTerrainBuilder.fillChunk`: the biome above the ground decides.
            let surface_y = self.min_y + top + 1;
            let surface_biome = rules
                .biomes
                .get((context.biome_at)(block_x, surface_y, block_z));
            let surface_name = surface_biome.map_or("", |biome| biome.name.as_str());
            let mut column = Cow::Borrowed(&terrain.blocks[i * height..][..height]);
            let mut walked = top;
            if surface_name == "minecraft:eroded_badlands" {
                let water = self.default_fluid.id == "minecraft:water";
                let extensions = &rules.surface.extensions;
                let position = [block_x, block_z];
                if let Some((raised, top)) =
                    extensions.raise(position, &column, self.min_y, top, water)
                {
                    (column, walked) = (Cow::Owned(raised), top);
                }
            }
            let start = i * height;
            let written = Written {
                blocks: &mut blocks[start..][..height],
                post_process: &mut post_process[start..][..height],
                fluid_updates: &terrain.fluid_updates[start..][..height],
            };
            let ground = &column[..(walked + 1) as usize];
            let carved = |y| mask.is_carved(x, y, z);
            let position = [block_x, block_z];
            self.walk(
                &mut context,
                &mut aquifer,
                position,
                ground,
                carved,
                written,
            );
            let frozen = matches!(
                surface_name,
                "minecraft:frozen_ocean" | "minecraft:deep_frozen_ocean"
            );
            // Icebergs are walked down from above the sea, however high a datapack puts it.
            let sea_in_world = (MIN_Y..=MAX_Y).contains(&self.sea_level);
            if frozen
                && sea_in_world
                && let Some(biome) = surface_biome
            {
                context.block = [block_x, 0, block_z];
                let lowest = context.min_surface().max(self.min_y);
                let column = &mut blocks[i * height..][..height];
                let carved = |y| mask.is_carved(x, y, z);
                let position = [block_x, block_z];
                let span = [lowest, surface_y];
                self.freeze(rules, biome, position, span, column, carved);
            }
        }
        ChunkBlocks {
            terrain,
            blocks,
            post_process,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::XoroshiroRandom;

    #[test]
    fn the_bands_of_many_seeds_stay_the_same() {
        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        for seed in 0..4000 {
            let mut random = XoroshiroRandom::new(seed);
            let bands = bands(&mut random);
            // The draws made after them too: the next one must be the same.
            for value in bands
                .map(u64::from)
                .into_iter()
                .chain([random.next_long() as u64])
            {
                digest = (digest ^ value).wrapping_mul(0x100_0000_01b3);
            }
        }
        assert_eq!(digest, DIGEST, "{digest:#x}");
    }

    const DIGEST: u64 = 0x9fa1_1df3_fe98_8eba;
}
