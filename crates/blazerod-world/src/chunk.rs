//! Chunk in memory: the part of `world/level/chunk/LevelChunk` that depends neither on light, nor
//! block entities, nor neighbors.
//!
//! No lock: the region that ticks it is its only owner. The section list, each section and the
//! heightmaps are shared copy-on-write, so a clone is a cheap snapshot.

use std::{cmp::Ordering, sync::Arc};

use blazerod_data::{Block, BlockState};

use crate::{
    ChunkPos,
    heightmap::{Heightmap, HeightmapType},
    section::{self, Section},
};

#[derive(Debug, Clone)]
pub struct Chunk {
    pos: ChunkPos,
    min_y: i32,
    /// Without any more indirection: reading a block goes through here.
    sections: Arc<[Arc<Section>]>,
    /// In the order of [`HeightmapType::ALL`].
    heightmaps: Arc<[Heightmap; 4]>,
    /// The blocks which tick at random, in all the sections.
    random_ticking: u32,
}

impl Chunk {
    /// `min_y` is the bottom of the dimension and `sections` goes from bottom to top: their count
    /// gives the world height. The heightmaps are computed.
    ///
    /// # Panics
    ///
    /// If `min_y` is not a multiple of 16 or if there are no sections.
    #[must_use]
    pub fn new(pos: ChunkPos, min_y: i32, sections: Vec<Arc<Section>>) -> Self {
        Self::with_heightmaps(pos, min_y, sections, [None; 4])
    }

    /// [`Self::new`] with the saved heightmap words, in the order of [`HeightmapType::ALL`]: only
    /// the missing heightmaps or those of another length are computed (`Heightmap.setRawData`).
    ///
    /// # Panics
    ///
    /// Like [`Self::new`].
    #[must_use]
    pub fn with_heightmaps(
        pos: ChunkPos,
        min_y: i32,
        sections: Vec<Arc<Section>>,
        saved: [Option<&[i64]>; 4],
    ) -> Self {
        assert!(min_y % 16 == 0, "min_y between two sections");
        assert!(!sections.is_empty(), "no sections");
        let height = sections.len() as u32 * 16;
        let counted = |section: &Arc<Section>| u32::from(section.counts().ticking_blocks);
        let random_ticking = sections.iter().map(counted).sum();
        let mut chunk = Self {
            pos,
            min_y,
            sections: sections.into(),
            heightmaps: Arc::new(HeightmapType::ALL.map(|_| Heightmap::new(height))),
            random_ticking,
        };
        let mut missing = 0;
        for (i, words) in saved.into_iter().enumerate() {
            if !words.is_some_and(|words| Arc::make_mut(&mut chunk.heightmaps)[i].load(words)) {
                missing |= 1 << i;
            }
        }
        if missing != 0 {
            chunk.prime_heightmaps(missing);
        }
        chunk
    }

    /// The same chunk at `pos`: sections and heightmaps stay shared.
    pub(crate) fn at(&self, pos: ChunkPos) -> Self {
        Self {
            pos,
            ..self.clone()
        }
    }

    /// `Heightmap.primeHeightmaps` of the heightmaps whose bit is in `missing`.
    fn prime_heightmaps(&mut self, missing: u8) {
        let filled = |section: &Arc<Section>| section.counts().non_empty != 0;
        let top = self.sections.iter().rposition(filled).map_or(0, |i| i + 1) as i32 * 16;
        let heightmaps = Arc::make_mut(&mut self.heightmaps);
        for z in 0..16 {
            for x in 0..16 {
                // One bit per heightmap still without a height.
                let mut remaining = missing;
                for y in (0..top).rev() {
                    let state = block_at(&self.sections, self.min_y, x, self.min_y + y, z);
                    if state == Block::AIR.default_state() {
                        continue;
                    }
                    for (i, kind) in HeightmapType::ALL.into_iter().enumerate() {
                        if remaining & 1 << i != 0 && kind.is_opaque(state) {
                            heightmaps[i].set(x as usize, z as usize, y as u32 + 1);
                            remaining &= !(1 << i);
                        }
                    }
                    if remaining == 0 {
                        break;
                    }
                }
            }
        }
    }

    #[must_use]
    pub fn pos(&self) -> ChunkPos {
        self.pos
    }

    #[must_use]
    pub fn min_y(&self) -> i32 {
        self.min_y
    }

    /// From bottom to top, for sending and saving.
    #[must_use]
    pub fn sections(&self) -> &[Arc<Section>] {
        &self.sections
    }

    #[must_use]
    pub fn heightmap(&self, kind: HeightmapType) -> &Heightmap {
        &self.heightmaps[kind as usize]
    }

    /// Whether a block of the chunk ticks at random.
    #[must_use]
    pub fn ticks_at_random(&self) -> bool {
        self.random_ticking != 0
    }

