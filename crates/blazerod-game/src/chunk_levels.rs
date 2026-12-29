//! Chunk levels: what a level allows and how it propagates.
//!
//! The level of a chunk is the smallest, over all sources, of the source level plus the Chebyshev
//! distance between them. The lower it is, the more active the chunk. Vanilla
//! (`server/level/ChunkLevel`, `ChunkTracker`) gives this result; the tile-based recomputation here
//! is ours.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use blazerod_data::ChunkStatus;
use blazerod_world::ChunkPos;

/// `ChunkLevel.byStatus(FullChunkStatus)`.
pub const ENTITY_TICKING_LEVEL: u8 = 31;
pub const BLOCK_TICKING_LEVEL: u8 = 32;
pub const FULL_LEVEL: u8 = 33;
/// `ChunkLevel.MAX_LEVEL`: the last level at which a chunk is loaded.
pub const MAX_LEVEL: u8 = FULL_LEVEL + AROUND_FULL.len() as u8 - 1;
/// Loading level of a chunk that is not requested.
pub const UNLOADED: u8 = MAX_LEVEL + 1;
/// Simulation level of a chunk that is not simulated (`SimulationChunkTracker.MAX_LEVEL`).
pub const NOT_SIMULATED: u8 = 33;

/// Status required at each distance from a full chunk: the cumulative dependencies of the `full`
/// step of `ChunkPyramid.GENERATION_PYRAMID`.
const AROUND_FULL: [ChunkStatus; 12] = {
    use ChunkStatus as S;
    let mut around = [S::STRUCTURE_STARTS; 12];
    around[0] = S::FULL;
    around[1] = S::INITIALIZE_LIGHT;
    around[2] = S::TERRAIN;
    around[3] = S::NOISE_BIOMES;
    around
};

/// `FullChunkStatus`, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FullStatus {
    Inaccessible,
    Full,
    BlockTicking,
    EntityTicking,
}

/// `ChunkLevel.fullStatus`.
#[must_use]
pub fn full_status(level: u8) -> FullStatus {
    match level {
        ..=ENTITY_TICKING_LEVEL => FullStatus::EntityTicking,
        BLOCK_TICKING_LEVEL => FullStatus::BlockTicking,
        FULL_LEVEL => FullStatus::Full,
        _ => FullStatus::Inaccessible,
    }
}

/// `ChunkLevel.generationStatus`: how far to generate a chunk of this level.
#[must_use]
pub fn generation_status(level: u8) -> Option<ChunkStatus> {
    AROUND_FULL
        .get(usize::from(level.saturating_sub(FULL_LEVEL)))
        .copied()
}

/// Hashing of a position: the keys come from the server, so a fast mix is enough.
#[derive(Debug, Default)]
pub(crate) struct PosHasher(u64);

impl Hasher for PosHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u32(u32::from(byte));
        }
    }

    fn write_u32(&mut self, value: u32) {
        let mixed = (self.0.rotate_left(32) ^ u64::from(value)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = mixed ^ (mixed >> 32);
    }

    fn write_i32(&mut self, value: i32) {
        self.write_u32(value.cast_unsigned());
    }
}

pub(crate) type PosMap<V> = HashMap<ChunkPos, V, BuildHasherDefault<PosHasher>>;

/// Side, in chunks, of the tiles that store the levels.
const SIDE: i32 = 32;
const CELLS: usize = (SIDE * SIDE) as usize;
/// The cells recomputed per spread update, beyond the tiles of the centers: a teleport of 100
/// scattered players requires twice that.
const BUDGET: usize = 3 << 16;
/// The tiles within this number of chunks of a center never wait: a player's chunk and the radius-3
/// square of an entry being prepared are correct from the first update.
const NEAR: u32 = 3;
/// The levels of a tile, in columns: the index is `x * SIDE + z`.
type Tile = [u8; CELLS];
type TileMap<V> = HashMap<(i32, i32), V, BuildHasherDefault<PosHasher>>;

