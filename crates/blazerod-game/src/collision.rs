//! Collisions of a box with blocks, with nothing from the surrounding game.
//!
//! What vanilla lets one observe (`world/entity/Entity.move`, `world/level/BlockCollisions`,
//! `world/phys/shapes`), to the bit:
//! - a block obstructs an area if its shape overlaps it, within 1e-7, except for the full block,
//!   compared strictly; blocks that extend past their cell count from the neighboring cell;
//! - the movement is resolved axis by axis: height first, then the larger of the two horizontal
//!   axes (X on a tie), each axis starting from what the previous ones allowed;
//! - on an axis, a shape stops the box at the first plane of its grid, ahead of the box, where it
//!   is full: a box already inside the shape is not pushed out but stops at the next plane;
//! - blocked horizontally and on the ground (before or because of this movement), the move is
//!   retried from each plane height within step reach, lowest to highest, and the first one that
//!   goes further horizontally wins.
//!
//! Not handled: solid entities, the world border, an open shulker box, leather
//! boots on powder snow, spectator noclip, minor collision (`isHorizontalCollisionMinor`), and
//! backing off from a block edge while sneaking (it is built on [`Collider::touches`]).

mod free;
mod lazy;
mod shape;

use lazy::Lazy;
pub use shape::{BlockView, Mover};
pub(crate) use shape::{Parts, offset, outline_offset, parts};
use shape::{Region, Solid, gather};

/// The collision boxes of the blocks around `bounds`, with no body to ask them for.
pub(crate) fn block_boxes(view: &impl BlockView, bounds: Bounds) -> Vec<Bounds> {
    let mut solids = Vec::new();
    gather(view, None, Region::new(bounds), &mut solids);
    solids.iter().flat_map(Solid::world_boxes).collect()
}

/// The threshold below which two coordinates are considered identical.
pub(crate) const EPSILON: f64 = 1.0e-7;
/// Margin of the collision flags and of shrunk boxes, a `float` in vanilla.
const MARGIN: f64 = 1.0e-5_f32 as f64;

/// The longest movement resolved on one axis.
const LONGEST: f64 = 64.0;
/// Up to this many cells, all the obstacles of an area are collected first, which serves the step
/// attempts better; beyond that, only the cells the box can reach are read ([`Lazy`]). The result
/// is the same.
const DIRECT: u64 = 4_096;

/// `movement`, or nothing at all for an infinite, non-numeric or oversized movement.
#[must_use]
pub fn bounded(movement: [f64; 3]) -> [f64; 3] {
    let fits = movement.iter().all(|c| c.abs() <= LONGEST);
    if fits { movement } else { [0.0; 3] }
}

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Bounds {
    /// The box of a player standing at `position`: 0.6 wide, and `height` tall (1.8 standing, 1.5
    /// sneaking, 0.6 swimming).
    #[must_use]
    pub fn player(position: [f64; 3], height: f32) -> Self {
        Self::sized(position, 0.6, height)
    }

    /// The box of an entity `width` wide and `height` high which stands at a position.
    #[must_use]
    pub fn sized([x, y, z]: [f64; 3], width: f32, height: f32) -> Self {
        let half = f64::from(width / 2.0);
        Self {
            min: [x - half, y, z - half],
            max: [x + half, y + f64::from(height), z + half],
        }
    }

    #[must_use]
    pub fn moved(self, by: [f64; 3]) -> Self {
        Self {
            min: [0, 1, 2].map(|a| self.min[a] + by[a]),
            max: [0, 1, 2].map(|a| self.max[a] + by[a]),
        }
    }

    /// Stretched to cover everything it passes through when moving by `by`.
    fn swept(mut self, by: [f64; 3]) -> Self {
        for (axis, &by) in by.iter().enumerate() {
            if by < 0.0 {
                self.min[axis] += by;
            } else if by > 0.0 {
                self.max[axis] += by;
            }
        }
        self
    }

    pub(crate) fn shrunk(self) -> Self {
        Self {
            min: self.min.map(|c| c + MARGIN),
            max: self.max.map(|c| c - MARGIN),
        }
    }
}