    /// `LevelChunk.getBlockState`: air outside the world height and in a section with no other
    /// block. Only the low 4 bits of `x` and `z` count.
    #[must_use]
    pub fn block(&self, x: i32, y: i32, z: i32) -> BlockState {
        block_at(&self.sections, self.min_y, x, y, z)
    }

    /// `ChunkAccess.getBiome`: `y` is clamped into the world height.
    #[must_use]
    pub fn biome(&self, x: i32, y: i32, z: i32) -> u16 {
        let max_y = self.min_y + self.sections.len() as i32 * 16 - 1;
        let y = y.clamp(self.min_y, max_y);
        let section = &self.sections[((y - self.min_y) >> 4) as usize];
        section.biomes().get(local(x, y, z))
    }

    /// `LevelChunk.setBlockState`: returns the old state, or `None` if nothing changes. Outside the
    /// world height nothing is written, as with `Level.setBlock`.
    pub fn set_block(&mut self, x: i32, y: i32, z: i32, state: BlockState) -> Option<BlockState> {
        let index = section_index(self.min_y, y).filter(|&i| i < self.sections.len())?;
        let (lx, ly, lz) = ((x & 15) as usize, (y & 15) as usize, (z & 15) as usize);
        let section = &self.sections[index];
        // In a section with no other block, no air is written, `cave_air` included.
        if section.counts().non_empty == 0 && state.air() || section.block(lx, ly, lz) == state {
            return None;
        }
        let old = self.set_section_block(x, y, z, state)?;
        self.update_heightmaps(x, y, z, state);
        Some(old)
    }

    /// Writes as `ProtoChunk.setBlockState` does while a chunk is generated: of the airs,
    /// only `minecraft:air` is left out of a section with no other block.
    pub fn set_generated_block(&mut self, x: i32, y: i32, z: i32, state: BlockState) {
        let empty = |i: usize| {
            self.sections
                .get(i)
                .is_some_and(|s| s.counts().non_empty == 0)
        };
        if state == Block::AIR.default_state() && section_index(self.min_y, y).is_some_and(empty) {
            return;
        }
        if self.set_section_block(x, y, z, state).is_some() {
            self.update_heightmaps(x, y, z, state);
        }
    }

    /// Writes into the section alone, as features writing through `BulkSectionAccess` do:
    /// the heightmaps stay as they are. The former state, if `y` is within the chunk.
    pub fn set_section_block(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        state: BlockState,
    ) -> Option<BlockState> {
        let index = section_index(self.min_y, y).filter(|&i| i < self.sections.len())?;
        let (lx, ly, lz) = ((x & 15) as usize, (y & 15) as usize, (z & 15) as usize);
        let section = &mut Arc::make_mut(&mut self.sections)[index];
        let old = Arc::make_mut(section).set_block(lx, ly, lz, state);
        self.random_ticking += u32::from(state.random_ticks());
        self.random_ticking -= u32::from(old.random_ticks());
        Some(old)
    }

    fn update_heightmaps(&mut self, x: i32, y: i32, z: i32, state: BlockState) {
        let (lx, lz) = ((x & 15) as usize, (z & 15) as usize);
        let y = (y - self.min_y) as u32;
        let maps = Arc::make_mut(&mut self.heightmaps);
        for (kind, map) in HeightmapType::ALL.into_iter().zip(maps) {
            let first = map.get(lx, lz);
            match (y + 1).cmp(&first) {
                Ordering::Greater if kind.is_opaque(state) => map.set(lx, lz, y + 1),
                // The top block no longer counts: the height goes down to the next one.
                Ordering::Equal if !kind.is_opaque(state) => {
                    let opaque = |&height: &u32| {
                        let y = self.min_y + height as i32 - 1;
                        kind.is_opaque(block_at(&self.sections, self.min_y, x, y, z))
                    };
                    map.set(lx, lz, (1..first).rev().find(opaque).unwrap_or(0));
                }
                _ => {}
            }
        }
    }
}

/// Rank of the section that contains `y`, `None` below the world.
fn section_index(min_y: i32, y: i32) -> Option<usize> {
    usize::try_from((y >> 4) - (min_y >> 4)).ok()
}

fn local(x: i32, y: i32, z: i32) -> usize {
    section::index((x & 15) as usize, (y & 15) as usize, (z & 15) as usize)
}

fn block_at(sections: &[Arc<Section>], min_y: i32, x: i32, y: i32, z: i32) -> BlockState {
    match section_index(min_y, y).and_then(|i| sections.get(i)) {
        Some(section) if section.counts().non_empty != 0 => {
            section.block((x & 15) as usize, (y & 15) as usize, (z & 15) as usize)
        }
        _ => Block::AIR.default_state(),
    }
}
