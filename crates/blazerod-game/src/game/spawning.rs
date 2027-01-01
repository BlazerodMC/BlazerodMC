//! Which chunks natural spawning may use in a tick and for which categories
//! (`ServerChunkCache.tickChunks`, `NaturalSpawner.SpawnState`, `LocalMobCapCalculator`).
//!
//! The work of a tick: the spawn chunks are counted again only when a player changes chunk,
//! the creatures not at all (`entities/census.rs`). A player costs one sum of the counts of
//! the chunks around them, 225 at most; at every cap, that is all: none of their chunks is
//! looked at again.

use std::collections::{HashMap, HashSet};

use blazerod_world::ChunkPos;
use blazerod_world::save::{Difficulty, GameType};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

mod costs;
mod first;
mod lists;
mod overrides;
pub(super) mod place;
pub(super) mod slime;

use super::Game;
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::entities::census::Counts;
use crate::mob::Category;

/// `MAGIC_NUMBER`: the chunks of the square for which a cap is that of its category.
const SQUARE: usize = 17 * 17;
/// How far in chunks, each way, a player brings spawn chunks.
const REACH: i32 = 8;
/// `playerIsCloseEnoughForSpawning`: nearer than this, horizontally, to the middle of a chunk.
const NEAR: f64 = 128.0;
/// Between two tries of the categories which persist.
const PERSISTENT_EVERY: i64 = 400;

/// What is remembered from one tick to the next.
#[derive(Debug, Default)]
pub(super) struct Spawning {
    /// The chunks of the players, sorted, and how many chunks they make.
    counted_from: Vec<(i32, i32)>,
    count: usize,
    /// The columns drawn and the places looked at since the start.
    #[cfg(test)]
    pub(super) columns: usize,
    #[cfg(test)]
    places: usize,
}

/// What one tick may spawn.
#[derive(Debug, Default)]
pub(super) struct Round {
    /// Those under their global cap.
    pub(super) categories: Vec<Category>,
    /// Shuffled.
    pub(super) chunks: Vec<ChunkPos>,
    /// The counts around each player who is under a cap.
    players: Vec<Counts>,
    /// Those players near each chunk.
    near: HashMap<ChunkPos, Vec<usize>>,
    /// Where the creatures which weigh on a biome are, and by how much, once asked for.
    charges: Option<Vec<([i32; 3], f64)>>,
}

impl Round {
    /// `canSpawnForCategoryLocal`: a player near the chunk is under the cap.
    pub(super) fn allows(&self, chunk: ChunkPos, category: Category) -> bool {
        let near = self.near.get(&chunk).map_or(&[][..], Vec::as_slice);
        near.iter()
            .any(|&player| self.players[player][category.index()] < category.cap())
    }

    /// `addMob`: a creature made in the chunk counts at once for the players near it.
    pub(super) fn spawned(&mut self, chunk: ChunkPos, category: Category) {
        for &player in self.near.get(&chunk).into_iter().flatten() {
            self.players[player][category.index()] += 1;
        }
    }
}

/// `euclideanDistanceSquared`, against [`NEAR`].
fn close(chunk: ChunkPos, [x, _, z]: [f64; 3]) -> bool {
    let middle = |at: i32| f64::from(at) * 16.0 + 8.0;
    let [east, south] = [middle(chunk.x) - x, middle(chunk.z) - z];
    east * east + south * south < NEAR * NEAR
}

fn chunk_of([x, _, z]: [f64; 3]) -> (i32, i32) {
    ((x.floor() as i32) >> 4, (z.floor() as i32) >> 4)
}

/// The chunks a player at `position` is close to.
pub(super) fn around(position: [f64; 3]) -> impl Iterator<Item = ChunkPos> {
    let (x, z) = chunk_of(position);
    let each = -REACH..=REACH;
    each.clone()
        .flat_map(move |dx| each.clone().map(move |dz| (dx, dz)))
        .map(move |(dx, dz)| ChunkPos {
            x: x.saturating_add(dx),
            z: z.saturating_add(dz),
        })
        .filter(move |&chunk| close(chunk, position))
}

/// `Util.shuffle`.
fn shuffle<T>(values: &mut [T], random: &mut LegacyRandom) {
    for left in (2..=values.len()).rev() {
        let drawn = random.next_int_bounded(i32::try_from(left).unwrap_or(i32::MAX));
        values.swap(left - 1, usize::try_from(drawn).unwrap_or(0));
    }
}

