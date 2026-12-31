//! What a boat does when no client moves it (`AbstractBoat.getStatus`, `floatBoat`): it floats,
//! sinks under falling water, slides on the ground and falls.

use blazerod_data::Fluid;

use super::Boat;
use crate::body::state_at;
use crate::collision::{BlockView, Bounds, Collider, Mover};
use crate::fluid::current;
use crate::mob::surface;

/// `getDefaultGravity`.
const GRAVITY: f64 = 0.04;
/// `TIME_TO_EJECT`.
const EJECT_AFTER: u32 = 60;

/// `AbstractBoat.Status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    InWater,
    UnderWater,
    UnderFlowingWater,
    OnLand,
    InAir,
}

/// The first cell a coordinate is in, and the one past the last.
fn span(min: f64, max: f64) -> std::ops::Range<i32> {
    min.floor() as i32..max.ceil() as i32
}

/// How high the water of the cell `at` reaches, and whether it is a source.
fn water(world: &impl BlockView, at: [i32; 3]) -> Option<(f64, bool)> {
    let state = state_at(world, at);
    (state.fluid() == Fluid::WATER).then(|| {
        let source = state.fluid_amount() == 8 && !state.fluid_falling();
        (surface(world, at, state), source)
    })
}

/// The cells of a layer range over the floor of `bounds`.
fn cells(bounds: Bounds, y: std::ops::Range<i32>) -> impl Iterator<Item = [i32; 3]> {
    let [x, z] = [0, 2].map(|a| span(bounds.min[a], bounds.max[a]));
    y.flat_map(move |y| {
        let z = z.clone();
        x.clone()
            .flat_map(move |x| z.clone().map(move |z| [x, y, z]))
    })
}

impl Boat {
    /// Whether it has been under water for so long that nobody stays in it.
    pub(crate) fn swamped(&self) -> bool {
        self.under >= EJECT_AFTER
    }

    /// One tick of the boat's own movement; one with a rider is moved by their client.
    pub(crate) fn float(&mut self, world: &impl BlockView, collider: &mut Collider, min_y: i32) {
        let before = self.status;
        let status = self.find_status(world);
        self.status = Some(status);
        self.under = match status {
            Status::UnderWater | Status::UnderFlowingWater => self.under.saturating_add(1),
            _ => 0,
        };
        if !self.riders.is_empty() {
            self.body.velocity = [0.0; 3];
            return;
        }
        let push = current(world, self.body.bounds());
        for (speed, push) in self.body.velocity.iter_mut().zip(push) {
            *speed += push;
        }
        self.buoy(world, collider, before, status);
        self.last_fall = self.body.velocity[1];
        self.body.travel(world, collider, false, GRAVITY);
        if self.body.position[1] < f64::from(min_y - 64) {
            self.removed = true;
        }
    }

    fn find_status(&mut self, world: &impl BlockView) -> Status {
        let bounds = self.body.bounds();
        if let Some(under) = submerged(world, bounds) {
            self.water_level = bounds.max[1];
            return under;
        }
        if self.wades(world, bounds) {
            return Status::InWater;
        }
        match ground_friction(world, bounds) {
            Some(friction) => {
                self.land_friction = friction;
                Status::OnLand
            }
            None => Status::InAir,
        }
    }

    /// `checkInWater`: water over the bottom of the box. Keeps how high it stands.
    fn wades(&mut self, world: &impl BlockView, bounds: Bounds) -> bool {
        let low = bounds.min[1];
        self.water_level = f64::MIN;
        let mut wet = false;
        for at in cells(bounds, span(low, low + 0.001)) {
            if let Some((top, _)) = water(world, at) {
                self.water_level = self.water_level.max(top);
                wet |= low < top;
            }
        }
        wet
    }

