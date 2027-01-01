//! The chunks around the one being decorated, as features read and write them
//! (`WorldGenRegion` over `ProtoChunk`s).

use std::borrow::Cow;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

use blazerod_data::{Block, BlockState, Fluid};
use blazerod_nbt::Compound;
use blazerod_world::{
    chunk::Chunk,
    heightmap::{Heightmap as Map, HeightmapType},
};

use crate::{
    feature::{Heightmap, Level},
    random::{PositionalFactory, Random},
    structure::BoundingBox,
};

/// Set by a writer which wants no post-processing (`Block.UPDATE_KNOWN_SHAPE`).
const KNOWN_SHAPE: u32 = 16;

/// The loot of a container or of a suspicious block, rolled when first looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Loot {
    pub table: &'static str,
    pub seed: i64,
}

/// A chunk past the terrain and not yet loaded. It is kept from the decoration of a chunk
/// to that of its neighbours.
#[derive(Debug, Clone)]
pub struct ProtoChunk {
    chunk: Chunk,
    /// `WORLD_SURFACE_WG` and `OCEAN_FLOOR_WG`, as the terrain left them.
    terrain: Arc<[Map; 2]>,
    /// Blocks to update once the chunk is loaded, in the order of their marks.
    pub post_processing: Vec<[i32; 3]>,
    /// Blocks to tick once the chunk is loaded, once each, in the order they were asked.
    /// Vanilla's proto chunks keep no delay (`ProtoChunkTicks`).
    pub block_ticks: Vec<([i32; 3], Block)>,
    /// The same for fluids.
    pub fluid_ticks: Vec<([i32; 3], Fluid)>,
    /// What is in the two lists above: a tree asks for thousands of ticks.
    ticking: HashSet<([i32; 3], Result<u16, u16>)>,
    /// Blocks whose block entity is still to be made.
    pub block_entities: BTreeSet<[i32; 3]>,
    /// The bees of the nests among them: how long each has already been inside.
    pub bees: BTreeMap<[i32; 3], Vec<i32>>,
    /// The loot of the chests and suspicious blocks among them.
    pub loot: BTreeMap<[i32; 3], Loot>,
    /// What the spawners among them spawn.
    pub spawners: BTreeMap<[i32; 3], &'static str>,
    /// What templates gave the block entities among them to hold, as NBT.
    pub block_data: BTreeMap<[i32; 3], Cow<'static, [u8]>>,
    /// The minecarts with a chest which structures put in it, with their loot.
    pub minecarts: Vec<([i32; 3], Loot)>,
    /// The entities which the templates of structures put in it, as saved.
    pub entities: Vec<Compound>,
    /// Those of `block_entities` written since the chunk was made or read back: what its
    /// file held for them is not theirs.
    pub new_block_entities: BTreeSet<[i32; 3]>,
    /// The biomes of the palettes of its sections, which choose features.
    biomes: BTreeSet<u16>,
}

impl ProtoChunk {
    /// `chunk` as the terrain made it.
    #[must_use]
    pub fn new(chunk: Chunk) -> Self {
        let map = |kind| chunk.heightmap(kind).clone();
        let terrain = [
            map(HeightmapType::WorldSurface),
            map(HeightmapType::OceanFloor),
        ];
        let mut biomes = BTreeSet::new();
        for section in chunk.sections() {
            section.biomes().count(|biome, _| {
                biomes.insert(biome);
            });
        }
        Self {
            biomes,
            chunk,
            terrain: Arc::new(terrain),
            post_processing: Vec::new(),
            block_ticks: Vec::new(),
            fluid_ticks: Vec::new(),
            ticking: HashSet::new(),
            block_entities: BTreeSet::new(),
            bees: BTreeMap::new(),
            loot: BTreeMap::new(),
            spawners: BTreeMap::new(),
            block_data: BTreeMap::new(),
            minecarts: Vec::new(),
            entities: Vec::new(),
            new_block_entities: BTreeSet::new(),
        }
    }

    /// Adds biomes which the palettes of vanilla list whether or not a block has them:
    /// for a chunk whose terrain was just made, the
    /// [`section_corners`](crate::biome::NoiseBiomes::section_corners) of its quarts. A
    /// chunk read back from a world has lost the unused ones, in vanilla too.
    pub fn list_biomes(&mut self, biomes: impl IntoIterator<Item = u16>) {
        self.biomes.extend(biomes);
    }

    /// The biomes its palettes list.
    #[must_use]
    pub fn biomes(&self) -> &BTreeSet<u16> {
        &self.biomes
    }

