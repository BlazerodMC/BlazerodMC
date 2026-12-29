//! Section 16 blocks on a side (`world/level/chunk/LevelChunkSection`).
//!
//! No lock: each region has a single owner.

mod container;

use blazerod_data::{BlockState, Fluid};
pub use container::{Biomes, Blocks, Container, NoiseBiomes};

use crate::{Error, heightmap::HeightmapType};

/// Rank of a position in a section container (`Strategy.getIndex`).
///
/// # Panics
///
/// If a coordinate exceeds 15.
#[inline]
#[must_use]
pub fn index(x: usize, y: usize, z: usize) -> usize {
    assert!(x < 16 && y < 16 && z < 16);
    (y << 4 | z) << 4 | x
}

/// Counters of `LevelChunkSection`: the first two are sent to the client.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Blocks other than the three airs.
    pub non_empty: u16,
    pub fluids: u16,
    pub ticking_blocks: u16,
    pub ticking_fluids: u16,
}

impl Counts {
    /// What `count` blocks in this state contribute.
    fn of(state: BlockState, count: u16) -> Self {
        if state.air() {
            return Self::default();
        }
        let fluid = state.fluid();
        Self {
            non_empty: count,
            fluids: if fluid == Fluid::EMPTY { 0 } else { count },
            ticking_blocks: if state.random_ticks() { count } else { 0 },
            // `LavaFluid` is the only randomly ticking fluid.
            ticking_fluids: if fluid == Fluid::LAVA { count } else { 0 },
        }
    }

    fn add(&mut self, other: Self) {
        self.non_empty += other.non_empty;
        self.fluids += other.fluids;
        self.ticking_blocks += other.ticking_blocks;
        self.ticking_fluids += other.ticking_fluids;
    }

    fn remove(&mut self, other: Self) {
        self.non_empty -= other.non_empty;
        self.fluids -= other.fluids;
        self.ticking_blocks -= other.ticking_blocks;
        self.ticking_fluids -= other.ticking_fluids;
    }
}

/// Block states, biomes and counters of a section.
#[derive(Debug, Clone)]
pub struct Section {
    blocks: Blocks,
    biomes: Biomes,
    counts: Counts,
}

/// The values of a [`Blocks`] are bounded by `BlockState::COUNT` on entry.
fn state(id: u16) -> BlockState {
    BlockState::from_id(id).expect("state validated on write and on read")
}

impl Section {
    /// Air section of a single biome, among the `biome_count` of the registry.
    ///
    /// # Panics
    ///
    /// Si `biome >= biome_count`.
    #[must_use]
    pub fn new(biome: u16, biome_count: u16) -> Self {
        Self {
            blocks: Blocks::new(0, BlockState::COUNT),
            biomes: Biomes::new(biome, biome_count),
            counts: Counts::default(),
        }
    }

    /// Assembles a section and computes its counters.
    ///
    /// # Panics
    ///
    /// If the registry of `blocks` is not `BlockState::COUNT`.
    #[must_use]
    pub fn from_parts(blocks: Blocks, biomes: Biomes) -> Self {
        assert_eq!(blocks.registry, BlockState::COUNT, "block registry");
        let mut section = Self {
            blocks,
            biomes,
            counts: Counts::default(),
        };
        section.recalculate();
        section
    }

    /// Air section filled with horizontal layers, `layers` going from bottom to top. They are
    /// written as in vanilla: first those that stop `MOTION_BLOCKING`
    /// (`FlatLevelSource.buildTerrain`), then the others by increasing `y` (`FillLayerFeature`).
    /// Plain air is never written (`ProtoChunk.setBlockState`), so it stays at the head of the
    /// palette.
    ///
    /// # Panics
    ///
    /// If there are more than 16 layers or if `biome >= biome_count`.
    #[must_use]
    pub fn from_layers(layers: &[BlockState], biome: u16, biome_count: u16) -> Self {
        assert!(layers.len() <= 16);
        let air = blazerod_data::Block::AIR.default_state();
        let mut blocks = Blocks::new(air.id(), BlockState::COUNT);
        for terrain in [true, false] {
            for (y, &state) in layers.iter().enumerate() {
                if state != air && HeightmapType::MotionBlocking.is_opaque(state) == terrain {
                    blocks.fill(y * 256..(y + 1) * 256, state.id());
                }
            }
        }
        Self::from_parts(blocks, Biomes::new(biome, biome_count))
    }

    /// `LevelChunkSection.recalcBlockCounts`.
    fn recalculate(&mut self) {
        let mut counts = Counts::default();
        self.blocks
            .count(|id, count| counts.add(Counts::of(state(id), count)));
        self.counts = counts;
    }

    /// # Panics
    ///
    /// If a coordinate exceeds 15.
    #[inline]
    #[must_use]
    pub fn block(&self, x: usize, y: usize, z: usize) -> BlockState {
        state(self.blocks.get(index(x, y, z)))
    }

    /// Places a state, keeps the counters and returns the old state.
    ///
    /// # Panics
    ///
    /// If a coordinate exceeds 15.
    pub fn set_block(&mut self, x: usize, y: usize, z: usize, new: BlockState) -> BlockState {
        let old = state(self.blocks.set(index(x, y, z), new.id()));
        if old != new {
            self.counts.remove(Counts::of(old, 1));
            self.counts.add(Counts::of(new, 1));
        }
        old
    }

    #[must_use]
    pub fn counts(&self) -> Counts {
        self.counts
    }

    #[must_use]
    pub fn blocks(&self) -> &Blocks {
        &self.blocks
    }

    #[must_use]
    pub fn biomes(&self) -> &Biomes {
        &self.biomes
    }

    pub fn biomes_mut(&mut self) -> &mut Biomes {
        &mut self.biomes
    }

    /// Appends the network format (`LevelChunkSection.write`).
    pub fn write(&self, out: &mut Vec<u8>) {
        out.extend(self.counts.non_empty.to_be_bytes());
        out.extend(self.counts.fluids.to_be_bytes());
        self.blocks.write(out);
        self.biomes.write(out);
    }

    /// Reads the network format, advancing `input`. The counters are recomputed: the announced ones
    /// are not trusted.
    ///
    /// # Errors
    ///
    /// If the data is truncated or inconsistent.
    pub fn read(input: &mut &[u8], biome_count: u16) -> Result<Self, Error> {
        let _announced: [u8; 4] = container::take(input)?;
        let blocks = Blocks::read(input, BlockState::COUNT)?;
        Ok(Self::from_parts(blocks, Biomes::read(input, biome_count)?))
    }
}