    /// `floatBoat`: drag, gravity and the push of the water.
    fn buoy(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        before: Option<Status>,
        status: Status,
    ) {
        let height = self.body.height();
        let landed = !matches!(status, Status::InAir | Status::OnLand);
        // It came down into water from the air: it is set onto the surface at once.
        if before == Some(Status::InAir) && landed {
            self.water_level = self.body.position[1] + height;
            let target = self.water_level_above(world) - height + 0.101;
            let mut there = self.body.bounds();
            let up = target - self.body.position[1];
            (there.min[1], there.max[1]) = (there.min[1] + up, there.max[1] + up);
            if !collider.touches(world, Mover::default(), there) {
                self.body.position[1] = target;
                self.body.velocity[1] = 0.0;
                self.last_fall = 0.0;
            }
            self.status = Some(Status::InWater);
            return;
        }
        let (mut fall, mut buoyancy) = (-GRAVITY, 0.0);
        let drag = match status {
            Status::InWater => {
                buoyancy = (self.water_level - self.body.position[1]) / height;
                0.9
            }
            Status::UnderFlowingWater => {
                fall = -7.0e-4;
                0.9
            }
            Status::UnderWater => {
                buoyancy = f64::from(0.01_f32);
                0.45
            }
            Status::InAir => 0.9,
            Status::OnLand => self.land_friction,
        };
        let drag = f64::from(drag);
        let [x, y, z] = self.body.velocity;
        let mut y = y + fall;
        if buoyancy > 0.0 {
            y = (y + buoyancy * (GRAVITY / 0.65)) * 0.75;
        }
        self.body.velocity = [x * drag, y, z * drag];
    }

    /// `getWaterLevelAbove`: the surface of the water which covers the top of the box.
    fn water_level_above(&self, world: &impl BlockView) -> f64 {
        let bounds = self.body.bounds();
        let top = bounds.max[1];
        let (from, to) = (top.floor() as i32, (top - self.last_fall).ceil() as i32);
        for y in from..to {
            let mut depth = 0.0_f64;
            for at in cells(bounds, y..y + 1) {
                if let Some((surface, _)) = water(world, at) {
                    depth = depth.max(surface - f64::from(y));
                }
            }
            if depth < 1.0 {
                return f64::from(y) + depth;
            }
        }
        f64::from(to + 1)
    }
}

/// `isUnderwater`: water over the top of the box; flowing water counts first.
fn submerged(world: &impl BlockView, bounds: Bounds) -> Option<Status> {
    let top = bounds.max[1] + 0.001;
    let mut under = None;
    for at in cells(bounds, span(bounds.max[1], top)) {
        if let Some((surface, source)) = water(world, at)
            && top < surface
        {
            if !source {
                return Some(Status::UnderFlowingWater);
            }
            under = Some(Status::UnderWater);
        }
    }
    under
}

/// `getGroundFriction`: the mean friction of the blocks right under the box, lily pads left out,
/// over its columns and those around, without the corners.
fn ground_friction(world: &impl BlockView, bounds: Bounds) -> Option<f32> {
    let mut under = bounds;
    (under.min[1], under.max[1]) = (bounds.min[1] - 0.001, bounds.min[1]);
    let [x, y, z] = [0, 1, 2].map(|a| {
        let span = span(under.min[a], under.max[a]);
        span.start - 1..span.end + 1
    });
    let (mut friction, mut count) = (0.0_f32, 0_u16);
    for cx in x.clone() {
        for cz in z.clone() {
            let edges = u8::from(cx == x.start || cx == x.end - 1)
                + u8::from(cz == z.start || cz == z.end - 1);
            if edges == 2 {
                continue;
            }
            for cy in y.clone() {
                if edges > 0 && (cy == y.start || cy == y.end - 1) {
                    continue;
                }
                let state = state_at(world, [cx, cy, cz]);
                let shapes = state.collision_shape();
                let at = [cx, cy, cz].map(f64::from);
                let meets = shapes.iter().any(|shape| {
                    (0..3).all(|a| {
                        at[a] + shape[a] < under.max[a] && at[a] + shape[a + 3] > under.min[a]
                    })
                });
                if meets && state.block() != blazerod_data::Block::LILY_PAD {
                    friction += state.block().friction();
                    count += 1;
                }
            }
        }
    }
    (count > 0 && friction > 0.0).then(|| friction / f32::from(count))
}
