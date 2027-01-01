//! Rolling along a rail (`moveAlongTrack`): the cart is held to the line between the two
//! ends of the rail, gathers speed down a slope, and is pushed or stopped by a powered rail.

use blazerod_data::{Block, BlockState, properties};

use super::Minecart;
use crate::block::rail::{Shape, is_rail};
use crate::body::{Body, state_at};
use crate::collision::{BlockView, Collider};

/// The rail a cart is on: its block, what it is and the way it runs.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rail {
    cell: [i32; 3],
    state: BlockState,
    shape: Shape,
}

/// `getCurrentBlockPosOrRailBelow`: the rail under the feet counts first.
pub(super) fn under(world: &impl BlockView, at: [f64; 3]) -> Option<Rail> {
    let mut cell = at.map(|c| c.floor() as i32);
    let below = [cell[0], cell[1] - 1, cell[2]];
    if is_rail(state_at(world, below)) {
        cell = below;
    }
    let state = state_at(world, cell);
    let shape = is_rail(state).then(|| Shape::of(state)).flatten()?;
    Some(Rail { cell, state, shape })
}

/// `getMaxSpeed`.
pub(super) fn most_speed(wet: bool) -> f64 {
    if wet { 0.2 } else { 0.4 }
}

/// Where the two ends of a rail are, from the middle of its block (`exits`).
fn ends(shape: Shape) -> [[i32; 3]; 2] {
    const NORTH: [i32; 3] = [0, 0, -1];
    const SOUTH: [i32; 3] = [0, 0, 1];
    const WEST: [i32; 3] = [-1, 0, 0];
    const EAST: [i32; 3] = [1, 0, 0];
    let low = |[x, _, z]: [i32; 3]| [x, -1, z];
    match shape {
        Shape::NorthSouth => [NORTH, SOUTH],
        Shape::EastWest => [WEST, EAST],
        Shape::AscendingEast => [low(WEST), EAST],
        Shape::AscendingWest => [WEST, low(EAST)],
        Shape::AscendingNorth => [NORTH, low(SOUTH)],
        Shape::AscendingSouth => [low(NORTH), SOUTH],
        Shape::SouthEast => [SOUTH, EAST],
        Shape::SouthWest => [SOUTH, WEST],
        Shape::NorthWest => [NORTH, WEST],
        Shape::NorthEast => [NORTH, EAST],
    }
}

/// The two ends of the rail in the world, `level` being the height of its floor.
fn line(rail: Rail, level: f64) -> [[f64; 3]; 2] {
    let [x, _, z] = rail.cell.map(f64::from);
    ends(rail.shape).map(|[dx, dy, dz]| {
        [
            x + 0.5 + f64::from(dx) * 0.5,
            level + f64::from(dy) * 0.5,
            z + 0.5 + f64::from(dz) * 0.5,
        ]
    })
}

/// How far along the line from its first end to its second the point `[x, z]` is.
fn along(rail: Rail, [first, second]: [[f64; 3]; 2], [x, z]: [f64; 2]) -> f64 {
    let [run_x, run_z] = [second[0] - first[0], second[2] - first[2]];
    if run_x == 0.0 {
        z - f64::from(rail.cell[2])
    } else if run_z == 0.0 {
        x - f64::from(rail.cell[0])
    } else {
        ((x - first[0]) * run_x + (z - first[2]) * run_z) * 2.0
    }
}

/// `getPos`: the point of the rail which the cart at `at` is held to.
fn on_rail(world: &impl BlockView, at: [f64; 3]) -> Option<[f64; 3]> {
    let rail = under(world, at)?;
    let ends = line(rail, f64::from(rail.cell[1]) + 0.0625);
    let [first, second] = ends;
    let mut run = [0, 1, 2].map(|a| second[a] - first[a]);
    run[1] *= 2.0;
    let progress = along(rail, ends, [at[0], at[2]]);
    let mut point = [0, 1, 2].map(|a| first[a] + run[a] * progress);
    if run[1] < 0.0 {
        point[1] += 1.0;
    } else if run[1] > 0.0 {
        point[1] += 0.5;
    }
    Some(point)
}

fn speed(velocity: [f64; 3]) -> f64 {
    velocity[0].hypot(velocity[2])
}

/// What a cart on a rail collides with (`MinecartCollisionContext`): all but the block under
/// the rail and the one its slope climbs into.
struct Through<'a, V> {
    world: &'a V,
    open: [Option<[i32; 3]>; 2],
}

impl<V: BlockView> BlockView for Through<'_, V> {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        if self.open.contains(&Some([x, y, z])) {
            return Some(Block::AIR.default_state());
        }
        self.world.block_state(x, y, z)
    }

    fn border(&self) -> Option<[f64; 4]> {
        self.world.border()
    }
}

fn through<V: BlockView>(world: &V, rail: Rail) -> Through<'_, V> {
    let [x, y, z] = rail.cell;
    let ahead = match rail.shape {
        Shape::AscendingEast => Some([x + 1, y, z]),
        Shape::AscendingWest => Some([x - 1, y, z]),
        Shape::AscendingNorth => Some([x, y, z - 1]),
        Shape::AscendingSouth => Some([x, y, z + 1]),
        _ => None,
    };
    Through {
        world,
        open: [Some([x, y - 1, z]), ahead],
    }
}

/// `Entity.move` by `step`: what runs into something loses that part of its velocity.
fn move_by(body: &mut Body, world: &impl BlockView, collider: &mut Collider, step: [f64; 3]) {
    let kept = std::mem::replace(&mut body.velocity, step);
    body.travel(world, collider, false, super::GRAVITY[0]);
    let after = body.velocity;
    body.velocity = std::array::from_fn(|a| {
        let stopped = step[a] != 0.0 && after[a] == 0.0;
        if stopped { 0.0 } else { kept[a] }
    });
}