/// What the blocks allow of an intended movement.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outcome {
    /// The allowed movement.
    pub movement: [f64; 3],
    /// One of the horizontal axes was shortened by more than 1e-5.
    pub horizontal_collision: bool,
    /// The allowed height differs from the intended one. Vanilla only records this and the next one
    /// if the intended height is not zero.
    pub vertical_collision: bool,
    /// Stopped while going down.
    pub collision_below: bool,
    /// Vanilla moves the entity; false for a tiny remainder of a much larger movement.
    pub applies: bool,
}

/// The buffers of a resolution, to be kept from one call to the next so as to allocate nothing.
#[derive(Debug)]
pub struct Collider {
    solids: Vec<Solid>,
    heights: Vec<f32>,
    /// [`DIRECT`], except in the tests that compare the two paths.
    direct: u64,
}

impl Default for Collider {
    fn default() -> Self {
        Self {
            solids: Vec::new(),
            heights: Vec::new(),
            direct: DIRECT,
        }
    }
}

/// The list of obstacles of an area, collected or not.
trait Obstacles {
    /// The distance they leave to `bounds` on `axis`.
    fn sweep(&self, bounds: Bounds, axis: usize, distance: f64) -> f64;
    /// Calls `visit` on each one, in arbitrary order.
    fn each(&self, visit: impl FnMut(&Solid));
}

impl Obstacles for [Solid] {
    fn sweep(&self, bounds: Bounds, axis: usize, mut distance: f64) -> f64 {
        for solid in self {
            if distance.abs() < EPSILON {
                return 0.0;
            }
            distance = solid.stop(bounds, axis, distance);
        }
        distance
    }

    fn each(&self, visit: impl FnMut(&Solid)) {
        self.iter().for_each(visit);
    }
}

fn length_squared([x, y, z]: [f64; 3]) -> f64 {
    x * x + y * y + z * z
}

fn resolve(obstacles: &(impl Obstacles + ?Sized), bounds: Bounds, wanted: [f64; 3]) -> [f64; 3] {
    let order = if wanted[0].abs() < wanted[2].abs() {
        [1, 2, 0]
    } else {
        [1, 0, 2]
    };
    let mut done = [0.0; 3];
    for axis in order {
        done[axis] = obstacles.sweep(bounds.moved(done), axis, wanted[axis]);
    }
    done
}

impl Collider {
    /// The movement allowed for `bounds`, which would like to go `wanted`. `on_ground`: on the
    /// ground before this movement. `step`: the step height the entity climbs, 0.6 for a player.
    ///
    /// `wanted` goes through [`bounded`]: a caller that forgets its own bound blocks nothing.
    pub fn movement(
        &mut self,
        view: &impl BlockView,
        mover: Mover,
        bounds: Bounds,
        wanted: [f64; 3],
        on_ground: bool,
        step: f32,
    ) -> Outcome {
        let wanted = bounded(wanted);
        let mut movement = wanted;
        if length_squared(wanted) != 0.0 {
            let region = Region::new(bounds.swept(wanted));
            movement = if region.volume() <= self.direct {
                gather(view, Some(mover), region, &mut self.solids);
                resolve(self.solids.as_slice(), bounds, wanted)
            } else {
                resolve(&Lazy::new(view, mover, region), bounds, wanted)
            };
        }
        let blocked = [0, 1, 2].map(|a| wanted[a] != movement[a]);
        let landed = blocked[1] && wanted[1] < 0.0;
        if step > 0.0 && (landed || on_ground) && (blocked[0] || blocked[2]) {
            // One that has just landed steps up from the ground it reached.
            let ground = if landed {
                bounds.moved([0.0, movement[1], 0.0])
            } else {
                bounds
            };
            let mut region = ground.swept([wanted[0], f64::from(step), wanted[2]]);
            if !landed {
                region = region.swept([0.0, -MARGIN, 0.0]);
            }
            let region = Region::new(region);
            let heights = &mut self.heights;
            let climbed = if region.volume() <= self.direct {
                gather(view, Some(mover), region, &mut self.solids);
                climb(
                    self.solids.as_slice(),
                    heights,
                    ground,
                    wanted,
                    movement,
                    step,
                )
            } else {
                let lazy = Lazy::new(view, mover, region);
                climb(&lazy, heights, ground, wanted, movement, step)
            };
            if let Some([x, y, z]) = climbed {
                movement = [x, y - (bounds.min[1] - ground.min[1]), z];
            }
        }
        let close = |a: usize| (movement[a] - wanted[a]).abs() < MARGIN;
        let vertical_collision = wanted[1] != movement[1];
        let length = length_squared(movement);
        Outcome {
            movement,
            horizontal_collision: !close(0) || !close(2),
            vertical_collision,
            collision_below: vertical_collision && wanted[1] < 0.0,
            applies: length > EPSILON || length_squared(wanted) - length < EPSILON,
        }
    }

