//! The fluids a player touches, their swimming and pose (`Player.updatePlayerPose`,
//! `Entity.updateSwimming`, `EntityFluidInteraction`). What is observable:
//! - the intended pose (swimming, sneaking, standing) is only taken if its box fits; otherwise
//!   sneaking, otherwise the low box, and nothing changes if not even that one fits;
//! - one starts swimming when sprinting with eyes and feet in water, continues as long as the body
//!   touches it, never in flight;
//! - water cancels a fall, lava halves it.
//!
//! Not simulated: currents, fluid pushing and slowing, sleeping.

use super::traversal::{enters, intersected};
use blazerod_data::{Block, BlockState, Fluid};
use blazerod_protocol::play::entity::{EntityValue, Pose};

use super::Playing;
use super::movement::{FALL_RESETTING, Movement, Terrain, View, cell, tagged};
use crate::collision::{BlockView, Bounds, bounded};
use crate::entity_data::{POSE, SHIFT, SPRINT, SWIMMING};

/// What the last tick saw of the fluids around the player.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Wet {
    pub water: bool,
    /// The eyes are in water.
    pub(super) eyes: bool,
    pub lava: bool,
    /// Water cancels the fall until the next tick: a movement went through it.
    pub crossed_water: bool,
    /// What the movements since the last tick touched: the tick will retain it.
    pub pending: Touched,
}

/// What a movement encounters that matters for the fall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Touched {
    water: bool,
    /// The middle of the path goes through a block that stops the fall.
    resetting: bool,
}

/// Beyond that, the cells encountered in one tick are no longer remembered: an honest client
/// touches a few dozen.
const SEEN: usize = 256;

/// The box of a player and the height of their eyes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Size {
    pub width: f32,
    pub height: f32,
    pub eye: f32,
}

impl Size {
    /// The box of a player who stands at `position`.
    pub(super) fn bounds(self, position: [f64; 3]) -> Bounds {
        Bounds::sized(position, self.width, self.height)
    }
}

/// `Avatar.POSES`, as `scale` makes them (`LivingEntity.getDimensions`): a sleeper's is left
/// as it is.
pub(super) fn size(pose: Pose, scale: f32) -> Size {
    let (width, height, eye) = match pose {
        Pose::Crouching => (0.6, 1.5, 1.27),
        Pose::Swimming | Pose::SpinAttack | Pose::FallFlying => (0.6, 0.6, 0.4),
        Pose::Sleeping => (0.2, 0.2, 0.2),
        _ => (0.6, 1.8, 1.62),
    };
    let scale = if pose == Pose::Sleeping { 1.0 } else { scale };
    Size {
        width: width * scale,
        height: height * scale,
        eye: eye * scale,
    }
}

/// `FluidState.getHeight`: a full cell under the same fluid.
fn depth(view: &View, [x, y, z]: [i32; 3], state: BlockState) -> f32 {
    let above = view.block_state(x, y + 1, z);
    if above.is_some_and(|above| above.fluid() == state.fluid()) {
        1.0
    } else {
        f32::from(state.fluid_amount()) / 9.0
    }
}

/// The cells from `first` to `last`, bounds included.
fn cells(first: [i32; 3], last: [i32; 3]) -> impl Iterator<Item = [i32; 3]> {
    (first[0]..=last[0]).flat_map(move |x| {
        (first[1]..=last[1]).flat_map(move |y| (first[2]..=last[2]).map(move |z| [x, y, z]))
    })
}

/// `HoneyBlock.getOldDeltaY`: the velocity before the gravity and drag of the last tick.
fn old_speed(speed: f64) -> f64 {
    speed / f64::from(0.98_f32) + 0.08
}

impl Playing {
    /// `updateFluidInteraction`, for the pose and the fall.
    pub(super) fn sense(&mut self, view: &View) {
        let bounds = self.bounds();
        let min = bounds.min.map(|c| c + 0.001);
        let max = bounds.max.map(|c| c - 0.001);
        let first = cell(min);
        let last = max.map(|c| c.ceil() as i32 - 1);
        let mut wet = Wet {
            pending: self.body.wet.pending,
            ..Wet::default()
        };
        // Nothing if a neighboring chunk is missing.
        let columns = |axis: usize| (first[axis] - 1) >> 4..=(last[axis] + 1) >> 4;
        if columns(0).all(|x| columns(2).all(|z| view.has_chunk(x, z))) {
            let [x, y, z] = self.player.position;
            let eye = y + f64::from(self.size().eye);
            let column = cell([x, y, z]);
            for at in cells(first, last) {
                let state = view.state(at);
                if state.fluid() == Fluid::EMPTY {
                    continue;
                }
                let bottom = f64::from(at[1]);
                let top = bottom + f64::from(depth(view, at, state));
                if top < min[1] {
                    continue;
                }
                // The top is above the bottom of the box, hence the feet.
                if state.fluid() == Fluid::LAVA {
                    wet.lava = true;
                    continue;
                }
                wet.water = true;
                if at[0] == column[0] && at[2] == column[2] && eye >= bottom {
                    // `getHeightForCamera`: a source under a full face fills its cell.
                    let source = state.fluid_amount() == 8 && !state.fluid_falling();
                    let above = view.state([at[0], at[1] + 1, at[2]]);
                    let camera = if source && above.sturdy_faces() & 1 != 0 {
                        top.max(bottom + 1.0)
                    } else {
                        top
                    };
                    wet.eyes |= eye <= camera;
                }
            }
        }
        self.body.wet = wet;
    }

