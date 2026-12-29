//! Heightmaps of a chunk (`world/level/levelgen/Heightmap`).

use blazerod_data::{BlockState, Fluid};

/// The heightmaps vanilla keeps after world generation and saves (`ChunkStatus.FINAL_HEIGHTMAPS`).
/// The two `_WG` heightmaps are only used during generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeightmapType {
    WorldSurface,
    OceanFloor,
    MotionBlocking,
    MotionBlockingNoLeaves,
}

impl HeightmapType {
    /// In identifier order. That of the vanilla chunk packet is not fixed.
    pub const ALL: [Self; 4] = [
        Self::WorldSurface,
        Self::OceanFloor,
        Self::MotionBlocking,
        Self::MotionBlockingNoLeaves,
    ];

    /// Network identifier (`Heightmap.Types`).
    #[must_use]
    pub fn id(self) -> u8 {
        match self {
            Self::WorldSurface => 1,
            Self::OceanFloor => 3,
            Self::MotionBlocking => 4,
            Self::MotionBlockingNoLeaves => 5,
        }
    }

    /// `Types.sendToClient`.
    #[must_use]
    pub fn sent_to_client(self) -> bool {
        self != Self::OceanFloor
    }

    /// `Types.isOpaque`. The tags are those of the vanilla datapack.
    #[inline]
    pub(crate) fn is_opaque(self, state: BlockState) -> bool {
        let fluid = || state.fluid() != Fluid::EMPTY;
        match self {
            Self::WorldSurface => !state.air(),
            Self::OceanFloor => state.blocks_motion_in_heightmap(),
            Self::MotionBlocking => state.blocks_motion_in_heightmap() || fluid(),
            Self::MotionBlockingNoLeaves => state.blocks_motion_in_heightmap_no_leaves() || fluid(),
        }
    }
}

/// For each of the 256 columns, the height above the highest opaque block, counted from the bottom
/// of the world and packed like `util/SimpleBitStorage`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heightmap {
    bits: u8,
    words: Box<[u64]>,
}

impl Heightmap {
    /// Empty heightmap of a world of `height` blocks: `ceillog2(height + 1)` bits per column.
    pub(crate) fn new(height: u32) -> Self {
        let bits = (u32::BITS - height.leading_zeros()) as u8;
        let words = 256usize.div_ceil(usize::from(64 / bits));
        Self {
            bits,
            words: vec![0; words].into(),
        }
    }

    /// Word and shift of a column (`x + z * 16`).
    #[inline]
    fn slot(&self, x: usize, z: usize) -> (usize, usize) {
        assert!(x < 16 && z < 16);
        let (index, per_word) = (z * 16 + x, usize::from(64 / self.bits));
        (index / per_word, index % per_word * usize::from(self.bits))
    }

    /// First free height of the column, counted from the bottom of the world (`getFirstAvailable`
    /// minus `minY`).
    ///
    /// # Panics
    ///
    /// If a coordinate exceeds 15.
    #[inline]
    #[must_use]
    pub fn get(&self, x: usize, z: usize) -> u32 {
        let (word, shift) = self.slot(x, z);
        (self.words[word] >> shift) as u32 & ((1 << self.bits) - 1)
    }

    #[inline]
    pub(crate) fn set(&mut self, x: usize, z: usize, value: u32) {
        let (word, shift) = self.slot(x, z);
        let mask = (1u64 << self.bits) - 1;
        self.words[word] = self.words[word] & !(mask << shift) | u64::from(value) << shift;
    }

    /// Takes saved words back, if their count is right.
    pub(crate) fn load(&mut self, words: &[i64]) -> bool {
        let fits = words.len() == self.words.len();
        if fits {
            for (word, &saved) in self.words.iter_mut().zip(words) {
                *word = saved.cast_unsigned();
            }
        }
        fits
    }

    /// The words sent to the client and saved (`getRawData`).
    #[must_use]
    pub fn words(&self) -> &[u64] {
        &self.words
    }
}
