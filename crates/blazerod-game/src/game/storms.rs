//! Lightning of its own in a thunderstorm (`ServerLevel.tickThunder`,
//! `findLightningTargetAround`): a lightning rod draws it, else a creature under the sky,
//! else it falls on the ground.

use std::collections::BTreeSet;

use blazerod_data::PoiKind;
use blazerod_world::ChunkPos;
use blazerod_world::heightmap::HeightmapType;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::weather::sees_sky;
use crate::bolt::Bolt;
use crate::chunk_levels::{BLOCK_TICKING_LEVEL, ENTITY_TICKING_LEVEL};
use crate::collision::{BlockView, Bounds};
use crate::entities::{Entity, section};
use crate::loaded_chunks::poi::{Around, Occupancy};

/// A chunk is struck in one tick of this many of a thunderstorm.
const CHANCE: i32 = 100_000;
/// `ServerLevel.findLightningRod`.
const ROD_REACH: i32 = 128;
/// How far around the column of its spot a creature draws the bolt.
const DRAWN: f64 = 3.0;
/// No creature stands farther than this from the section of its box.
const LARGEST: f64 = 4.0;

impl Game {
    /// The strikes of one tick. Nothing is looked at, and nothing drawn, without a storm.
    pub(super) fn tick_thunder(&mut self) {
        if !self.natural_strikes || !self.is_thundering() {
            return;
        }
        for (x, z) in self.thunder_chunks() {
            if self.loot.level.next_int_bounded(CHANCE) == 0 {
                self.strike_in(ChunkPos { x, z });
            }
        }
    }

    /// `tickSpawningChunk`: the chunks someone is close to whose entities tick, each once.
    /// Vanilla goes through them in a random order.
    fn thunder_chunks(&self) -> BTreeSet<(i32, i32)> {
        let players = self.players.values();
        players
            .filter(|p| p.player.game_mode != GameType::Spectator)
            .flat_map(|p| super::spawning::around(p.player.position))
            .filter(|&at| {
                let levels = self.tickets.levels(at);
                levels.simulation <= ENTITY_TICKING_LEVEL
                    && levels.loading <= BLOCK_TICKING_LEVEL
                    && self.chunks.get(at).is_some()
                    && !self.chunks.is_unfinished(at)
            })
            .map(|at| (at.x, at.z))
            .collect()
    }

    /// The bolt which the chunk `at` has drawn.
    pub(super) fn strike_in(&mut self, at: ChunkPos) {
        // `getBlockRandomPos`, whose height the ground replaces.
        let [x, _, z] = self.random_ticks.next();
        let Some(target) = self.lightning_target(at.x * 16 + x, at.z * 16 + z) else {
            return;
        };
        if !self.is_raining_at(target) {
            return;
        }
        let [x, y, z] = target;
        let spot = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
        // The skeleton trap: its horse is not made here, but its bolt harms nothing.
        let trap = self.game_rules.values.spawn_mobs
            && {
                let hard = f64::from(self.effective_difficulty(spot));
                self.loot.level.next_double() < hard * 0.01
            }
            && !self
                .chunks
                .block_state(x, y - 1, z)
                .is_some_and(crate::block::is_lightning_rod);
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut bolt = Bolt::new(self.last_entity_id, uuid, spot);
        bolt.visual_only = trap;
        self.add_entity(bolt);
    }

    /// `findLightningTargetAround`. `None` where no chunk is.
    fn lightning_target(&mut self, x: i32, z: i32) -> Option<[i32; 3]> {
        let top = [x, self.height_at(HeightmapType::MotionBlocking, x, z)?, z];
        if let Some(rod) = self.rod_near(top) {
            return Some(rod);
        }
        let living = self.living_under_the_sky(top);
        if living.is_empty() {
            return Some(top);
        }
        let count = i32::try_from(living.len()).unwrap_or(i32::MAX);
        let drawn = self.loot.level.next_int_bounded(count);
        living.get(usize::try_from(drawn).ok()?).copied()
    }

    /// The first height above the highest block of `kind` in the column of `x`, `z`.
    pub(super) fn height_at(&self, kind: HeightmapType, x: i32, z: i32) -> Option<i32> {
        let chunk = self.chunks.get(ChunkPos {
            x: x >> 4,
            z: z >> 4,
        })?;
        let heights = chunk.chunk.heightmap(kind);
        let height = heights.get((x & 15) as usize, (z & 15) as usize);
        Some(chunk.chunk.min_y() + height as i32)
    }

    /// The space above the closest lightning rod which has nothing over it.
    fn rod_near(&self, center: [i32; 3]) -> Option<[i32; 3]> {
        let rod = PoiKind::from_name("minecraft:lightning_rod")?;
        let around = Around {
            center,
            radius: ROD_REACH,
            occupancy: Occupancy::Any,
        };
        let open = |&([x, y, z], _): &([i32; 3], _)| {
            self.height_at(HeightmapType::WorldSurface, x, z) == Some(y + 1)
        };
        let squared = |at: [i32; 3]| {
            let d = |a: usize| (i64::from(at[a]) - i64::from(center[a])).pow(2);
            d(0) + d(1) + d(2)
        };
        let rods = self.chunks.points_in_range(around, |kind| kind == rod);
        let ([x, y, z], _) = rods.filter(open).min_by_key(|&(at, _)| squared(at))?;
        Some([x, y + 1, z])
    }

    /// The blocks of the living who see the sky, around the column from `top` up. Spectators
    /// are among them, as in vanilla.
    fn living_under_the_sky(&self, [x, y, z]: [i32; 3]) -> Vec<[i32; 3]> {
        let Some(heights) = self.chunks.heights([x, y, z]) else {
            return Vec::new();
        };
        // The block over the highest of the dimension, as vanilla's box.
        let ceiling = *heights.end() + 1;
        let low = [x, y, z].map(|c| f64::from(c) - DRAWN);
        let high = [x, ceiling, z].map(|c| f64::from(c) + 1.0 + DRAWN);
        let meets =
            |bounds: Bounds| (0..3).all(|a| bounds.min[a] < high[a] && bounds.max[a] > low[a]);
        let players = self
            .players
            .iter()
            .filter(|(_, them)| them.player.health > 0.0 && meets(them.bounds()));
        let mut living: Vec<(i32, [f64; 3])> = players
            .map(|(&id, them)| (id, them.player.position))
            .collect();
        let store = &self.entities.store;
        let mut found = Vec::new();
        store.find(
            section(low.map(|c| c - LARGEST)),
            section(high.map(|c| c + LARGEST)),
            None,
            |_, entity| {
                matches!(entity, Entity::Mob(mob)
                    if mob.health > 0.0 && meets(mob.body.bounds()))
            },
            &mut found,
        );
        living.extend(found.into_iter().map(|at| {
            let entity = &store.entry(at).entity;
            (entity.id(), entity.body().position)
        }));
        // Vanilla's order is that of its entity sections.
        living.sort_unstable_by_key(|&(id, _)| id);
        living
            .into_iter()
            .map(|(_, at)| at.map(|c| c.floor() as i32))
            .filter(|&[x, y, z]| {
                let chunk = self.chunks.get(ChunkPos {
                    x: x >> 4,
                    z: z >> 4,
                });
                chunk.is_some_and(|chunk| sees_sky(&self.chunks, chunk, [x, y, z]))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
