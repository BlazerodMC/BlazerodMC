//! The block ticks of fire, which need the players, the difficulty and the biome around it
//! (`FireBlock.tick`), and what writes a fire into the world.

use std::collections::HashSet;
use std::sync::LazyLock;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, BlockState, WORLDGEN};
use blazerod_world::ChunkPos;
use blazerod_world::save::{Difficulty, GameType};
use blazerod_world::ticks::NORMAL_PRIORITY;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::weather::{Precipitation, falls_at};
use crate::block::{self, FireWorld, Surroundings};
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;

/// The default of `fire_spread_radius_around_player`.
pub(super) const SPREAD_RADIUS: i32 = 128;

/// The ids of the biomes with `minecraft:gameplay/increased_fire_burnout`.
static DAMP: LazyLock<HashSet<u16>> = LazyLock::new(|| {
    let short = |name: &'static str| name.strip_prefix("minecraft:").unwrap_or(name);
    let damp: HashSet<&str> = WORLDGEN
        .iter()
        .filter(|(registry, _)| *registry == "worldgen/biome")
        .flat_map(|(_, entries)| entries.iter())
        .filter(|(_, json)| {
            let biome = serde_json::from_str::<serde_json::Value>(json).ok();
            let attribute = biome.as_ref().and_then(|biome| {
                biome
                    .get("attributes")?
                    .get("minecraft:gameplay/increased_fire_burnout")
            });
            attribute.and_then(serde_json::Value::as_bool) == Some(true)
        })
        .map(|&(name, _)| short(name))
        .collect();
    let names = WORLDGEN_BIOME.registry.entries.iter().enumerate();
    names
        .filter(|(_, name)| damp.contains(short(name)))
        .filter_map(|(id, _)| u16::try_from(id).ok())
        .collect()
});

impl FireWorld for LoadedChunks {
    fn set(&mut self, pos: [i32; 3], state: BlockState, flags: u16) {
        let asked = std::mem::replace(&mut self.fire_asks, true);
        self.change_block(pos, state, flags);
        self.fire_asks = asked;
    }

    fn raining_at(&self, pos: [i32; 3]) -> bool {
        let sea = self.raining_over;
        sea.is_some_and(|sea| falls_at(self, sea, pos) == Some(Precipitation::Rain))
    }

    // The End is the dimension with no portal of the Nether.
    fn bedrock_burns(&self) -> bool {
        self.no_portals
    }

    fn prime(&mut self, pos: [i32; 3]) {
        if !self.tnt_inert {
            self.primed.push(pos);
        }
    }

    fn schedule(&mut self, pos: [i32; 3], delay: i32) {
        self.schedule_tick(pos, Block::FIRE, delay, NORMAL_PRIORITY);
    }
}

impl Game {
    /// The game rule `fire_spread_radius_around_player`: how close to a player a fire must be
    /// to change, anywhere with -1, nowhere with 0.
    pub fn set_fire_spread_radius(&mut self, radius: i32) {
        self.fire_spread_radius = radius;
    }

    #[must_use]
    pub fn fire_spread_radius(&self) -> i32 {
        self.fire_spread_radius
    }

    /// `ServerLevel.canSpreadFireAround`.
    pub(super) fn fire_spreads_around(&self, pos: [i32; 3]) -> bool {
        let radius = self.fire_spread_radius;
        radius == -1
            || self.players.values().any(|playing| {
                let player = &playing.player;
                let square: f64 = (0..3)
                    .map(|i| (player.position[i] - f64::from(pos[i])).powi(2))
                    .sum();
                player.game_mode != GameType::Spectator && square.sqrt() < f64::from(radius)
            })
    }

    /// The random tick of the lava at `pos`.
    pub(super) fn tick_lava(&mut self, pos: [i32; 3]) {
        if !self.fire_spreads_around(pos) {
            return;
        }
        if let Some(heights) = self.chunks.heights(pos) {
            block::lava_tick(&mut self.chunks, heights, pos, &mut self.loot.level);
        }
    }

    /// The due tick of the fire at `pos`: it asks for the next one, then lives if it may.
    pub(super) fn tick_fire(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let state = self.chunks.block_state(x, y, z);
        let Some(state) = state.filter(|state| state.block() == Block::FIRE) else {
            return;
        };
        let delay = 30 + self.loot.level.next_int_bounded(10);
        self.chunks.schedule(pos, delay);
        if !self.fire_spreads_around(pos) {
            return;
        }
        let chunk = self.chunks.get(ChunkPos {
            x: x >> 4,
            z: z >> 4,
        });
        let (Some(chunk), Some(heights)) = (chunk, self.chunks.heights(pos)) else {
            return;
        };
        let around = Surroundings {
            damp: DAMP.contains(&chunk.chunk.biome(x, y, z)),
            heights,
            difficulty: match self.rules.difficulty {
                Difficulty::Peaceful => 0,
                Difficulty::Easy => 1,
                Difficulty::Normal => 2,
                Difficulty::Hard => 3,
            },
        };
        self.chunks.raining_over = self.is_raining().then(|| self.sea_level());
        block::fire_tick(&mut self.chunks, &around, pos, state, &mut self.loot.level);
    }
}

#[cfg(test)]
mod tests;