    /// The cell whose block overlaps `bounds` with the center closest to `from`, the highest in
    /// `y`, `z` then `x` on a tie (`CollisionGetter.findSupportingBlock`).
    pub fn supporting(
        &mut self,
        view: &impl BlockView,
        mover: Mover,
        bounds: Bounds,
        from: [f64; 3],
    ) -> Option<[i32; 3]> {
        gather(view, Some(mover), Region::new(bounds), &mut self.solids);
        let distance = |cell: [i32; 3]| {
            let off = [0, 1, 2].map(|a| f64::from(cell[a]) + 0.5 - from[a]);
            length_squared(off)
        };
        let order = |[x, y, z]: [i32; 3]| (y, z, x);
        self.solids.iter().map(Solid::cell).min_by(|&a, &b| {
            let ties = order(b).cmp(&order(a));
            distance(a).total_cmp(&distance(b)).then(ties)
        })
    }

    /// `bounds` overlaps a block (`noBlockCollision`, inverted).
    pub fn touches(&mut self, view: &impl BlockView, mover: Mover, bounds: Bounds) -> bool {
        gather(view, Some(mover), Region::new(bounds), &mut self.solids);
        !self.solids.is_empty()
    }

    /// Going from `old` to `new` enters a block that `old` did not touch
    /// (`isEntityCollidingWithAnythingNew`).
    pub fn touches_new(&mut self, view: &impl BlockView, old: Bounds, new: Bounds) -> bool {
        gather(view, None, Region::new(new.shrunk()), &mut self.solids);
        let old = old.shrunk();
        self.solids.iter().any(|solid| !solid.overlaps(old))
    }
}

/// From `ground`, the first step attempt that goes further than `flat`: the distinct heights of the
/// planes above the ground and within reach, other than the one `flat` already reaches, lowest to
/// highest.
fn climb(
    obstacles: &(impl Obstacles + ?Sized),
    heights: &mut Vec<f32>,
    ground: Bounds,
    wanted: [f64; 3],
    flat: [f64; 3],
    step: f32,
) -> Option<[f64; 3]> {
    let tried = flat[1] as f32;
    let floor = ground.min[1];
    heights.clear();
    obstacles.each(|solid| {
        for &plane in solid.planes(1) {
            let height = (solid.world(1, plane) - floor) as f32;
            let known = |seen: &f32| seen.to_bits() == height.to_bits();
            if (0.0..=step).contains(&height) && height != tried && !heights.iter().any(known) {
                heights.push(height);
            }
        }
    });
    heights.sort_unstable_by(f32::total_cmp);
    heights.dedup();
    let horizontal = |m: [f64; 3]| m[0] * m[0] + m[2] * m[2];
    heights.iter().find_map(|&height| {
        let lifted = [wanted[0], f64::from(height), wanted[2]];
        let climbed = resolve(obstacles, ground, lifted);
        (horizontal(climbed) > horizontal(flat)).then_some(climbed)
    })
}

#[cfg(test)]
mod tests;