    /// A chunk read back from a world, with the `_WG` heightmaps, the marks, the block
    /// entities still to make and the ticks which it was saved with. A tick listed twice
    /// counts once, as in `ProtoChunkTicks`.
    #[must_use]
    pub fn resume(
        chunk: Chunk,
        terrain: [blazerod_world::heightmap::Heightmap; 2],
        post_processing: Vec<[i32; 3]>,
        block_entities: BTreeSet<[i32; 3]>,
        mut block_ticks: Vec<([i32; 3], Block)>,
        mut fluid_ticks: Vec<([i32; 3], Fluid)>,
    ) -> Self {
        let mut ticking = HashSet::new();
        block_ticks.retain(|&(pos, block)| ticking.insert((pos, Ok(block.id()))));
        fluid_ticks.retain(|&(pos, fluid)| ticking.insert((pos, Err(fluid.id()))));
        Self {
            terrain: Arc::new(terrain),
            post_processing,
            block_ticks,
            fluid_ticks,
            ticking,
            block_entities,
            ..Self::new(chunk)
        }
    }

    /// Its blocks and `_WG` heightmaps, to be saved.
    #[must_use]
    pub fn into_chunk(self) -> (Chunk, [blazerod_world::heightmap::Heightmap; 2]) {
        let terrain = Arc::unwrap_or_clone(self.terrain);
        (self.chunk, terrain)
    }

    #[must_use]
    pub fn chunk(&self) -> &Chunk {
        &self.chunk
    }
}

/// A chunk and its eight neighbours. Only they can be written; a block further away reads
/// as air, as of a chunk which has no terrain yet.
#[derive(Debug)]
pub struct Region<'a> {
    /// West to east, then north to south.
    chunks: &'a mut [ProtoChunk; 9],
    /// The generator of the region (`getRandom`), made when first asked for.
    random: Option<Random>,
    /// The blocks the trees built here looked at, which their limit bounds.
    visits: u64,
    /// The blocks written since [`Region::record_writes`], in order, with their flags.
    writes: Option<Vec<([i32; 3], BlockState, u32)>>,
    /// The blocks destroyed since then, which a running game drops.
    destroyed: Vec<([i32; 3], BlockState)>,
    /// The faces at the edge of what was built, kept with them.
    edges: Vec<([i32; 3], usize)>,
    /// How fences and the like join a block which a feature put beside them.
    connect: Joins,
    /// The light of a region over chunks which have some.
    light: Option<Light<'a>>,
}

/// What says how lit a block is.
struct Light<'a>(&'a dyn Fn([i32; 3]) -> u8);

impl std::fmt::Debug for Light<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Light")
    }
}

