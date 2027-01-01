//! Spawn point of a flat world and position of a new player around it
//! (`MinecraftServer.setInitialSpawn`, `PlayerSpawnFinder`).
//!
//! Blocks are read by a function that gives the chunk of a position. No entities or adjustable
//! border for now: neither boats nor a shrunk border obstruct spawning.

use std::borrow::Borrow;
use std::iter;

use blazerod_data::{Aabb, Fluid};
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::flat::FlatSettings;
use blazerod_world::heightmap::HeightmapType;
use blazerod_world::save::{GameType, Spawn};

/// Half side of the default border (`WorldBorder.absoluteMaxSize`).
const BORDER: i64 = 29_999_984;
/// Box of the standing player (`EntityTypes.PLAYER`), in single precision as in vanilla.
const HALF_WIDTH: f64 = (0.6_f32 / 2.0) as f64;
const HEIGHT: f64 = 1.8_f32 as f64;
/// The square of chunks, 11 by 11, searched for the first spawn of a world.
const SPAWN_CHUNKS: usize = 11 * 11;
/// Tolerance of `Shapes.joinIsNotEmpty`.
const EPSILON: f64 = 1.0e-7;
const FULL: Aabb = [0.0, 0.0, 0.0, 1.0, 1.0, 1.0];

/// The spawn point of a new world (`setInitialSpawn`), from `chunk`, the one at (0, 0).
///
/// Vanilla goes through 11 × 11 chunks; those of a new flat world are all identical, the first is
/// enough.
#[must_use]
pub fn initial_spawn(settings: &FlatSettings, chunk: &Chunk) -> Spawn {
    let height = u16::try_from(chunk.sections().len() * 16).unwrap_or(u16::MAX);
    let columns = (0..16).flat_map(|x| (0..16).map(move |z| (x, z)));
    let pos = columns
        .into_iter()
        .find_map(|(x, z)| respawn_pos(&mut |_| chunk, x, z, None))
        // Without ground: in the middle of the chunk, on top of the layers.
        .unwrap_or_else(|| [8, settings.spawn_height(chunk.min_y(), height), 8]);
    Spawn {
        pos,
        ..Spawn::default()
    }
}

/// The first spawn of a world of noise terrain (`MinecraftServer.setInitialSpawn`):
/// the first ground of the chunks around `origin`, taken on a spiral. Vanilla looks at
/// finished chunks: trees and snow are not there yet for this one.
pub fn noise_spawn<C: Borrow<Chunk>>(
    origin: ChunkPos,
    mut chunk: impl FnMut(ChunkPos) -> C,
) -> Spawn {
    /// `getSpawnHeight`, for a world without ground around.
    const SPAWN_HEIGHT: i32 = 64;
    let found = square_spiral().take(SPAWN_CHUNKS).find_map(|[x, z]| {
        let [first_x, first_z] = [origin.x + x, origin.z + z].map(|c| c * 16);
        let mut columns = (0..16).flat_map(|x| (0..16).map(move |z| (first_x + x, first_z + z)));
        columns.find_map(|(x, z)| respawn_pos(&mut chunk, x, z, None))
    });
    Spawn {
        pos: found.unwrap_or([origin.x * 16 + 8, SPAWN_HEIGHT, origin.z * 16 + 8]),
        ..Spawn::default()
    }
}

/// The offsets of a square spiral from `[0, 0]`: legs of 1, 1, 2, 2, 3, 3... steps, towards +x,
/// +z, -x and -z in turn.
fn square_spiral() -> impl Iterator<Item = [i32; 2]> {
    let directions = [[1, 0], [0, 1], [-1, 0], [0, -1]].into_iter().cycle();
    let legs = directions.zip((2..).map(|leg| leg / 2));
    let steps = legs.flat_map(|(direction, length)| iter::repeat_n(direction, length));
    let offsets = steps.scan([0, 0], |at, [x, z]| {
        *at = [at[0] + x, at[1] + z];
        Some(*at)
    });
    iter::once([0, 0]).chain(offsets)
}

/// The position of a new player around `around` (`PlayerSpawnFinder.findSpawn`).
///
/// `game_type` is the world mode and `radius` the `respawn_radius` rule. `random` returns an
/// integer below the bound it receives: vanilla draws the first attempt there, without a seed.
pub fn find_spawn<C: Borrow<Chunk>>(
    chunk: impl FnMut(ChunkPos) -> C,
    around: [i32; 3],
    game_type: GameType,
    radius: i32,
    random: impl FnOnce(u32) -> u32,
) -> [f64; 3] {
    find_spawn_under(chunk, around, (game_type, radius), None, random)
}

/// [`find_spawn`] in a dimension which may have a ceiling: then the ground is looked for from
/// `ceiling` down (the generator's spawn height) and not from the top of each column.
pub fn find_spawn_under<C: Borrow<Chunk>>(
    mut chunk: impl FnMut(ChunkPos) -> C,
    around: [i32; 3],
    (game_type, radius): (GameType, i32),
    ceiling: Option<i32>,
    random: impl FnOnce(u32) -> u32,
) -> [f64; 3] {
    let [x, y, z] = around;
    match game_type {
        GameType::Spectator => bottom_center(around),
        GameType::Adventure => fix_height(&mut chunk, around),
        GameType::Survival | GameType::Creative => {
            let distance = BORDER - i64::from(x).abs().max(i64::from(z).abs());
            let mut radius = i64::from(radius).max(0).min(distance);
            if distance <= 1 {
                radius = 1;
            }
            let side = radius * 2 + 1;
            // At most 1024.
            let count = side.saturating_mul(side).min(1024) as u32;
            let coprime = if count <= 16 { count - 1 } else { 17 };
            let offset = random(count) % count;
            for index in 0..count {
                let value = i64::from((offset + coprime * index) % count);
                let target = |from: i32, delta: i64| (i64::from(from) + delta - radius) as i32;
                let (tx, tz) = (target(x, value % side), target(z, value / side));
                if let Some(pos) = respawn_pos(&mut chunk, tx, tz, ceiling)
                    && is_free(&mut chunk, pos)
                {
                    return bottom_center(pos);
                }
            }
            fix_height(&mut chunk, [x, y, z])
        }
    }
}

