//! What the sky does to the blocks (`ServerLevel.tickPrecipitation`): water freezes where it
//! is cold, snow piles up and cauldrons fill.

use blazerod_data::{Block, BlockState, properties};
use blazerod_world::ChunkPos;
use blazerod_world::heightmap::HeightmapType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::weather::{BiomeClimate, Precipitation};
use crate::block;
use crate::collision::BlockView;
use crate::world_change::UPDATE_ALL;

/// Water neither freezes nor takes snow next to a block light of this much.
const MELTING_LIGHT: u8 = 10;

impl Game {
    /// One chance in 48 per unit of tick speed (`ServerLevel.tickChunk`). Whether a column
    /// was looked at.
    pub(super) fn tick_precipitation(&mut self, at: ChunkPos) -> bool {
        let mut looked = false;
        for _ in 0..self.random_tick_speed() {
            if self.loot.level.next_int_bounded(48) == 0 {
                let [x, _, z] = self.random_ticks.next();
                if self.chunks.is_surrounded(at) {
                    self.precipitate(at.x * 16 + x, at.z * 16 + z);
                    looked = true;
                }
            }
        }
        looked
    }

    /// `tickPrecipitation` in the column of `x`, `z`.
    pub(super) fn precipitate(&mut self, x: i32, z: i32) {
        let chunk = self.chunks.get(ChunkPos {
            x: x >> 4,
            z: z >> 4,
        });
        let Some(chunk) = chunk else {
            return;
        };
        let heights = chunk.chunk.heightmap(HeightmapType::MotionBlocking);
        let height = heights.get((x & 15) as usize, (z & 15) as usize);
        let top = [x, chunk.chunk.min_y() + height as i32, z];
        let below = [x, top[1] - 1, z];
        let Some(climate) = self.climate_at(top) else {
            return;
        };
        if self.freezes(climate, below) {
            let ice = Block::ICE.default_state();
            self.chunks.change_block(below, ice, UPDATE_ALL);
        }
        if !self.is_raining() {
            return;
        }
        self.snow_on(climate, top);
        if let Some(falling) = climate.falling(below, self.sea_level()) {
            self.fill_cauldron(below, falling);
        }
    }

    fn block_at(&self, [x, y, z]: [i32; 3]) -> Option<BlockState> {
        self.chunks.block_state(x, y, z)
    }

    /// `Biome.shouldFreeze`: a source of water with something else than water beside it.
    fn freezes(&self, climate: BiomeClimate, pos @ [x, y, z]: [i32; 3]) -> bool {
        // A source, `level` 0, is the default state.
        if climate.warm_enough_to_rain(pos, self.sea_level())
            || self.block_at(pos) != Some(Block::WATER.default_state())
            || self.chunks.block_light(x, y, z) >= MELTING_LIGHT
        {
            return false;
        }
        let beside = [[-1, 0], [1, 0], [0, -1], [0, 1]];
        !beside.into_iter().all(|[dx, dz]| {
            let state = self.block_at([x + dx, y, z + dz]);
            state.is_some_and(block::is_water_at)
        })
    }

    /// `Biome.shouldSnow`, then a first layer or one more.
    fn snow_on(&mut self, climate: BiomeClimate, pos @ [x, y, z]: [i32; 3]) {
        let highest = self.random_ticks.snow_height;
        if highest == 0
            || climate.falling(pos, self.sea_level()) != Some(Precipitation::Snow)
            || self.chunks.block_light(x, y, z) >= MELTING_LIGHT
        {
            return;
        }
        // Nothing above the build height.
        let (Some(state), Some(heights)) = (self.block_at(pos), self.chunks.heights(pos)) else {
            return;
        };
        let snow = Block::SNOW.default_state();
        let there = state.block() == Block::SNOW;
        if !(state.air() || there) || !block::can_survive(&self.chunks, heights, pos, snow) {
            return;
        }
        // Vanilla also lifts the entities out of the higher layer (`pushEntitiesUp`).
        let new = match state.get(properties::LAYERS) {
            Some(layers) if there => (layers < highest)
                .then(|| state.set(properties::LAYERS, layers + 1))
                .flatten(),
            _ => Some(snow),
        };
        if let Some(new) = new {
            self.chunks.change_block(pos, new, UPDATE_ALL);
        }
    }

    /// `handlePrecipitation` of `CauldronBlock` and `LayeredCauldronBlock`.
    fn fill_cauldron(&mut self, pos: [i32; 3], falling: Precipitation) {
        let Some(state) = self.block_at(pos) else {
            return;
        };
        let holds = match state.block() {
            Block::CAULDRON => None,
            Block::WATER_CAULDRON => Some(Precipitation::Rain),
            Block::POWDER_SNOW_CAULDRON => Some(Precipitation::Snow),
            _ => return,
        };
        // Drawn before the cauldron is looked at.
        let chance = match falling {
            Precipitation::Rain => 0.05,
            Precipitation::Snow => 0.1,
        };
        if self.loot.level.next_float() >= chance {
            return;
        }
        let new = match holds {
            None if falling == Precipitation::Rain => Some(Block::WATER_CAULDRON.default_state()),
            None => Some(Block::POWDER_SNOW_CAULDRON.default_state()),
            Some(holds) if holds == falling => state
                .get(properties::LEVEL)
                .filter(|&level| level < 3)
                .and_then(|level| state.set(properties::LEVEL, level + 1)),
            Some(_) => None,
        };
        if let Some(new) = new {
            self.chunks.change_block(pos, new, UPDATE_ALL);
        }
    }
}

#[cfg(test)]
mod tests;
