//! The features of the End: its small islands, the platform one arrives on and its chorus
//! plants.

use blazerod_data::{Block, BlockState};

use super::{HORIZONTAL, Level, offset_by, step};
use crate::{random::RandomSource, region::Region};

/// The most one island looks at: eleven layers of fifteen by fifteen at most.
pub(super) const ISLAND_COST: u64 = 11 * 15 * 15;
/// The blocks of the platform.
pub(super) const PLATFORM_COST: u64 = 5 * 5 * 4;

/// `end_island` (`EndIslandFeature`): discs of end stone under one another, from a radius
/// of four to six down to nothing, each narrower by a half or one and a half.
pub(super) fn island(
    region: &mut Region<'_>,
    random: &mut impl RandomSource,
    origin: [i32; 3],
) -> bool {
    let stone = Block::END_STONE.default_state();
    let mut radius = (random.next_int_bounded(3) as f32) + 4.0;
    let mut y = origin[1];
    while radius > 0.5 {
        let (from, to) = ((-radius).floor() as i32, radius.ceil() as i32);
        let reach = (radius + 1.0) * (radius + 1.0);
        for x in from..=to {
            for z in from..=to {
                if (x * x + z * z) as f32 <= reach {
                    let at = [origin[0].wrapping_add(x), y, origin[2].wrapping_add(z)];
                    region.set_block(at, stone, 3);
                }
            }
        }
        radius -= random.next_int_bounded(2) as f32 + 0.5;
        y = y.wrapping_sub(1);
    }
    true
}

/// `end_platform` (`EndPlatformFeature`): five by five of obsidian under `origin`, and
/// three blocks of air over it.
pub(super) fn platform(region: &mut Region<'_>, origin: [i32; 3]) -> bool {
    for z in -2..=2 {
        for x in -2..=2 {
            for y in -1..3 {
                let block = if y == -1 { Block::OBSIDIAN } else { Block::AIR };
                let at = [
                    origin[0].wrapping_add(x),
                    origin[1].wrapping_add(y),
                    origin[2].wrapping_add(z),
                ];
                if region.block(at).block() != block {
                    region.set_block(at, block.default_state(), 3);
                }
            }
        }
    }
    true
}

/// The most one plant looks at: 341 branches at most (one, four of it and so on down four
/// forks), each of five blocks which look at five and write two of seven.
pub(super) const CHORUS_COST: u64 = 341 * 5 * 20;
/// A fork is no further than this from the foot of its plant, in `x` or in `z`, excluded.
const SPREAD: u32 = 8;

/// A block of chorus plant at `pos`, joined to what is around it; `ground` also holds it
/// from below.
fn joined(region: &Region<'_>, pos: [i32; 3], ground: &[u16]) -> BlockState {
    let sides = [
        ("down", [0, -1, 0]),
        ("up", [0, 1, 0]),
        ("north", [0, 0, -1]),
        ("east", [1, 0, 0]),
        ("south", [0, 0, 1]),
        ("west", [-1, 0, 0]),
    ];
    let mut state = Block::CHORUS_PLANT.default_state();
    for (side, offset) in sides {
        let there = region.block(offset_by(pos, offset)).block();
        let joins = there == Block::CHORUS_PLANT
            || there == Block::CHORUS_FLOWER
            || side == "down" && ground.contains(&there.id());
        let value = if joins { "true" } else { "false" };
        state = state.with_property(side, value).unwrap_or(state);
    }
    state
}

/// Whether the four blocks beside `pos` are air, the one towards `but` aside.
fn alone(region: &Region<'_>, pos: [i32; 3], but: Option<usize>) -> bool {
    (0..4).all(|side| Some(side) == but || region.block(step(pos, HORIZONTAL[side])).air())
}

/// `chorus_plant` (`ChorusPlantFeature`, `ChorusFlowerBlock.generatePlant`): on a block of
/// `ground`, a stem which forks four times at most, each end bearing a dead flower.
pub(super) fn chorus(
    region: &mut Region<'_>,
    random: &mut impl RandomSource,
    origin: [i32; 3],
    ground: &[u16],
) -> bool {
    let below = offset_by(origin, [0, -1, 0]);
    if !region.block(origin).air() || !ground.contains(&region.block(below).block().id()) {
        return false;
    }
    let foot = joined(region, origin, ground);
    region.set_block(origin, foot, 2);
    branch(region, random, (origin, origin), 0, ground);
    true
}

/// One stem from `from`, of the plant whose foot is `foot`, `depth` forks from it.
fn branch(
    region: &mut Region<'_>,
    random: &mut impl RandomSource,
    (from, foot): ([i32; 3], [i32; 3]),
    depth: u32,
    ground: &[u16],
) {
    let height = random.next_int_bounded(4) + 1 + i32::from(depth == 0);
    let above = |up: i32| offset_by(from, [0, up, 0]);
    let place = |region: &mut Region<'_>, pos| {
        let state = joined(region, pos, ground);
        region.set_block(pos, state, 2);
    };
    for up in 1..=height {
        if !alone(region, above(up), None) {
            return;
        }
        place(region, above(up));
        place(region, above(up - 1));
    }
    let mut forked = false;
    if depth < 4 {
        let forks = random.next_int_bounded(4) + i32::from(depth == 0);
        for _ in 0..forks {
            let side = random.next_int_bounded(4) as usize;
            let next = step(above(height), HORIZONTAL[side]);
            let near = |axis: usize| next[axis].abs_diff(foot[axis]) < SPREAD;
            if near(0)
                && near(2)
                && region.block(next).air()
                && region.block(offset_by(next, [0, -1, 0])).air()
                && alone(region, next, Some((side + 2) % 4))
            {
                forked = true;
                place(region, next);
                place(region, above(height));
                branch(region, random, (next, foot), depth + 1, ground);
            }
        }
    }
    if !forked {
        let flower = Block::CHORUS_FLOWER.default_state();
        let flower = flower.with_property("age", "5").unwrap_or(flower);
        region.set_block(above(height), flower, 2);
    }
}