/// A [`Connect`] which is a function.
pub type Joins = fn(&Region<'_>, [i32; 3], BlockState, usize, BlockState) -> BlockState;

/// The connections of a region which was given none.
fn as_it_is(_: &Region<'_>, _: [i32; 3], state: BlockState, _: usize, _: BlockState) -> BlockState {
    state
}

impl<'a> Region<'a> {
    /// The fifth chunk is the one decorated.
    ///
    /// # Panics
    ///
    /// If the chunks are not the 3 x 3 around it, in order, with the same heights.
    #[must_use]
    pub fn new(chunks: &'a mut [ProtoChunk; 9]) -> Self {
        let center = &chunks[4].chunk;
        for (i, proto) in chunks.iter().enumerate() {
            let pos = proto.chunk.pos();
            let offset = [i as i32 % 3 - 1, i as i32 / 3 - 1];
            assert_eq!(
                [pos.x, pos.z],
                [center.pos().x + offset[0], center.pos().z + offset[1]]
            );
            assert_eq!(proto.chunk.min_y(), center.min_y());
            assert_eq!(proto.chunk.sections().len(), center.sections().len());
        }
        Self {
            chunks,
            random: None,
            visits: 0,
            writes: None,
            destroyed: Vec::new(),
            edges: Vec::new(),
            connect: as_it_is,
            light: None,
        }
    }

    /// Says how lit the blocks are, over chunks of a running world. Without it nothing
    /// is lit, as while chunks are made.
    pub fn light_with(&mut self, light: &'a dyn Fn([i32; 3]) -> u8) {
        self.light = Some(Light(light));
    }

    /// Has the features built from now on join the blocks around them as `connect` says.
    pub fn join_with(&mut self, connect: Joins) {
        self.connect = connect;
    }

    pub(crate) fn connect(&self) -> Joins {
        self.connect
    }

    /// The middle chunk, in chunk coordinates.
    pub(crate) fn center(&self) -> [i32; 2] {
        let pos = self.chunks[4].chunk.pos();
        [pos.x, pos.z]
    }

    /// The biomes of the nine chunks.
    pub(crate) fn biomes(&self) -> BTreeSet<u16> {
        let chunks = self.chunks.iter();
        chunks.flat_map(|proto| &proto.biomes).copied().collect()
    }

    /// The index of the chunk of a column, if it is one of the nine.
    fn index(&self, x: i32, z: i32) -> Option<usize> {
        let center = self.chunks[4].chunk.pos();
        let [dx, dz] = [(x >> 4) - center.x, (z >> 4) - center.z];
        let near = dx.abs() <= 1 && dz.abs() <= 1;
        near.then(|| (dz * 3 + dx + 4) as usize)
    }

    /// Whether a block may be written there (`ensureCanWrite`).
    #[must_use]
    pub fn can_write(&self, [x, _, z]: [i32; 3]) -> bool {
        self.index(x, z).is_some()
    }

    /// The blocks of the middle chunk a structure may write (`getWritableArea`): all but
    /// the lowest layer.
    pub(crate) fn writable_box(&self) -> BoundingBox {
        let [x, z] = self.center().map(|c| c.wrapping_mul(16));
        BoundingBox {
            min: [x, Level::min_y(self) + 1, z],
            max: [x + 15, Level::max_y(self), z + 15],
        }
    }

    pub(crate) fn count_visits(&mut self, visits: u64) {
        self.visits = self.visits.saturating_add(visits);
    }

    /// The blocks which the trees built in this region looked at.
    #[must_use]
    pub fn tree_visits(&self) -> u64 {
        self.visits
    }

    /// Keeps the blocks written from now on, for a region built over a running world, which
    /// writes them again there.
    pub fn record_writes(&mut self) {
        self.writes = Some(Vec::new());
    }

    /// Those kept, in the order they were written.
    pub fn take_writes(&mut self) -> Vec<([i32; 3], BlockState, u32)> {
        self.writes.take().unwrap_or_default()
    }

    /// Those destroyed while writes were kept, in order.
    pub fn take_destroyed(&mut self) -> Vec<([i32; 3], BlockState)> {
        std::mem::take(&mut self.destroyed)
    }

    pub(crate) fn record_edge(&mut self, pos: [i32; 3], towards: usize) {
        if self.writes.is_some() {
            self.edges.push((pos, towards));
        }
    }

    /// Each block just outside what was built, with the side its neighbour in it is on (down,
    /// up, north, south, west, east), in the order of `updateShapeAtEdge`: a running world asks
    /// them for their ticks once the writes are made.
    pub fn take_edges(&mut self) -> Vec<([i32; 3], usize)> {
        std::mem::take(&mut self.edges)
    }

    /// `WorldGenRegion.setBlock`: false if the block is too far to be written.
    pub fn set_block(&mut self, pos: [i32; 3], state: BlockState, flags: u32) -> bool {
        let [x, y, z] = pos;
        let Some(index) = self.index(x, z) else {
            return false;
        };
        // Outside the height nothing is written, but the rest is done: soul sand right
        // below the world still marks the block above it.
        let proto = &mut self.chunks[index];
        let old = proto.chunk.block(x, y, z);
        proto.chunk.set_generated_block(x, y, z, state);
        if let Some(writes) = &mut self.writes {
            writes.push((pos, state, flags));
        }
        // Another block has neither the bees of a nest nor the loot, block entity or not.
        if old.block() != state.block() {
            proto.bees.remove(&pos);
            proto.loot.remove(&pos);
            proto.spawners.remove(&pos);
            proto.block_data.remove(&pos);
        }
        if state.block_entity() {
            proto.block_entities.insert(pos);
            proto.new_block_entities.insert(pos);
        } else if old.block_entity() {
            proto.block_entities.remove(&pos);
            proto.new_block_entities.remove(&pos);
        }
        // `postProcessSelf` and `postProcessAbove`, the only blocks which have one.
        let block = state.block();
        let mark = if block == Block::BROWN_MUSHROOM || block == Block::RED_MUSHROOM {
            Some(pos)
        } else if block == Block::SOUL_SAND || block == Block::MAGMA_BLOCK {
            Some([x, y.wrapping_add(1), z])
        } else {
            None
        };
        if let Some(mark) = mark.filter(|_| flags & KNOWN_SHAPE == 0) {
            self.mark_for_post_processing(mark);
        }
        true
    }

    /// The occupants of a nest just set.
    pub fn set_bees(&mut self, pos: [i32; 3], bees: Vec<i32>) {
        if let Some(index) = self.index(pos[0], pos[2]) {
            self.chunks[index].bees.insert(pos, bees);
        }
    }

    /// The loot of the block entity just set.
    pub(crate) fn set_loot(&mut self, pos: [i32; 3], loot: Loot) {
        if let Some(index) = self.index(pos[0], pos[2]) {
            self.chunks[index].loot.insert(pos, loot);
        }
    }

    /// What the block entity just set holds.
    pub fn set_block_data(&mut self, pos: [i32; 3], data: impl Into<Cow<'static, [u8]>>) {
        if let Some(index) = self.index(pos[0], pos[2]) {
            self.chunks[index].block_data.insert(pos, data.into());
        }
    }

    /// Adds a saved entity to the chunk of `pos`.
    pub fn add_entity(&mut self, pos: [i32; 3], entity: Compound) {
        if let Some(index) = self.index(pos[0], pos[2]) {
            self.chunks[index].entities.push(entity);
        }
    }

    /// The entity of the spawner just set.
    pub fn set_spawner(&mut self, pos: [i32; 3], entity: &'static str) {
        if let Some(index) = self.index(pos[0], pos[2]) {
            self.chunks[index].spawners.insert(pos, entity);
        }
    }

    /// `addFreshEntity` of a minecart with a chest, at the middle of a block.
    pub(crate) fn add_chest_minecart(&mut self, pos: [i32; 3], loot: Loot) {
        if let Some(index) = self.index(pos[0], pos[2]) {
            self.chunks[index].minecarts.push((pos, loot));
        }
    }

    /// Writes the block alone, without heightmaps or anything else.
    pub(crate) fn set_section_block(&mut self, [x, y, z]: [i32; 3], state: BlockState) {
        if let Some(index) = self.index(x, z) {
            self.chunks[index].chunk.set_section_block(x, y, z, state);
        }
    }

    /// `scheduleTick`: kept by the chunk of the block, which ignores a second one.
    pub(crate) fn schedule_block_tick(&mut self, pos: [i32; 3], block: Block) {
        let Some(index) = self.index(pos[0], pos[2]) else {
            return;
        };
        let proto = &mut self.chunks[index];
        if proto.ticking.insert((pos, Ok(block.id()))) {
            proto.block_ticks.push((pos, block));
        }
    }

    pub(crate) fn has_block_tick(&self, pos: [i32; 3], block: Block) -> bool {
        self.index(pos[0], pos[2])
            .is_some_and(|i| self.chunks[i].ticking.contains(&(pos, Ok(block.id()))))
    }

    pub(crate) fn schedule_fluid_tick(&mut self, pos: [i32; 3], fluid: Fluid) {
        let Some(index) = self.index(pos[0], pos[2]) else {
            return;
        };
        let proto = &mut self.chunks[index];
        if proto.ticking.insert((pos, Err(fluid.id()))) {
            proto.fluid_ticks.push((pos, fluid));
        }
    }

    /// The generator of this region, shared by all that is built in it, from the factory
    /// of the world at the corner of the middle chunk.
    pub(crate) fn random(&mut self, factory: &PositionalFactory) -> &mut Random {
        let [x, z] = self.center().map(|c| c.wrapping_mul(16));
        self.random.get_or_insert_with(|| factory.at(x, 0, z))
    }

    pub fn mark_for_post_processing(&mut self, pos: [i32; 3]) {
        if let Some(index) = self.index(pos[0], pos[2]).filter(|_| self.holds(pos[1])) {
            self.chunks[index].post_processing.push(pos);
        }
    }
}

impl crate::feature::Writer for Region<'_> {
    fn set_block(&mut self, pos: [i32; 3], state: BlockState, flags: u32) -> bool {
        Region::set_block(self, pos, state, flags)
    }
    fn broke(&mut self, pos: [i32; 3], state: BlockState) {
        if self.writes.is_some() {
            self.destroyed.push((pos, state));
        }
    }
}