impl Game {
    /// `getNaturalSpawnChunkCount`: the chunks of the squares around the players, the
    /// spectators among them (`spectators_generate_chunks`).
    fn spawn_chunk_count(&mut self) -> usize {
        let players = self.players.values();
        let mut from: Vec<(i32, i32)> = players
            .map(|playing| chunk_of(playing.player.position))
            .collect();
        from.sort_unstable();
        from.dedup();
        if from != self.spawning.counted_from {
            let square = |&(x, z): &(i32, i32)| {
                (-REACH..=REACH)
                    .flat_map(move |dx| (-REACH..=REACH).map(move |dz| (x + dx, z + dz)))
            };
            let chunks: HashSet<(i32, i32)> = from.iter().flat_map(square).collect();
            self.spawning.count = chunks.len();
            self.spawning.counted_from = from;
        }
        self.spawning.count
    }

    /// The chunks which someone is close to have a tick more lived in them, those which
    /// tick blocks (`tickSpawningChunk`): the local difficulty grows with it.
    pub(super) fn live_in_chunks(&self) {
        let players = self.players.values();
        for playing in players.filter(|p| p.player.game_mode != GameType::Spectator) {
            for at in around(playing.player.position) {
                if self.tickets.levels(at).loading <= BLOCK_TICKING_LEVEL
                    && let Some(chunk) = self.chunks.get(at)
                {
                    chunk.live(self.time);
                }
            }
        }
    }

    /// The categories which the rules and the hour allow in this tick.
    fn tried_categories(&self) -> Vec<Category> {
        if !self.game_rules.values.spawn_mobs {
            return Vec::new();
        }
        let monsters =
            self.game_rules.values.spawn_monsters && self.rules.difficulty != Difficulty::Peaceful;
        let persistent = self.time % PERSISTENT_EVERY == 0;
        // Monsters first, as `MobCategory` declares them: the draws of a chunk follow.
        Category::ALL
            .into_iter()
            .rev()
            .filter(|c| (monsters || c.friendly()) && (persistent || !c.persistent()))
            .collect()
    }

    /// The categories of this tick under their global cap.
    fn open_categories(&mut self) -> Vec<Category> {
        let tried = self.tried_categories();
        if tried.is_empty() {
            return tried;
        }
        let chunks = self.spawn_chunk_count();
        let census = self.entities.store.census();
        let cap = |c: Category| c.cap() as usize * chunks / SQUARE;
        tried
            .into_iter()
            .filter(|&c| (census.total[c.index()] as usize) < cap(c))
            .collect()
    }

    /// What this tick may spawn, with the caps as they stand at its start.
    pub(super) fn spawn_round(&mut self) -> Round {
        debug_assert!(self.entities.store.census_is_exact());
        let mut round = Round {
            categories: self.open_categories(),
            ..Round::default()
        };
        if round.categories.is_empty() {
            return round;
        }
        let census = self.entities.store.census();
        let players = self.players.values();
        for playing in players.filter(|p| p.player.game_mode != GameType::Spectator) {
            let position = playing.player.position;
            let mut counts = Counts::default();
            if !census.chunks.is_empty() {
                for chunk in around(position) {
                    if let Some(found) = census.chunks.get(&[chunk.x, chunk.z]) {
                        counts = std::array::from_fn(|i| counts[i] + found[i]);
                    }
                }
            }
            let under = |c: &Category| counts[c.index()] < c.cap();
            // At every cap: none of their chunks is looked at again.
            if !round.categories.iter().any(under) {
                continue;
            }
            let player = round.players.len();
            round.players.push(counts);
            for chunk in around(position) {
                round.near.entry(chunk).or_default().push(player);
            }
        }
        let edges = self.border.edges();
        let inside = |chunk: &ChunkPos| within(edges, *chunk);
        let (chunks, tickets) = (&self.chunks, &self.tickets);
        round.chunks = round
            .near
            .keys()
            .copied()
            .filter(|&at| super::entities::listed(chunks, tickets, [at.x, at.z]) && inside(&at))
            .filter(|&at| !chunks.is_unfinished(at))
            .collect();
        // The map gives no order of its own.
        round.chunks.sort_unstable_by_key(|at| (at.x, at.z));
        shuffle(&mut round.chunks, &mut self.entities.random);
        round
    }
}

/// `WorldBorder.isWithinBounds` of a chunk: both its corners, against `[west, north, east,
/// south]`.
fn within([west, north, east, south]: [f64; 4], chunk: ChunkPos) -> bool {
    let low = |at: i32| f64::from(at) * 16.0;
    let fits = |at: i32, from: f64, to: f64| low(at) >= from && low(at) + 15.0 < to;
    fits(chunk.x, west, east) && fits(chunk.z, north, south)
}

#[cfg(test)]
mod tests;
