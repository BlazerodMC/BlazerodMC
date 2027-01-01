//! A new chunk taken to `full`: a chunk read at a status before `spawn` gets, once, the
//! first time its entities are listed, the entities which its generation kept in it and its
//! first animals (`NaturalSpawner.spawnMobsForChunkGeneration`).
//!
//! The work of a tick: 64 chunks looked at and 4 filled at most, so that as many are written
//! for it.

use blazerod_world::ChunkPos;
use blazerod_world::heightmap::HeightmapType;
use blazerod_worldgen::random::{LegacyRandom, Random, RandomSource, WorldgenRandom};

use super::Game;
use super::lists;
use super::place::spawn_bounds;
use crate::collision::{BlockView, Collider, Mover};
use crate::mob::{Category, Pack, Species};

/// Chunks which wait looked at in a tick, and filled.
const LOOKED: usize = 64;
const FILLED: usize = 4;
/// Places tried for each creature of a pack.
const ATTEMPTS: usize = 4;

impl Game {
    /// Gives their first animals to some of the chunks which await them.
    pub(in crate::game) fn populate_chunks(&mut self) {
        let waiting = self.chunks.unpopulated().len().min(LOOKED);
        let mut filled = 0;
        for _ in 0..waiting {
            if filled == FILLED {
                return;
            }
            let Some(pos) = self.chunks.unpopulated().pop_front() else {
                return;
            };
            let Some(loaded) = self.chunks.get(pos) else {
                continue;
            };
            if !loaded.saved().is_some_and(|saved| saved.awaits_creatures()) {
                continue;
            }
            let listed =
                super::super::entities::listed(&self.chunks, &self.tickets, [pos.x, pos.z]);
            if !listed || self.chunks.sendable(pos).is_none() || !self.enter_generated(pos) {
                self.chunks.unpopulated().push_back(pos);
                continue;
            }
            if self.populate(pos) {
                self.chunks.set_populated(pos);
            }
            filled += 1;
        }
    }

    /// The packs of a new chunk. `false`: nothing was made because the server does not have
    /// what was drawn, and the chunk is left for vanilla to fill.
    fn populate(&mut self, chunk: ChunkPos) -> bool {
        // `FlatLevelSource.spawnOriginalMobs` makes none.
        if !self.game_rules.values.spawn_mobs || self.noise_sea_level.is_none() {
            return true;
        }
        let corner = [chunk.x << 4, chunk.z << 4];
        let Some(loaded) = self.chunks.get(chunk) else {
            return false;
        };
        let top = loaded.chunk.min_y() + loaded.chunk.sections().len() as i32 * 16 - 1;
        let Some(biome) = self.biome_at([corner[0], top, corner[1]]) else {
            return false;
        };
        let list = lists::list(biome, Category::Creature);
        if list.is_empty() {
            return true;
        }
        let chance = lists::first_probability(biome).min(0.99);
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
        random.set_decoration_seed(self.loot.world_seed, corner[0], corner[1]);
        let (mut made, mut missing) = (false, false);
        while random.next_float() < chance {
            let Some(entry) = lists::pick(list, &mut random) else {
                break;
            };
            let count = entry.pack(&mut random);
            let [x, z] = corner.map(|c| c + random.next_int_bounded(16));
            match Species::of(&entry.kind) {
                Some(species) => made |= self.first_pack(species, count, [x, z], &mut random),
                None => missing = true,
            }
        }
        made || !missing
    }

    /// One pack, wandering from `start` without leaving its chunk. Whether one was made.
    fn first_pack(
        &mut self,
        species: &'static Species,
        count: i32,
        start: [i32; 2],
        random: &mut WorldgenRandom,
    ) -> bool {
        let low = start.map(|c| c >> 4 << 4);
        let [mut x, mut z] = start;
        let mut others = 0;
        let mut pack = Pack::default();
        for _ in 0..count {
            for _ in 0..ATTEMPTS {
                let Some(y) = self.top_place([x, z]) else {
                    return others > 0;
                };
                let mut success = false;
                if self.on_ground(species, [x, y, z]) {
                    // Kept a width of the creature inside the chunk.
                    let width = f64::from(species.size[0][0]);
                    let within = |at: i32, low: i32| {
                        let low = f64::from(low);
                        f64::from(at).clamp(low + width, low + 16.0 - width)
                    };
                    let position = [within(x, low[0]), f64::from(y), within(z, low[1])];
                    let bounds = spawn_bounds(species, position);
                    let block = position.map(|c| c.floor() as i32);
                    // A refusal here tries the same column again, without a step.
                    if Collider::default().touches(&self.chunks, Mover::default(), bounds)
                        || !self.rule_holds(species, block)
                    {
                        continue;
                    }
                    let yaw = random.next_float() * 360.0;
                    if self.unobstructed(species, bounds) {
                        self.add_new(species, position, yaw, (others, &mut pack));
                        others += 1;
                        success = true;
                    }
                }
                let mut step = || random.next_int_bounded(5) - random.next_int_bounded(5);
                x += step();
                z += step();
                while x < low[0] || x >= low[0] + 16 || z < low[1] || z >= low[1] + 16 {
                    x = start[0] + step();
                    z = start[1] + step();
                }
                if success {
                    break;
                }
            }
        }
        others > 0
    }

    /// `getTopNonCollidingPos`: above the highest block which stops a move and is not leaves,
    /// or in that block if it can be walked through.
    fn top_place(&self, [x, z]: [i32; 2]) -> Option<i32> {
        let chunk = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        let loaded = self.chunks.get(chunk)?;
        let heights = loaded
            .chunk
            .heightmap(HeightmapType::MotionBlockingNoLeaves);
        let free = heights.get((x & 15) as usize, (z & 15) as usize) as i32;
        let y = loaded.chunk.min_y() + free;
        let below = self.chunks.block_state(x, y - 1, z)?;
        Some(if below.pathfindable_land() { y - 1 } else { y })
    }
}

#[cfg(test)]
mod tests;