pub(super) fn roll(
    cart: &mut Minecart,
    world: &impl BlockView,
    collider: &mut Collider,
    rail: Rail,
    wet: bool,
) {
    let was = on_rail(world, cart.body.position);
    let [cx, cy, cz] = rail.cell;
    let powered = rail.state.block() == Block::POWERED_RAIL;
    let boost = powered && rail.state.get(properties::POWERED) == Some(true);
    let slide = if wet { 0.007_812_5 * 0.2 } else { 0.007_812_5 };
    let mut level = f64::from(cy);
    let velocity = &mut cart.body.velocity;
    let climbed = match rail.shape {
        Shape::AscendingEast => Some((0, -slide)),
        Shape::AscendingWest => Some((0, slide)),
        Shape::AscendingNorth => Some((2, slide)),
        Shape::AscendingSouth => Some((2, -slide)),
        _ => None,
    };
    if let Some((axis, pull)) = climbed {
        velocity[axis] += pull;
        level += 1.0;
    }
    // Along the rail, whichever way it was already going.
    let [first, second] = ends(rail.shape);
    let [mut run_x, mut run_z] = [
        f64::from(second[0] - first[0]),
        f64::from(second[2] - first[2]),
    ];
    let length = run_x.hypot(run_z);
    if velocity[0] * run_x + velocity[2] * run_z < 0.0 {
        (run_x, run_z) = (-run_x, -run_z);
    }
    let pace = speed(*velocity).min(2.0);
    *velocity = [pace * run_x / length, velocity[1], pace * run_z / length];
    // A rider who holds a key starts a cart which all but stands, and takes the brake off.
    let mut brake = powered && !boost;
    let [to_x, to_z] = cart.intent;
    if !cart.riders.is_empty() && to_x * to_x + to_z * to_z > 0.0 && speed(*velocity).powi(2) < 0.01
    {
        velocity[0] += to_x * 0.001;
        velocity[2] += to_z * 0.001;
        brake = false;
    }
    // An unpowered powered rail brakes.
    if brake {
        *velocity = if speed(*velocity) < 0.03 {
            [0.0; 3]
        } else {
            [velocity[0] * 0.5, 0.0, velocity[2] * 0.5]
        };
    }
    let ends_here = line(rail, level);
    let progress = along(
        rail,
        ends_here,
        [cart.body.position[0], cart.body.position[2]],
    );
    let [from, to] = ends_here;
    cart.body.position = [
        from[0] + (to[0] - from[0]) * progress,
        level,
        from[2] + (to[2] - from[2]) * progress,
    ];
    let most = most_speed(wet);
    let ridden = !cart.riders.is_empty();
    let share = if ridden { 0.75 } else { 1.0 };
    let step = [
        (cart.body.velocity[0] * share).clamp(-most, most),
        0.0,
        (cart.body.velocity[2] * share).clamp(-most, most),
    ];
    move_by(&mut cart.body, &through(world, rail), collider, step);
    // Off the low end of a slope, it is a block lower.
    let [x, _, z] = cart.body.position.map(|c| c.floor() as i32);
    let low = [first, second]
        .into_iter()
        .find(|end| end[1] != 0 && x - cx == end[0] && z - cz == end[2]);
    if let Some(end) = low {
        cart.body.position[1] += f64::from(end[1]);
    }
    // `applyNaturalSlowdown`.
    let [vx, _, vz] = cart.body.velocity;
    let slow = if ridden { 0.997 } else { 0.96 };
    let water = if wet { f64::from(0.95_f32) } else { 1.0 };
    cart.body.velocity = [vx * slow * water, 0.0, vz * slow * water];
    if let (Some(was), Some(now)) = (was, on_rail(world, cart.body.position)) {
        let fall = (was[1] - now[1]) * 0.05;
        let pace = speed(cart.body.velocity);
        if pace > 0.0 {
            cart.body.velocity[0] *= (pace + fall) / pace;
            cart.body.velocity[2] *= (pace + fall) / pace;
        }
        cart.body.position[1] = now[1];
    }
    // Into the next block, it heads out of the side it crossed.
    let [x, _, z] = cart.body.position.map(|c| c.floor() as i32);
    if x != cx || z != cz {
        let pace = speed(cart.body.velocity);
        cart.body.velocity[0] = pace * f64::from(x - cx);
        cart.body.velocity[2] = pace * f64::from(z - cz);
    }
    if boost {
        push(cart, world, rail);
    }
}

/// A powered rail drives a cart on, and starts one which stands against a solid block.
fn push(cart: &mut Minecart, world: &impl BlockView, rail: Rail) {
    let velocity = &mut cart.body.velocity;
    let pace = speed(*velocity);
    if pace > 0.01 {
        velocity[0] += velocity[0] / pace * 0.06;
        velocity[2] += velocity[2] / pace * 0.06;
        return;
    }
    let (axis, [low, high]) = match rail.shape {
        Shape::EastWest => (0, [[-1, 0, 0], [1, 0, 0]]),
        Shape::NorthSouth => (2, [[0, 0, -1], [0, 0, 1]]),
        _ => return,
    };
    let solid = |step: [i32; 3]| {
        let at = [0, 1, 2].map(|a| rail.cell[a] + step[a]);
        state_at(world, at).redstone_conductor()
    };
    if solid(low) {
        velocity[axis] = 0.02;
    } else if solid(high) {
        velocity[axis] = -0.02;
    }
}