impl Level for Region<'_> {
    fn raw_brightness(&self, pos: [i32; 3]) -> u8 {
        self.light.as_ref().map_or(0, |light| (light.0)(pos))
    }

    fn block(&self, [x, y, z]: [i32; 3]) -> BlockState {
        if !self.holds(y) {
            return Block::VOID_AIR.default_state();
        }
        match self.index(x, z) {
            Some(index) => self.chunks[index].chunk.block(x, y, z),
            None => Block::AIR.default_state(),
        }
    }

    fn height(&self, map: Heightmap, x: i32, z: i32) -> i32 {
        let Some(index) = self.index(x, z) else {
            return self.min_y();
        };
        let proto = &self.chunks[index];
        let kind = match map {
            Heightmap::WorldSurfaceWg => None,
            Heightmap::OceanFloorWg => None,
            Heightmap::WorldSurface => Some(HeightmapType::WorldSurface),
            Heightmap::OceanFloor => Some(HeightmapType::OceanFloor),
            Heightmap::MotionBlocking => Some(HeightmapType::MotionBlocking),
            Heightmap::MotionBlockingNoLeaves => Some(HeightmapType::MotionBlockingNoLeaves),
        };
        let map = match kind {
            Some(kind) => proto.chunk.heightmap(kind),
            None => &proto.terrain[usize::from(map == Heightmap::OceanFloorWg)],
        };
        self.min_y() + map.get((x & 15) as usize, (z & 15) as usize) as i32
    }

    /// The biome of the block in its chunk; for a column too far, that of the nearest one.
    fn biome(&self, [x, y, z]: [i32; 3]) -> u16 {
        let center = self.chunks[4].chunk.pos();
        let near = |v: i32, center: i32| v.clamp((center - 1) * 16, (center + 1) * 16 + 15);
        let [x, z] = [near(x, center.x), near(z, center.z)];
        let index = self.index(x, z).unwrap_or(4);
        self.chunks[index].chunk.biome(x, y, z)
    }

    fn min_y(&self) -> i32 {
        self.chunks[4].chunk.min_y()
    }

    fn max_y(&self) -> i32 {
        self.min_y() + self.chunks[4].chunk.sections().len() as i32 * 16 - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bees_leave_with_their_nest() {
        let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let sections = (0..4).map(|_| Arc::new(blazerod_world::section::Section::new(0, 1)));
            let at = blazerod_world::ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            ProtoChunk::new(Chunk::new(at, 0, sections.collect()))
        });
        let pos = [3, 1, 5];
        let nest = Block::BEE_NEST.default_state();
        let honey = nest.with_property("honey_level", "5").unwrap();
        // Another state of the nest keeps them; air and another block entity do not.
        for (next, kept) in [
            (honey, true),
            (Block::AIR.default_state(), false),
            (Block::CHEST.default_state(), false),
        ] {
            let mut region = Region::new(&mut chunks);
            region.set_block(pos, nest, 2);
            region.set_bees(pos, vec![7]);
            region.set_block(pos, next, 2);
            assert_eq!(chunks[4].bees.contains_key(&pos), kept, "{next:?}");
        }
    }

    #[test]
    fn a_spawner_written_over_spawns_nothing() {
        let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let sections = (0..4).map(|_| Arc::new(blazerod_world::section::Section::new(0, 1)));
            let at = blazerod_world::ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            ProtoChunk::new(Chunk::new(at, 0, sections.collect()))
        });
        let pos = [3, 1, 5];
        let mut region = Region::new(&mut chunks);
        region.set_block(pos, Block::SPAWNER.default_state(), 2);
        region.set_spawner(pos, "minecraft:cave_spider");
        region.set_block(pos, Block::STONE.default_state(), 2);
        assert!(chunks[4].spawners.is_empty());
    }

    #[test]
    fn a_saved_tick_is_not_asked_twice() {
        let pos = [3, 0, 5];
        let chunk = |i: i32| {
            let sections = (0..4).map(|_| Arc::new(blazerod_world::section::Section::new(0, 1)));
            let at = blazerod_world::ChunkPos {
                x: i % 3 - 1,
                z: i / 3 - 1,
            };
            Chunk::new(at, 0, sections.collect())
        };
        let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| ProtoChunk::new(chunk(i as i32)));
        let saved = ProtoChunk::new(chunk(4));
        chunks[4] = ProtoChunk::resume(
            chunk(4),
            Arc::unwrap_or_clone(saved.terrain),
            Vec::new(),
            BTreeSet::new(),
            vec![(pos, Block::WATER), (pos, Block::WATER)],
            vec![(pos, Fluid::WATER)],
        );
        let mut region = Region::new(&mut chunks);
        region.schedule_block_tick(pos, Block::WATER);
        region.schedule_fluid_tick(pos, Fluid::WATER);
        region.schedule_block_tick(pos, Block::LAVA);
        let expected = [(pos, Block::WATER), (pos, Block::LAVA)];
        assert_eq!(chunks[4].block_ticks, expected);
        assert_eq!(chunks[4].fluid_ticks, [(pos, Fluid::WATER)]);
    }
}
