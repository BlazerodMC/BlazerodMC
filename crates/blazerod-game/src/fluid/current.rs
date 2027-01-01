//! How running water pushes what is in it (`FlowingFluid.getFlow`, `EntityFluidInteraction`).

use blazerod_data::{Block, Fluid};

use crate::block::Direction;
use crate::body::state_at;
use crate::collision::{BlockView, Bounds};
use crate::mob::tagged;

/// What a current of water adds in a tick.
const SCALE: f64 = 0.014;

fn water(world: &impl BlockView, at: [i32; 3]) -> Option<f32> {
    let state = state_at(world, at);
    (state.fluid() == Fluid::WATER).then(|| f32::from(state.fluid_amount()) / 9.0)
}

fn above([x, y, z]: [i32; 3]) -> [i32; 3] {
    [x, y + 1, z]
}

fn normalized(v: [f64; 3]) -> [f64; 3] {
    let length = v.iter().map(|c| c * c).sum::<f64>().sqrt();
    if length < 1.0e-5 {
        return [0.0; 3];
    }
    v.map(|c| c / length)
}

/// `isSolidFace`: a face towards `side` which holds falling water, ice excepted.
fn solid(world: &impl BlockView, [x, y, z]: [i32; 3], side: Direction) -> bool {
    let state = state_at(world, [x, y, z]);
    if state.fluid() == Fluid::WATER || matches!(state.block(), Block::ICE | Block::FROSTED_ICE) {
        return false;
    }
    world.sturdy_faces([x, y, z], state) & (1 << (side as u32 * 3)) != 0
}

/// The way the water of the cell `at` runs, of length one or nil.
fn flow(world: &impl BlockView, at: [i32; 3], own: f32) -> [f64; 3] {
    let sides = [
        Direction::North,
        Direction::East,
        Direction::South,
        Direction::West,
    ];
    let mut flow = [0.0; 3];
    for side in sides {
        let next = side.from(at);
        let state = state_at(world, next);
        let drop = match water(world, next) {
            Some(height) => own - height,
            // Lava is another fluid, which the water does not run to.
            None if state.fluid() != Fluid::EMPTY => 0.0,
            None if tagged(state.block(), "minecraft:blocks_fluid_flow") => 0.0,
            // Over an edge: towards the water below.
            None => water(world, [next[0], next[1] - 1, next[2]])
                .map_or(0.0, |below| own - (below - 0.888_888_9)),
        };
        flow[0] += f64::from((next[0] - at[0]) as f32 * drop);
        flow[2] += f64::from((next[2] - at[2]) as f32 * drop);
    }
    // Falling water by a wall drags down.
    let walled = |side: Direction| {
        let next = side.from(at);
        solid(world, next, side) || solid(world, above(next), side)
    };
    if state_at(world, at).fluid_falling() && sides.into_iter().any(walled) {
        flow = normalized(flow);
        flow[1] -= 6.0;
    }
    normalized(flow)
}

/// Whether the box `of` is in water (`isInWater`).
pub(crate) fn wets(world: &impl BlockView, of: Bounds) -> bool {
    let low: [i32; 3] = std::array::from_fn(|a| (of.min[a] + 0.001).floor() as i32);
    let high: [i32; 3] = std::array::from_fn(|a| (of.max[a] - 0.001).ceil() as i32 - 1);
    (low[0]..=high[0]).any(|x| {
        (low[1]..=high[1]).any(|y| {
            (low[2]..=high[2]).any(|z| {
                water(world, [x, y, z]).is_some_and(|own| {
                    let full = water(world, [x, y + 1, z]).is_some();
                    let top = f64::from(y) + f64::from(if full { 1.0 } else { own });
                    top >= of.min[1] + 0.001
                })
            })
        })
    })
}

/// What the water around the box `of` adds to the movement `velocity` of what fills it.
pub(crate) fn current(world: &impl BlockView, of: Bounds) -> [f64; 3] {
    let low: [i32; 3] = std::array::from_fn(|a| (of.min[a] + 0.001).floor() as i32);
    let high: [i32; 3] = std::array::from_fn(|a| (of.max[a] - 0.001).ceil() as i32 - 1);
    let (mut total, mut depth) = ([0.0; 3], 0.0_f64);
    for x in low[0]..=high[0] {
        for y in low[1]..=high[1] {
            for z in low[2]..=high[2] {
                let at = [x, y, z];
                let Some(own) = water(world, at) else {
                    continue;
                };
                let full = water(world, above(at)).is_some();
                let top = f64::from(y) + f64::from(if full { 1.0 } else { own });
                if top < of.min[1] + 0.001 {
                    continue;
                }
                depth = depth.max(top - of.min[1]);
                let mut way = flow(world, at, own);
                // Shallow water pushes less.
                if depth < 0.4 {
                    way = way.map(|c| c * depth);
                }
                for (sum, add) in total.iter_mut().zip(way) {
                    *sum += add;
                }
            }
        }
    }
    if total.iter().map(|c| c * c).sum::<f64>() < 1.0e-5 {
        return [0.0; 3];
    }
    normalized(total).map(|c| c * SCALE)
}
