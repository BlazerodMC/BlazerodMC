//! The random ticks of `ServerLevel.tickChunk`.

use std::sync::Arc;

use blazerod_data::{BlockState, properties};
use blazerod_world::ChunkPos;
use blazerod_world::section::Section;

use super::Game;
use crate::block::{self, copper};
use crate::chunk_levels::{BLOCK_TICKING_LEVEL, ENTITY_TICKING_LEVEL};
use crate::collision::BlockView;

/// The default of `random_tick_speed`.
const DEFAULT_SPEED: u32 = 3;
/// As many draws as a section has blocks. Vanilla has no limit, and a world could hold the tick
/// for ever.
const MAX_SPEED: u32 = 4096;

/// `Level.addend`.
const ADDEND: i32 = 1_013_904_223;

#[derive(Debug)]
pub(super) struct RandomTicks {
    speed: u32,
    /// The `max_snow_accumulation_height` game rule.
    pub(super) snow_height: u8,
    /// The game rule `spread_vines`.
    spread_vines: bool,
    /// `Level.randValue`: the positions have their own generator.
    pub(super) position: i32,
}

impl RandomTicks {
    pub(super) fn new(seed: i32) -> Self {
        Self {
            speed: DEFAULT_SPEED,
            snow_height: 1,
            spread_vines: true,
            position: seed,
        }
    }

    pub(super) fn with_speed(self, speed: u32) -> Self {
        Self { speed, ..self }
    }

    /// Exchanges what draws the positions of a dimension ([`Game::swap_level`]).
    pub(super) fn swap_level(&mut self, other: &mut i32) {
        let Self {
            position,
            speed: _,
            snow_height: _,
            spread_vines: _,
        } = self;
        std::mem::swap(position, other);
    }

    /// `Level.getBlockRandomPos` within a section.
    pub(super) fn next(&mut self) -> [i32; 3] {
        self.position = self.position.wrapping_mul(3).wrapping_add(ADDEND);
        let value = self.position >> 2;
        [value & 15, value >> 16 & 15, value >> 8 & 15]
    }
}

impl Game {
    /// The game rule `random_tick_speed`: the draws in each section, 0 to stop them.
    pub fn set_random_tick_speed(&mut self, speed: u32) {
        self.random_ticks.speed = speed.min(MAX_SPEED);
    }

    /// The game rule `spread_vines`: without it no vine draws anything.
    pub fn set_vine_spread(&mut self, spread: bool) {
        self.random_ticks.spread_vines = spread;
    }

    #[must_use]
    pub fn vine_spread(&self) -> bool {
        self.random_ticks.spread_vines
    }

    #[must_use]
    pub fn random_tick_speed(&self) -> u32 {
        self.random_ticks.speed
    }

    /// The game rule `max_snow_accumulation_height`, in layers, 0 for no snow.
    pub fn set_max_snow_height(&mut self, layers: u8) {
        self.random_ticks.snow_height = layers.min(8);
    }

    /// Ticks the chunks whose entities tick, as `ChunkMap.forEachBlockTickingChunk`: those the
    /// simulation distance of a player, or a ticket, reaches.
    pub(super) fn tick_random(&mut self) {
        if self.random_ticks.speed == 0 {
            return;
        }
        let tickets = &self.tickets;
        // With whether they hold a block which ticks at random, read while at the chunk.
        let chunks: Vec<(ChunkPos, bool)> = self
            .chunks
            .loaded_chunks()
            .filter(|&(at, _)| {
                let levels = tickets.levels(at);
                levels.simulation <= ENTITY_TICKING_LEVEL && levels.loading <= BLOCK_TICKING_LEVEL
            })
            .filter(|&(at, _)| !self.chunks.is_unfinished(at))
            .collect();
        for (at, ticks) in chunks {
            // What falls may give a quiet chunk its first block which ticks.
            if self.tick_precipitation(at) || ticks {
                self.tick_chunk(at);
            }
        }
    }

