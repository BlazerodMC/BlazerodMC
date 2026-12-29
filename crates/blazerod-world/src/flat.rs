//! Terrain of the flat world (`world/level/levelgen/FlatLevelSource`).

use std::sync::Arc;

use blazerod_data::{Block, BlockState};

use crate::{ChunkPos, chunk::Chunk, section::Section};

/// A layer of `FlatLevelGeneratorSettings` (`FlatLayerInfo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layer {
    pub height: u16,
    pub block: Block,
}

/// The part of `FlatLevelGeneratorSettings` that determines the terrain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlatSettings {
    /// From bottom to top.
    pub layers: Vec<Layer>,
    /// Identifier in the biome registry.
    pub biome: u16,
}

impl FlatSettings {
    /// `FlatLevelGeneratorSettings.getDefault`; `plains` is the identifier of this biome.
    #[must_use]
    pub fn default_with(plains: u16) -> Self {
        let layer = |height, block| Layer { height, block };
        Self {
            layers: vec![
                layer(1, Block::BEDROCK),
                layer(2, Block::DIRT),
                layer(1, Block::GRASS_BLOCK),
            ],
            biome: plains,
        }
    }

    /// `FlatLevelSource.getSeaLevel`.
    pub const SEA_LEVEL: i32 = -63;

    /// `FlatLevelSource.getSpawnHeight`: the top of the layers, air included, in a world of
    /// `height` blocks from `min_y`.
    #[must_use]
    pub fn spawn_height(&self, min_y: i32, height: u16) -> i32 {
        let layers: usize = self.layers.iter().map(|l| usize::from(l.height)).sum();
        // At most `height`, which fits in a `u16`.
        min_y + layers.min(usize::from(height)) as i32
    }

    /// The generator of a world of `height` blocks from `min_y`, with `biome_count` biomes in the
    /// registry. Layers that exceed the top of the world are ignored.
    ///
    /// A layer that does not stop `MOTION_BLOCKING` (torch, grass, `cave_air`) is placed after the
    /// others, as vanilla does at the features step (`adjustGenerationSettings`). Deviation: the
    /// very first chunks of a vanilla run, before this first step, place it with the others, which
    /// can change the order of a palette, not the blocks.
    ///
    /// # Panics
    ///
    /// If `min_y` or `height` is not a multiple of 16, if `height` is zero or if the biome is
    /// outside the registry.
    #[must_use]
    pub fn generator(&self, min_y: i32, height: u16, biome_count: u16) -> FlatGenerator {
        assert!(height % 16 == 0);
        let states: Vec<BlockState> = self
            .layers
            .iter()
            .flat_map(|l| std::iter::repeat_n(l.block.default_state(), usize::from(l.height)))
            .take(usize::from(height))
            .collect();
        // The sections above the layers are identical: only one in memory.
        let empty = Arc::new(Section::new(self.biome, biome_count));
        let mut sections: Vec<Arc<Section>> = states
            .chunks(16)
            .map(|layers| Arc::new(Section::from_layers(layers, self.biome, biome_count)))
            .collect();
        sections.resize(usize::from(height / 16), empty);
        FlatGenerator {
            prototype: Chunk::new(ChunkPos { x: 0, z: 0 }, min_y, sections),
        }
    }
}

/// All chunks of a flat world are identical except for position: only one is built, the others are
/// copies of it.
#[derive(Debug, Clone)]
pub struct FlatGenerator {
    pub(crate) prototype: Chunk,
}

impl FlatGenerator {
    /// The chunk at `pos`, which shares its sections with the others until the first write.
    #[must_use]
    pub fn generate(&self, pos: ChunkPos) -> Chunk {
        self.prototype.at(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_height_counts_air_and_stops_at_the_top() {
        let mut settings = FlatSettings::default_with(0);
        assert_eq!(settings.spawn_height(-64, 384), -60);
        assert_eq!(FlatSettings::SEA_LEVEL, -63);
        settings.layers.push(Layer {
            height: 4064,
            block: Block::AIR,
        });
        assert_eq!(settings.spawn_height(-64, 384), 320);
        settings.layers.clear();
        assert_eq!(settings.spawn_height(-64, 384), -64);
    }
}
