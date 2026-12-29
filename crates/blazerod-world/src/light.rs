//! Light of a chunk per section (`world/level/lighting`): the engine, for blocks and sky, and the
//! direct computation for the flat world.

mod area;
mod engine;
mod occlusion;
mod shared;
mod sky;
mod store;
mod update;

use std::sync::Arc;

use blazerod_data::{Block, BlockState};

use crate::flat::FlatGenerator;

pub use area::LightArea;
pub use engine::LightEngine;
use occlusion::DOWN;
pub use occlusion::faces_block;
pub use sky::SkySources;
pub use store::{Arrival, ChangedSections, LightStore, Update};
pub use update::has_different_light_properties;

/// The light of one type in a section (`DataLayer`, or its absence).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionLight {
    /// The engine keeps nothing for this section: nothing is sent.
    Absent,
    /// All 4,096 blocks at the same level, from 0 to 15.
    ///
    /// `Uniform(0)` is an empty `DataLayer`: signaled to the client by a bit, without an array.
    /// Unlike vanilla, it is saved, and a single-level array read back from disk becomes one again
    /// (`ARCHITECTURE.md`).
    Uniform(u8),
    /// Half a byte per block, ordered by `y`, `z` then `x`, the even `x` in the low bits.
    Data(Arc<[u8; 2048]>),
    /// An array read back for a section the engine does not keep: the engine does not see it, and
    /// takes it back when the section is created. It is sent and saved like `Data`.
    Waiting(Arc<[u8; 2048]>),
}

impl SectionLight {
    /// Does the engine keep the section?
    fn stored(&self) -> bool {
        !matches!(self, Self::Absent | Self::Waiting(_))
    }

    fn at(&self, cell: usize) -> u8 {
        match self {
            Self::Uniform(level) => *level,
            Self::Data(data) | Self::Waiting(data) => data[cell / 2] >> (cell % 2 * 4) & 15,
            Self::Absent => 0,
        }
    }
}

/// From bottom to top, from the section below the world to the one above: two more than the chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkLight {
    pub sky: Box<[SectionLight]>,
    pub block: Box<[SectionLight]>,
}

impl ChunkLight {
    /// Nothing computed, for a chunk of `sections` sections.
    #[must_use]
    pub fn absent(sections: usize) -> Self {
        let layer = || vec![SectionLight::Absent; sections + 2].into();
        Self {
            sky: layer(),
            block: layer(),
        }
    }

    /// `getRawBrightness(pos, 0)` in a dimension with a sky, for the cell `y << 8 | z << 4 | x`
    /// of a section, `section` counting from the one below the world.
    #[must_use]
    pub fn brightness(&self, section: usize, cell: usize) -> u8 {
        let block = self.block_brightness(section, cell);
        block.max(self.sky_brightness(section, cell))
    }

    /// The light of the sky alone, as it is stored: not darkened by the time of day.
    pub fn sky_brightness(&self, section: usize, cell: usize) -> u8 {
        // Without sky light of its own, a section has that of the bottom of the next one up
        // which has some; above them all, the sky.
        let above = self.sky.iter().enumerate().skip(section);
        let mut stored = above.filter(|(_, layer)| layer.stored());
        match stored.next() {
            Some((found, layer)) if found == section => layer.at(cell),
            Some((_, layer)) => layer.at(cell & 0xff),
            None => 15,
        }
    }

    /// The light of blocks alone.
    pub fn block_brightness(&self, section: usize, cell: usize) -> u8 {
        let layer = self.block.get(section).filter(|layer| layer.stored());
        layer.map_or(0, |layer| layer.at(cell))
    }
}

/// Between two stacked blocks.
fn occludes(upper: BlockState, lower: BlockState) -> bool {
    faces_block(upper, lower, DOWN)
}

/// Level passing from `from` to its vertical neighbor `to`.
fn passed(level: u8, to: BlockState, blocked: bool) -> u8 {
    if blocked {
        0
    } else {
        level.saturating_sub(to.light_dampening().max(1))
    }
}

/// A section from its 16 levels, bottom to top.
fn section(levels: &[u8]) -> SectionLight {
    if levels.iter().all(|&level| level == levels[0]) {
        return SectionLight::Uniform(levels[0]);
    }
    let mut data = [0; 2048];
    for (slice, &level) in data.chunks_mut(128).zip(levels) {
        slice.fill(level * 0x11);
    }
    SectionLight::Data(Arc::new(data))
}

impl FlatGenerator {
    /// The light common to all chunks. Since the terrain is the same everywhere, light only depends
    /// on `y`: nothing usefully passes from one column to its neighbor, and one descent then one
    /// ascent are enough.
    #[must_use]
    pub fn light(&self, has_sky_light: bool) -> ChunkLight {
        let chunk = &self.prototype;
        let count = chunk.sections().len() + 2;
        let bottom = chunk.min_y() - 16;
        let air = Block::AIR.default_state();
        let states: Vec<BlockState> = (0..count * 16)
            .map(|y| chunk.block(0, bottom + y as i32, 0))
            .collect();
        let above = |y: usize| states.get(y + 1).copied().unwrap_or(air);

        // Whether section `i` has a block; the first one is below the world.
        let filled = |i: usize| {
            let section = i.checked_sub(1).and_then(|i| chunk.sections().get(i));
            section.is_some_and(|s| s.counts().non_empty != 0)
        };

        let mut sky = vec![0; states.len()];
        let (mut source, mut level) = (true, 15);
        for y in (0..states.len()).rev() {
            let blocked = occludes(above(y), states[y]);
            // `ChunkSkyLightSources` looks at no contact in an empty section, nor with the block
            // placed above it.
            if filled(y / 16) {
                source &= states[y].light_dampening() == 0 && !blocked;
            }
            if !source {
                level = passed(level, states[y], blocked);
            }
            sky[y] = level;
        }

        let mut block: Vec<u8> = states.iter().map(|state| state.light_emission()).collect();
        for y in (0..states.len() - 1).rev() {
            let blocked = occludes(states[y + 1], states[y]);
            block[y] = block[y].max(passed(block[y + 1], states[y], blocked));
        }
        for y in 1..states.len() {
            let blocked = occludes(states[y], states[y - 1]);
            block[y] = block[y].max(passed(block[y - 1], states[y], blocked));
        }

        // The engine keeps a section if it or a neighbor has a block.
        let layer = |levels: &[u8], kept: bool| {
            let sections = levels.chunks(16).enumerate().map(|(i, levels)| {
                let stored = filled(i) || filled(i + 1) || i > 0 && filled(i - 1);
                if kept && stored {
                    section(levels)
                } else {
                    SectionLight::Absent
                }
            });
            sections.collect()
        };
        ChunkLight {
            sky: layer(&sky, has_sky_light),
            block: layer(&block, true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_is_the_brighter_layer_and_the_sky_comes_from_above() {
        let mut light = ChunkLight::absent(2);
        // No layer at all: under the open sky.
        assert_eq!(light.brightness(1, 0), 15);
        let mut data = [0; 2048];
        data[0] = 0x52;
        data[128] = 0x11;
        light.sky[2] = SectionLight::Data(Arc::new(data));
        light.block[1] = SectionLight::Uniform(3);
        assert_eq!(light.brightness(2, 0), 2);
        assert_eq!(light.brightness(2, 1), 5);
        // Below, the bottom of the section above, whatever the height in this one.
        assert_eq!(light.brightness(1, 1), 5);
        assert_eq!(light.brightness(1, 9 << 8), 3);
    }
}