    fn tick_chunk(&mut self, at: ChunkPos) {
        let mut section = 0;
        // A rule reads around its block: the chunk waits for its neighbours, as vanilla does.
        // Looked up only once a draw hits, 8 lookups a chunk being too many for all of them.
        let mut surrounded = None;
        // Looked up again after each section: a tick may have changed the chunk.
        while let Some(chunk) = self.chunks.get(at) {
            // Without a walk through its sections, most often all quiet.
            if !chunk.chunk.ticks_at_random() {
                return;
            }
            let rest = chunk.chunk.sections().get(section..).unwrap_or_default();
            let ticks = |section: &Arc<Section>| section.counts().ticking_blocks > 0;
            let Some(skipped) = rest.iter().position(ticks) else {
                return;
            };
            section += skipped;
            let bottom = chunk.chunk.min_y() + section as i32 * 16;
            for _ in 0..self.random_ticks.speed {
                let [x, y, z] = self.random_ticks.next();
                let pos = [at.x * 16 + x, bottom + y, at.z * 16 + z];
                let state = self.chunks.get(at).map(|chunk| {
                    let section = &chunk.chunk.sections()[section];
                    section.block(x as usize, y as usize, z as usize)
                });
                if let Some(state) = state.filter(|state| state.random_ticks())
                    && *surrounded.get_or_insert_with(|| self.chunks.is_surrounded(at))
                {
                    self.random_tick(pos, state);
                }
            }
            section += 1;
        }
    }

    pub(super) fn random_tick(&mut self, pos: [i32; 3], state: BlockState) {
        // Twice, as `ServerLevel.tickChunk` does: the tick of its block, which is the
        // fluid's, then that of the fluid. No other block and fluid both tick.
        if state.block() == blazerod_data::Block::LAVA {
            self.tick_lava(pos);
            return self.tick_lava(pos);
        }
        if state.block().random_tick() == "SaplingBlock" {
            return self.tick_sapling(pos, state);
        }
        if state.block().random_tick() == "MangrovePropaguleBlock" {
            return self.tick_propagule(pos, state);
        }
        if state.block() == blazerod_data::Block::VINE && !self.random_ticks.spread_vines {
            return;
        }
        // A copper chest which somebody looks into does not weather.
        if copper::is_chest(state.block())
            && self.chunks.openers(pos).is_some_and(|count| *count > 0)
        {
            return;
        }
        let Some(heights) = self.chunks.heights(pos) else {
            return;
        };
        // Of what a random tick reads, only farmland reads the rain.
        let farmland = state.block().random_tick() == "FarmlandBlock";
        let rained_above = farmland && self.is_raining_at([pos[0], pos[1] + 1, pos[2]]);
        let sky = block::Sky {
            rained_above,
            darken: self.sky_darken(),
        };
        let random = &mut self.loot.level;
        let mut writes = block::random_tick(&self.chunks, heights, pos, state, random, sky);
        match state.block().random_tick() {
            // `dropResources`, then `removeBlock`: decayed leaves make no particles.
            "LeavesBlock" => self.drop_decayed(pos, state),
            // `destroyBlock`: a melted icicle drops and breaks as any block.
            // One which hangs falls instead, unless it is a tip over something.
            "IcicleBlock" if writes.iter().any(|write| write.1.block() != state.block()) => {
                let [x, y, z] = pos;
                let below = self.chunks.block_state(x, y - 1, z);
                use properties::Thickness::{Tip, TipMerge};
                let thickness = state.get(properties::THICKNESS);
                let tip = matches!(thickness, Some(Tip | TipMerge));
                if block::is_stalactite(state) && (!tip || below.is_some_and(BlockState::air)) {
                    writes.clear();
                    self.chunks.drop_stalactite(pos);
                    self.spawn_fallen();
                } else {
                    self.chunks.destroyed.push((pos, state));
                }
            }
            // `placeGrownFlower`, `placeDeadFlower`: heard and seen as each is placed.
            "ChorusFlowerBlock" => {
                for &(at, new, _) in &writes {
                    if new.block() == blazerod_data::Block::CHORUS_FLOWER {
                        let dead = new.get(blazerod_data::properties::AGE) == Some(5);
                        self.level_event(if dead { 1034 } else { 1033 }, at, 0);
                    }
                }
            }
            // `IceBlock.melt` where water evaporates.
            "IceBlock" if self.chunks.fluid_rules.water_evaporates => {
                for write in &mut writes {
                    write.1 = blazerod_data::Block::AIR.default_state();
                }
            }
            _ => {}
        }
        for (at, new, flags) in writes {
            self.chunks.change_block(at, new, flags);
        }
    }
}

#[cfg(test)]
mod tests;