    /// The start of the player's tick: fluids then swimming (`baseTick`).
    pub(super) fn settle_swimming(&mut self, view: &View) {
        self.sense(view);
        let wet = self.body.wet;
        let held = if self.body.data.flag(SWIMMING) {
            wet.water
        } else {
            wet.eyes && view.state(cell(self.player.position)).fluid() == Fluid::WATER
        };
        let flying = self.player.abilities.flying;
        let swimming = !flying && self.body.data.flag(SPRINT) && held;
        self.body.data.set_flag(SWIMMING, swimming);
    }

    /// Records what a movement, from feet at `from` to feet at `to`, encounters. Vanilla rereads it
    /// axis by axis: height, then the larger of the intended ones.
    pub(super) fn wade(&mut self, view: &View, from: [f64; 3], to: [f64; 3], wanted: [f64; 3]) {
        let order = if wanted[0].abs() < wanted[2].abs() {
            [1, 2, 0]
        } else {
            [1, 0, 2]
        };
        self.travel.record(Movement {
            from,
            to,
            order: Some(order),
        });
        let mut seen = std::mem::take(&mut self.travel.seen);
        let mut segment = |from, to| {
            let touched = self.touched(view, from, to, f64::from(1.0e-5_f32), Some(&mut seen));
            self.body.wet.pending.water |= touched.water;
            self.body.wet.pending.resetting |= touched.resetting;
        };
        if from == to {
            // Standing still, the cells are judged anyway, so as not to be judged again.
            segment(from, to);
        }
        let mut at = from;
        for axis in order {
            let mut next = at;
            next[axis] = to[axis];
            if next != at {
                segment(at, next);
            }
            at = next;
        }
        self.travel.seen = seen;
    }

    /// After the tick's movement (`applyEffectsFromBlocks`): what the movements since the previous
    /// one touched is applied.
    pub(super) fn settle_crossed(&mut self, view: &View) {
        let touched = std::mem::take(&mut self.body.wet.pending);
        self.enter_blocks(view);
        self.travel.seen.clear();
        // Water counts until the next tick.
        self.body.wet.crossed_water = touched.water;
        if touched.resetting {
            self.player.fall_distance = 0.0;
        }
    }

    /// The `entityInside` that end a fall, for the blocks the box went through: `makeStuckInBlock`
    /// (cobweb, sweet berries, powder snow at the feet), a slide against honey, the end portals.
    fn enter_blocks(&mut self, view: &View) {
        let flying = self.player.abilities.flying;
        let feet = view.state(cell(self.player.position)).block();
        let mut reset = false;
        // `makeStuckInBlock`, which also ends what a smash or a burst forgave, in flight or not.
        let mut stuck = false;
        for index in 0..self.travel.seen.len() {
            let at = self.travel.seen[index];
            match view.state(at).block() {
                Block::COBWEB | Block::SWEET_BERRY_BUSH => {
                    stuck = true;
                    reset |= !flying;
                }
                Block::POWDER_SNOW if feet == Block::POWDER_SNOW => {
                    stuck = true;
                    reset |= !flying;
                }
                Block::END_PORTAL | Block::END_GATEWAY => reset = true,
                Block::HONEY_BLOCK if self.slides_down(at) => {
                    self.slide();
                    reset = true;
                }
                _ => {}
            }
        }
        if reset {
            self.player.fall_distance = 0.0;
        }
        if stuck {
            self.damage.settle();
        }
    }

    /// `HoneyBlock.isSlidingDown`: falling against a side of the block at `at`.
    pub(super) fn slides_down(&self, [x, y, z]: [i32; 3]) -> bool {
        let [px, py, pz] = self.player.position;
        let beside = 0.4375 + f64::from(self.size().width / 2.0);
        !self.player.on_ground
            && py <= f64::from(y) + 0.9375 - 1.0e-7
            && old_speed(self.body.velocity[1]) < -0.08
            && ((f64::from(x) + 0.5 - px).abs() + 1.0e-7 > beside
                || (f64::from(z) + 0.5 - pz).abs() + 1.0e-7 > beside)
    }

    /// `HoneyBlock.doSlideMovement`. Its sound and particles are not sent.
    fn slide(&mut self) {
        let old = old_speed(self.body.velocity[1]);
        let [x, y, z] = &mut self.body.velocity;
        if old < -0.13 {
            let factor = -0.05 / old;
            *x *= factor;
            *z *= factor;
        }
        *y = (-0.05 - 0.08) * f64::from(0.98_f32);
    }