fn tile_of(pos: ChunkPos) -> (i32, i32) {
    (pos.x.div_euclid(SIDE), pos.z.div_euclid(SIDE))
}

fn cell_of(pos: ChunkPos) -> usize {
    (pos.x.rem_euclid(SIDE) * SIDE + pos.z.rem_euclid(SIDE)) as usize
}

/// A level source: `level` at up to `flat` chunks from `pos`, then one more per chunk of distance.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Source {
    pub(crate) pos: ChunkPos,
    pub(crate) level: u8,
    pub(crate) flat: u8,
}

/// Cells of a tile, bounds included.
#[derive(Debug, Clone, Copy)]
struct Rect {
    x: (i32, i32),
    z: (i32, i32),
}

impl Rect {
    const EMPTY: Self = Self {
        x: (i32::MAX, i32::MIN),
        z: (i32::MAX, i32::MIN),
    };

    fn area(self) -> usize {
        ((self.x.1 - self.x.0 + 1) * (self.z.1 - self.z.0 + 1)) as usize
    }

    fn cover(&mut self, x: (i32, i32), z: (i32, i32)) {
        self.x = (self.x.0.min(x.0), self.x.1.max(x.1));
        self.z = (self.z.0.min(z.0), self.z.1.max(z.1));
    }
}

/// Calls `tile` for each tile that touches the rectangle from `from` to `to`, in chunks counted
/// from `origin`, with the part of the rectangle that falls in it. Coordinates overflow like
/// vanilla's `int`.
fn tiles_over(
    origin: ChunkPos,
    from: (i32, i32),
    to: (i32, i32),
    mut tile: impl FnMut((i32, i32), (i32, i32), (i32, i32)),
) {
    let split = |origin: i32, from: i32, to: i32| {
        let start = origin.rem_euclid(SIDE);
        let (from, to) = (start + from, start + to);
        (from.div_euclid(SIDE)..=to.div_euclid(SIDE)).map(move |k| {
            let first = origin.wrapping_sub(start).wrapping_add(k * SIDE);
            let part = ((from - k * SIDE).max(0), (to - k * SIDE).min(SIDE - 1));
            (first.div_euclid(SIDE), part)
        })
    };
    for (x, part_x) in split(origin.x, from.0, to.0) {
        for (z, part_z) in split(origin.z, from.1, to.1) {
            tile((x, z), part_x, part_z);
        }
    }
}

/// The Chebyshev distance from `pos` to the closest chunk of the tile.
fn distance_to((tx, tz): (i32, i32), pos: ChunkPos) -> u32 {
    let along = |tile: i32, at: i32| {
        let off = at.wrapping_sub(tile.wrapping_mul(SIDE));
        if off < 0 {
            off.unsigned_abs()
        } else {
            (off - (SIDE - 1)).max(0).unsigned_abs()
        }
    };
    along(tx, pos.x).max(along(tz, pos.z))
}

/// A tile being recomputed.
struct Work {
    /// What may have changed.
    rect: Rect,
    new: Tile,
}

impl Work {
    fn apply(&mut self, (tx, tz): (i32, i32), source: Source) {
        let distance = |first: i32, i: i32, at: i32| {
            let d = first.wrapping_add(i).wrapping_sub(at).unsigned_abs();
            d.min(u32::from(u8::MAX)) as u8
        };
        let (x, z) = (tx.wrapping_mul(SIDE), tz.wrapping_mul(SIDE));
        let dz: [u8; SIDE as usize] = std::array::from_fn(|i| distance(z, i as i32, source.pos.z));
        for lx in self.rect.x.0..=self.rect.x.1 {
            let dx = distance(x, lx, source.pos.x);
            let column = &mut self.new[(lx * SIDE) as usize..][..SIDE as usize];
            for (level, &dz) in column.iter_mut().zip(&dz) {
                let d = dx.max(dz).saturating_sub(source.flat);
                *level = (*level).min(source.level.saturating_add(d));
            }
        }
    }
}

