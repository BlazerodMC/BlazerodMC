//! How running water pushes what is in it (`FlowingFluid.getFlow`, `EntityFluidInteraction`).

use blazerod_data::{Block, Fluid};

use crate::block::Direction;
use crate::body::state_at;
use crate::collision::{BlockView, Bounds};
use crate::mob::tagged;

/// What a current of water adds in a tick.
const SCALE: f64 = 0.014;
/// And a current of lava, slow or, in the Nether, fast.
const LAVA_SCALE: f64 = 0.002_333_333_333_333_333_5;
const FAST_LAVA_SCALE: f64 = 0.007;
/// The least push of what hardly moves sideways.
const LEAST: f64 = 0.004_500_000_000_000_000_5;

/// The height of the fluid of `kind` in the cell `at`, if that is what it holds.
fn height(world: &impl BlockView, at: [i32; 3], kind: Fluid) -> Option<f32> {
    let state = state_at(world, at);
    (state.fluid() == kind).then(|| f32::from(state.fluid_amount()) / 9.0)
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
fn solid(world: &impl BlockView, [x, y, z]: [i32; 3], side: Direction, kind: Fluid) -> bool {
    let state = state_at(world, [x, y, z]);
    if state.fluid() == kind || matches!(state.block(), Block::ICE | Block::FROSTED_ICE) {
        return false;
    }
    world.sturdy_faces([x, y, z], state) & (1 << (side as u32 * 3)) != 0
}

/// The way the water of the cell `at` runs, of length one or nil.
fn flow(world: &impl BlockView, at: [i32; 3], own: f32, kind: Fluid) -> [f64; 3] {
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
        let drop = match height(world, next, kind) {
            Some(height) => own - height,
            // Another fluid, which this one does not run to.
            None if state.fluid() != Fluid::EMPTY => 0.0,
            None if tagged(state.block(), "minecraft:blocks_fluid_flow") => 0.0,
            // Over an edge: towards the water below.
            None => height(world, [next[0], next[1] - 1, next[2]], kind)
                .map_or(0.0, |below| own - (below - 0.888_888_9)),
        };
        flow[0] += f64::from((next[0] - at[0]) as f32 * drop);
        flow[2] += f64::from((next[2] - at[2]) as f32 * drop);
    }
    // Falling water by a wall drags down.
    let walled = |side: Direction| {
        let next = side.from(at);
        solid(world, next, side, kind) || solid(world, above(next), side, kind)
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
                height(world, [x, y, z], Fluid::WATER).is_some_and(|own| {
                    let full = height(world, [x, y + 1, z], Fluid::WATER).is_some();
                    let top = f64::from(y) + f64::from(if full { 1.0 } else { own });
                    top >= of.min[1] + 0.001
                })
            })
        })
    })
}

/// What the water around the box `of` adds to the movement `velocity` of what fills it.
pub(crate) fn current(world: &impl BlockView, of: Bounds) -> [f64; 3] {
    way(world, of, Fluid::WATER).map(|c| c * SCALE)
}

/// What the currents of water and of lava around the box `of` add to the movement `velocity`
/// of a thing in them (`applyCurrentsTo`).
pub(crate) fn push(
    world: &impl BlockView,
    of: Bounds,
    velocity: [f64; 3],
    fast_lava: bool,
) -> [f64; 3] {
    let lava = match fast_lava {
        true => FAST_LAVA_SCALE,
        false => LAVA_SCALE,
    };
    let mut total = current(world, of);
    for (sum, add) in total.iter_mut().zip(way(world, of, Fluid::LAVA)) {
        *sum += add * lava;
    }
    let length = total.iter().map(|c| c * c).sum::<f64>().sqrt();
    let slow = (velocity[0] + total[0]).powi(2) + (velocity[2] + total[2]).powi(2) < 9.0e-6;
    if slow && length > f64::from(1.0e-5_f32) && length < LEAST {
        return total.map(|c| c / length * LEAST);
    }
    total
}

/// The way the fluid of `kind` around the box `of` runs, of length one or nil.
fn way(world: &impl BlockView, of: Bounds, kind: Fluid) -> [f64; 3] {
    let low: [i32; 3] = std::array::from_fn(|a| (of.min[a] + 0.001).floor() as i32);
    let high: [i32; 3] = std::array::from_fn(|a| (of.max[a] - 0.001).ceil() as i32 - 1);
    let (mut total, mut depth) = ([0.0; 3], 0.0_f64);
    for x in low[0]..=high[0] {
        for y in low[1]..=high[1] {
            for z in low[2]..=high[2] {
                let at = [x, y, z];
                let Some(own) = height(world, at, kind) else {
                    continue;
                };
                let full = height(world, above(at), kind).is_some();
                let top = f64::from(y) + f64::from(if full { 1.0 } else { own });
                if top < of.min[1] + 0.001 {
                    continue;
                }
                depth = depth.max(top - of.min[1]);
                let mut way = flow(world, at, own, kind);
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
    normalized(total)
}