    /// `checkInsideBlocks`: the water the box touches going from `from` to `to`
    /// (`collidedAlongVector`), the fall-stopping blocks its middle goes through
    /// (`VoxelShape.clip`).
    fn touched(
        &self,
        view: &View,
        from: [f64; 3],
        to: [f64; 3],
        margin: f64,
        mut seen: Option<&mut Vec<[i32; 3]>>,
    ) -> Touched {
        let mut found = Touched::default();
        // Beyond what can be resolved, nothing to traverse.
        let movement = [0, 1, 2].map(|a| to[a] - from[a]);
        if bounded(movement) != movement {
            return found;
        }
        let size = self.size();
        let mut at_target = size.bounds(to);
        // `applyEffectsFromBlocks` reads the deflated box, the packet the full box.
        at_target.min = at_target.min.map(|c| c + margin);
        at_target.max = at_target.max.map(|c| c - margin);
        let swept = size.bounds(from);
        let center = [0, 1, 2].map(|a| swept.min[a] + 0.5 * (swept.max[a] - swept.min[a]));
        let end = [0, 1, 2].map(|a| center[a] + movement[a]);
        let half = [0, 1, 2].map(|a| (swept.max[a] - swept.min[a]) * 0.5 - 1.0e-7);
        let clips = movement.iter().map(|d| d * d).sum::<f64>() >= 1.0e-7;
        intersected(movement, at_target, &mut |at, _| {
            let state = view.state(at);
            if state.block() == Block::AIR {
                return;
            }
            let resetting = tagged(state.block(), FALL_RESETTING);
            let water = state.fluid() == Fluid::WATER;
            // Those of `enter_blocks`, judged at the tick.
            let entered = matches!(
                state.block(),
                Block::POWDER_SNOW | Block::HONEY_BLOCK | Block::END_PORTAL | Block::END_GATEWAY
            );
            if !resetting && !water && !entered {
                return;
            }
            if let Some(seen) = seen.as_deref_mut() {
                if seen.contains(&at) {
                    return;
                }
                if seen.len() < SEEN {
                    seen.push(at);
                }
            }
            let corner = at.map(f64::from);
            if clips && resetting {
                let test = [0, 1, 2].map(|a| from[a] + movement[a] * 0.001 - corner[a]);
                let inside = test.iter().all(|&c| (0.0..1.0).contains(&c));
                found.resetting |=
                    inside || enters(from, to, corner, corner.map(|c| c + 1.0)).is_some();
            }
            if water {
                let top = corner[1] + f64::from(depth(view, at, state));
                let far = [corner[0] + 1.0, top, corner[2] + 1.0];
                let min = [0, 1, 2].map(|a| corner[a] - half[a]);
                let max = [0, 1, 2].map(|a| far[a] + half[a]);
                let holds = |p: [f64; 3]| (0..3).all(|a| p[a] >= min[a] && p[a] < max[a]);
                found.water |=
                    holds(center) || holds(end) || enters(center, end, min, max).is_some();
            }
        });
        found
    }

    /// The end of the player's tick (`updatePlayerPose`).
    pub(super) fn settle_pose(&mut self, terrain: Terrain) {
        let desired = if self.player.sleeping.is_some() {
            Pose::Sleeping
        } else if self.body.data.flag(SWIMMING) {
            Pose::Swimming
        } else if self.gliding() {
            Pose::FallFlying
        } else if self.spin.is_some() {
            Pose::SpinAttack
        } else if self.body.data.flag(SHIFT) && !self.player.abilities.flying {
            Pose::Crouching
        } else {
            Pose::Standing
        };
        let view = View::new(terrain.chunks);
        let mover = self.mover();
        let (position, scale) = (self.player.position, self.player.scale);
        let mut fits = |pose| {
            let Bounds { min, max } = size(pose, scale).bounds(position);
            let shrunk = Bounds {
                min: min.map(|c| c + 1.0e-7),
                max: max.map(|c| c - 1.0e-7),
            };
            !terrain.collider.touches(&view, mover, shrunk)
        };
        // A box that fits guarantees that the lowest one fits too.
        let spectator = self.player.game_mode == blazerod_world::save::GameType::Spectator;
        let pose = if fits(desired) {
            desired
        } else if !spectator && fits(Pose::Crouching) {
            Pose::Crouching
        } else if !fits(Pose::Swimming) {
            return;
        } else if spectator {
            desired
        } else {
            Pose::Swimming
        };
        self.body.pose = pose;
        self.body.data.set(POSE, EntityValue::Pose(pose));
    }

    /// `fallDamageResettingHack`: a movement going down through a block that stops the fall, or
    /// through water, without waiting for the tick.
    pub(super) fn cross(&mut self, view: &View, movement: [f64; 3]) {
        let to = self.player.position;
        let from = [0, 1, 2].map(|a| to[a] - movement[a]);
        let touched = self.touched(view, from, to, 0.0, None);
        self.body.wet.crossed_water |= touched.water;
        if touched.resetting {
            self.player.fall_distance = 0.0;
        }
    }
}