fn bottom_center([x, y, z]: [i32; 3]) -> [f64; 3] {
    [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5]
}

fn chunk_of<C: Borrow<Chunk>>(chunk: &mut impl FnMut(ChunkPos) -> C, x: i32, z: i32) -> C {
    chunk(ChunkPos {
        x: x >> 4,
        z: z >> 4,
    })
}

/// `getLevelRespawnPos`.
fn respawn_pos<C: Borrow<Chunk>>(
    chunk: &mut impl FnMut(ChunkPos) -> C,
    x: i32,
    z: i32,
    ceiling: Option<i32>,
) -> Option<[i32; 3]> {
    let column = chunk_of(chunk, x, z);
    let column: &Chunk = column.borrow();
    let min_y = column.min_y();
    let top = |kind| {
        let first_free = column
            .heightmap(kind)
            .get((x & 15) as usize, (z & 15) as usize);
        min_y + first_free as i32 - 1
    };
    let ground = ceiling.unwrap_or_else(|| top(HeightmapType::MotionBlocking));
    if ground < min_y {
        return None;
    }
    // Vanilla's shortcut for a surface liquid is not carried over: the loop stops at the first
    // liquid anyway.
    for y in (min_y..=ground + 1).rev() {
        let state = column.block(x, y, z);
        if state.fluid() != Fluid::EMPTY {
            break;
        }
        if has_full_top(state.collision_shape()) {
            return Some([x, y + 1, z]);
        }
    }
    None
}

/// `Block.isFaceFull(shape, UP)`: does the cross section of the shape just below the top of the
/// block cover the whole square?
fn has_full_top(shape: &[Aabb]) -> bool {
    let top: Vec<&Aabb> = shape
        .iter()
        .filter(|b| b[1] <= 1.0 - EPSILON && b[4] > 1.0 - EPSILON)
        .collect();
    // The edges cut the square into cells, each covered by a box or empty.
    let edges = |low: usize| {
        let mut edges: Vec<f64> = top.iter().flat_map(|b| [b[low], b[low + 3]]).collect();
        edges.extend([0.0, 1.0]);
        edges.retain(|e| (0.0..=1.0).contains(e));
        edges.sort_by(f64::total_cmp);
        edges.dedup();
        edges
    };
    let (xs, zs) = (edges(0), edges(2));
    xs.windows(2).all(|x| {
        zs.windows(2).all(|z| {
            let (cx, cz) = ((x[0] + x[1]) / 2.0, (z[0] + z[1]) / 2.0);
            top.iter()
                .any(|b| b[0] <= cx && cx <= b[3] && b[2] <= cz && cz <= b[5])
        })
    })
}

/// `noCollisionNoLiquid`: no collision shape and no liquid block in the box of a player standing in
/// the middle of `pos`.
fn is_free<C: Borrow<Chunk>>(chunk: &mut impl FnMut(ChunkPos) -> C, pos: [i32; 3]) -> bool {
    let [x, y, z] = pos;
    let [cx, bottom, cz] = bottom_center(pos);
    let player = [
        cx - HALF_WIDTH,
        bottom,
        cz - HALF_WIDTH,
        cx + HALF_WIDTH,
        bottom + HEIGHT,
        cz + HALF_WIDTH,
    ];
    // A neighboring block counts too: a fence sticks out of its own. Clamped: the spawn point read
    // from `level.dat` can be any `i32`.
    (x.saturating_sub(1)..=x.saturating_add(1)).all(|bx| {
        (z.saturating_sub(1)..=z.saturating_add(1)).all(|bz| {
            let column = chunk_of(chunk, bx, bz);
            (y.saturating_sub(1)..=y.saturating_add(2)).all(|by| {
                let state = column.borrow().block(bx, by, bz);
                // With liquids (`alwaysCollideWithFluid`), only `LiquidBlock` becomes a full cube:
                // a merely waterlogged block keeps its shape.
                let shapes = if state.block().class() == "LiquidBlock" {
                    &[FULL][..]
                } else {
                    state.collision_shape()
                };
                let origin = [bx, by, bz].map(f64::from);
                !shapes.iter().any(|shape| {
                    (0..3).all(|axis| {
                        shape[axis] + origin[axis] < player[axis + 3] - EPSILON
                            && shape[axis + 3] + origin[axis] > player[axis] + EPSILON
                    })
                })
            })
        })
    })
}

/// `fixupSpawnHeight`: goes up to a free spot, then down to the ground.
fn fix_height<C: Borrow<Chunk>>(
    chunk: &mut impl FnMut(ChunkPos) -> C,
    [x, mut y, z]: [i32; 3],
) -> [f64; 3] {
    let (min_y, max_y) = {
        let column = chunk_of(chunk, x, z);
        let column: &Chunk = column.borrow();
        let height = column.sections().len() as i32 * 16;
        (column.min_y(), column.min_y() + height - 1)
    };
    while !is_free(chunk, [x, y, z]) && y < max_y {
        y += 1;
    }
    // As in Java, below the smallest `i32` comes the largest, and the descent restarts from it.
    y = y.wrapping_sub(1).min(max_y + 2);
    while is_free(chunk, [x, y, z]) && y > min_y {
        y -= 1;
    }
    bottom_center([x, y + 1, z])
}

#[cfg(test)]
mod tests;