/// A level field maintained incrementally: only the surroundings of the changed sources are
/// recomputed, from all the sources.
#[derive(Debug)]
pub(crate) struct Levels {
    /// The value of chunks without a level.
    none: u8,
    /// The tiles that have at least one level.
    tiles: TileMap<Box<Tile>>,
    /// The sources that may have changed since the last update: their position and the distance
    /// they reach.
    dirty: Vec<(ChunkPos, u8)>,
    /// What remains to be recomputed, per tile.
    pending: TileMap<Rect>,
}

impl Levels {
    pub(crate) fn new(none: u8) -> Self {
        Self {
            none,
            tiles: TileMap::default(),
            dirty: Vec::new(),
            pending: TileMap::default(),
        }
    }

    pub(crate) fn get(&self, pos: ChunkPos) -> u8 {
        let tile = self.tiles.get(&tile_of(pos));
        tile.map_or(self.none, |tile| tile[cell_of(pos)])
    }

    /// [`Self::get`] for consecutive positions: the last tile is remembered.
    pub(crate) fn reader(&self) -> impl FnMut(ChunkPos) -> u8 {
        let mut last = None;
        move |pos| {
            let at = tile_of(pos);
            let (_, tile) = match last {
                Some(found @ (of, _)) if of == at => found,
                _ => *last.insert((at, self.tiles.get(&at))),
            };
            tile.map_or(self.none, |tile| tile[cell_of(pos)])
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (ChunkPos, u8)> {
        self.tiles.iter().flat_map(move |(&(tx, tz), tile)| {
            let cells = tile.iter().enumerate();
            let cells = cells.filter(move |&(_, &level)| level < self.none);
            cells.map(move |(i, &level)| {
                let i = i as i32;
                let x = tx.wrapping_mul(SIDE).wrapping_add(i / SIDE);
                let z = tz.wrapping_mul(SIDE).wrapping_add(i % SIDE);
                (ChunkPos { x, z }, level)
            })
        })
    }

    /// The source of level `level` at `pos` may have changed. A source with `flat` is signaled by
    /// each of the chunks of its square that change.
    pub(crate) fn touch(&mut self, pos: ChunkPos, level: u8) {
        if level < self.none {
            self.dirty.push((pos, self.none - 1 - level));
        }
    }

    /// Nothing is waiting to be recomputed.
    pub(crate) fn is_settled(&self) -> bool {
        self.dirty.is_empty() && self.pending.is_empty()
    }

    /// Transfers the signaled changes onto the tiles to recompute.
    fn expand(&mut self) {
        // The positions of one tile with the same reach are expanded together.
        let mut touched: HashMap<((i32, i32), u8), Rect> = HashMap::new();
        for (pos, reach) in self.dirty.drain(..) {
            let (x, z) = (pos.x.rem_euclid(SIDE), pos.z.rem_euclid(SIDE));
            let rect = touched.entry((tile_of(pos), reach)).or_insert(Rect::EMPTY);
            rect.cover((x, x), (z, z));
        }
        for (((tx, tz), reach), rect) in touched {
            let origin = ChunkPos {
                x: tx.wrapping_mul(SIDE),
                z: tz.wrapping_mul(SIDE),
            };
            let reach = i32::from(reach);
            let from = (rect.x.0 - reach, rect.z.0 - reach);
            let to = (rect.x.1 + reach, rect.z.1 + reach);
            tiles_over(origin, from, to, |tile, x, z| {
                self.pending.entry(tile).or_insert(Rect::EMPTY).cover(x, z);
            });
        }
    }

    /// Takes the tiles to recompute now: all of them, or, with `centers`, those within [`NEAR`]
    /// chunks of a center, then the closest ones up to [`BUDGET`].
    fn take_areas(&mut self, centers: Option<&[ChunkPos]>) -> TileMap<Work> {
        let none = self.none;
        let work = |(at, rect)| {
            let new = [none; CELLS];
            (at, Work { rect, new })
        };
        let total: usize = self.pending.values().map(|rect| rect.area()).sum();
        let Some(centers) = centers.filter(|_| total > BUDGET) else {
            return self.pending.drain().map(work).collect();
        };
        let mut nearest: Vec<_> = self
            .pending
            .keys()
            .map(|&at| {
                let distances = centers.iter().map(|&center| distance_to(at, center));
                (distances.min().unwrap_or(u32::MAX), at)
            })
            .collect();
        nearest.sort_unstable();
        let mut used = 0;
        let taken = nearest.into_iter().map_while(|(distance, at)| {
            if distance > NEAR && used >= BUDGET {
                return None;
            }
            let rect = self.pending.remove(&at)?;
            used += rect.area();
            Some(work((at, rect)))
        });
        taken.collect()
    }

    /// Recomputes the levels after source changes, `sources` providing all of them. Returns, by `x`
    /// then `z`, the chunks whose level changed, with their previous level. With `centers`, a large
    /// amount of work is spread out: see [`Self::take_areas`]. A tile left for later keeps its old
    /// levels.
    pub(crate) fn update(
        &mut self,
        sources: impl Iterator<Item = Source>,
        centers: Option<&[ChunkPos]>,
    ) -> Vec<(ChunkPos, u8)> {
        let mut changed = Vec::new();
        if self.is_settled() {
            return changed;
        }
        self.expand();
        let mut areas = self.take_areas(centers);
        for source in sources.filter(|source| source.level < self.none) {
            let reach = i32::from(source.flat) + i32::from(self.none - 1 - source.level);
            tiles_over(
                source.pos,
                (-reach, -reach),
                (reach, reach),
                |tile, _, _| {
                    if let Some(work) = areas.get_mut(&tile) {
                        work.apply(tile, source);
                    }
                },
            );
        }
        let mut areas: Vec<_> = areas
            .into_iter()
            .map(|(at, work)| (at, work, self.tiles.remove(&at)))
            .collect();
        areas.sort_unstable_by_key(|&(at, ..)| at);
        for row in areas.chunk_by_mut(|a, b| a.0.0 == b.0.0) {
            for lx in 0..SIDE {
                for ((tx, tz), work, old) in row.iter_mut() {
                    if lx < work.rect.x.0 || lx > work.rect.x.1 {
                        continue;
                    }
                    for lz in work.rect.z.0..=work.rect.z.1 {
                        let i = (lx * SIDE + lz) as usize;
                        let before = old.as_ref().map_or(self.none, |old| old[i]);
                        if before != work.new[i] {
                            let x = tx.wrapping_mul(SIDE).wrapping_add(lx);
                            let z = tz.wrapping_mul(SIDE).wrapping_add(lz);
                            changed.push((ChunkPos { x, z }, before));
                        }
                    }
                }
            }
        }
        for (at, work, old) in areas {
            let mut tile = old.unwrap_or_else(|| Box::new([self.none; CELLS]));
            for lx in work.rect.x.0..=work.rect.x.1 {
                let column =
                    (lx * SIDE + work.rect.z.0) as usize..=(lx * SIDE + work.rect.z.1) as usize;
                tile[column.clone()].copy_from_slice(&work.new[column]);
            }
            if tile.iter().any(|&level| level < self.none) {
                self.tiles.insert(at, tile);
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_is_as_far_as_its_nearest_chunk() {
        let along_x = |x| distance_to((-1, 0), ChunkPos { x, z: 0 });
        // Tile -1 goes from x = -32 to -1.
        assert_eq!([-34, -32, -1, 0, 2].map(along_x), [2, 0, 0, 1, 3]);
    }
}
