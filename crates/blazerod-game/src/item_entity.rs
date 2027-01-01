//! An item on the ground (`world/entity/item/ItemEntity`): what one tick does to it, and what two
//! of them do to each other.
//!
//! Not handled: damage, and the blocks that act on what is inside them.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use blazerod_nbt::{Compound, Tag};

use blazerod_worldgen::random::LegacyRandom;

pub(crate) use crate::body::cell;
use crate::body::{AIR_DRAG, Body, state_at};
use crate::collision::{BlockView, Collider};
use crate::fluid::push;
use crate::inventory::Stack;
use crate::mob::fluid_heights;

/// `sized(0.25F, 0.25F)`.
pub(crate) const HALF_WIDTH: f64 = 0.125;
pub const HEIGHT: f64 = 0.25;
const GRAVITY: f64 = 0.04;
/// How deep it must be for a fluid to hold it up, and what that fluid leaves of its way
/// sideways (`setFluidMovement`).
const DEEP: f64 = 0.1_f32 as f64;
const WATER_KEEPS: f64 = 0.99_f32 as f64;
const LAVA_KEEPS: f64 = 0.95_f32 as f64;
/// What it rises by a tick, until it rises this fast.
const LIFT: f64 = 5.0e-4_f32 as f64;
const LIFTED: f64 = 0.06_f32 as f64;
pub const LIFETIME: i32 = 6000;
/// A pickup delay that never runs out, and an age that never grows.
pub const NEVER_PICKED_UP: i32 = 32767;
pub const NEVER_DESPAWNS: i32 = -32768;

#[derive(Debug, Clone)]
pub struct ItemEntity {
    pub id: i32,
    pub uuid: u128,
    pub body: Body,
    pub yaw: f32,
    /// Only `rotate` changes it.
    pub pitch: f32,
    pub age: i32,
    pub pickup_delay: i32,
    /// `NoGravity`, which only an entity file or a command gives.
    pub no_gravity: bool,
    pub stack: Stack,
    /// The ticks it still burns; below zero once it has been put out.
    pub(crate) fire: i32,
    /// The only player who may pick it up (`target`).
    pub target: Option<u128>,
    /// The player who threw it (`thrower`).
    pub thrower: Option<u128>,
    /// Ticks lived (`tickCount`).
    pub(crate) ticks: u32,
    /// The stack was set since the trackers last read it.
    pub(crate) dirty: bool,
    /// To be announced without waiting for the interval (`needsSync`).
    pub(crate) needs_sync: bool,
    pub(crate) removed: bool,
    /// The saved entity it was read from: what we do not know of is written back.
    saved: Option<Box<Compound>>,
}

impl Deref for ItemEntity {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for ItemEntity {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

impl ItemEntity {
    /// The `CustomName` of the entity, kept from its file.
    pub(crate) fn custom_name(&self) -> Option<&Tag> {
        self.saved.as_ref()?.get("CustomName")
    }

    pub(crate) fn tag(&self, name: &str) -> Option<&Tag> {
        self.saved.as_ref()?.get(name)
    }

    /// `hurtServer` on its `Health`: whether nothing is left of it.
    pub(crate) fn hurt(&mut self, damage: f32) -> bool {
        let health = self.tag("Health").and_then(Tag::as_int).unwrap_or(5);
        let health = (health as f32 - damage) as i32;
        let saved = self.saved.get_or_insert_with(|| Box::new(nbt::fresh()));
        saved.insert("Health", Tag::Short(health as i16));
        health <= 0
    }

    /// An item just created: no delay, and the velocity given.
    #[must_use]
    pub fn new(id: i32, uuid: u128, position: [f64; 3], velocity: [f64; 3], stack: Stack) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(2.0 * HALF_WIDTH, HEIGHT, position, velocity),
            yaw: 0.0,
            pitch: 0.0,
            age: 0,
            pickup_delay: 0,
            no_gravity: false,
            fire: 0,
            stack,
            target: None,
            thrower: None,
            ticks: 0,
            dirty: false,
            needs_sync: false,
            removed: false,
            saved: None,
        }
    }

    /// `isMergable`.
    #[must_use]
    pub fn mergeable(&self) -> bool {
        !self.removed
            && self.pickup_delay != NEVER_PICKED_UP
            && self.age != NEVER_DESPAWNS
            && self.age < LIFETIME
            && self.stack.count < self.stack.kind.max
    }

    /// `tick` up to the merge: gravity, getting out of blocks, movement and friction. Returns the
    /// velocity before the tick, and whether the item is now in another block cell (`None`: it
    /// fell out of the world).
    pub(crate) fn advance(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        min_y: i32,
        fast_lava: bool,
    ) -> Option<([f64; 3], bool)> {
        self.ticks = self.ticks.wrapping_add(1);
        if self.position[1] < f64::from(min_y - 64) {
            self.removed = true;
            return None;
        }
        // `Entity.baseTick`: the fluids it is in push it, here and again at the end.
        let [water, lava] = self.in_fluids(world, fast_lava);
        if self.pickup_delay > 0 && self.pickup_delay != NEVER_PICKED_UP {
            self.pickup_delay -= 1;
        }
        let from = self.position;
        let before = self.velocity;
        // Adding the whole vector turns a -0.0 into 0.0.
        let [x, y, z] = self.velocity;
        let gravity = self.gravity();
        let keeps = if water > DEEP {
            Some(WATER_KEEPS)
        } else {
            (lava > DEEP).then_some(LAVA_KEEPS)
        };
        if let Some(keeps) = keeps {
            let rise = if y < LIFTED { y + LIFT } else { y };
            self.velocity = [x * keeps, rise, z * keeps];
        } else if gravity != 0.0 {
            self.velocity = [x + 0.0, y - gravity, z + 0.0];
        }
        // `noCollision` of the box shrunk by 1e-7: inside a block, it is pushed out through it.
        let mut shrunk = self.bounds();
        shrunk.min = shrunk.min.map(|c| c + 1.0e-7);
        shrunk.max = shrunk.max.map(|c| c - 1.0e-7);
        let stuck = collider.touches(world, self.mover(), shrunk);
        if stuck {
            self.leave_block(world, random);
        }
        let [x, _, z] = self.velocity;
        let still = self.on_ground && x * x + z * z <= f64::from(1.0e-5_f32);
        if still && (self.ticks as i32).wrapping_add(self.id) % 4 != 0 {
            self.step_on(world, stuck);
        } else {
            let gravity = self.gravity();
            let dy = self.body.travel(world, collider, stuck, gravity);
            self.step_on(world, stuck);
            if !stuck {
                self.fall(dy);
            }
            let mut ground = AIR_DRAG;
            if self.on_ground {
                ground *= state_at(world, self.below(0.999_999)).block().friction();
            }
            self.velocity[0] *= f64::from(ground);
            self.velocity[1] *= f64::from(AIR_DRAG);
            self.velocity[2] *= f64::from(ground);
            if self.on_ground && self.velocity[1] < 0.0 {
                self.velocity[1] *= -0.5;
            }
        }
        let moved = cell(from) != cell(self.position);
        let [water, lava] = self.in_fluids(world, fast_lava);
        self.needs_sync |= water > 0.0 || lava > 0.0;
        Some((before, moved))
    }

    /// How high water and lava stand over its feet, and their push on it (`updateFluidInteraction`).
    /// Where no fluid is around, no block is read.
    fn in_fluids(&mut self, world: &impl BlockView, fast_lava: bool) -> [f64; 2] {
        let bounds = self.bounds();
        // A block further sideways, from where a current is judged.
        let [x, y, z] = cell(bounds.min);
        let [to_x, to_y, to_z] = cell(bounds.max);
        if !world.may_hold_fluid([x - 1, y, z - 1], [to_x + 1, to_y, to_z + 1]) {
            return [0.0; 2];
        }
        let heights = fluid_heights(world, &self.body);
        if heights != [0.0; 2] {
            let add = push(world, bounds, self.velocity, fast_lava);
            self.velocity = std::array::from_fn(|a| self.velocity[a] + add[a]);
        }
        heights
    }

    /// The end of the tick, after the merge: age, what to announce at once, and despawn.
    pub(crate) fn grow_old(&mut self, before: [f64; 3]) {
        if self.age != NEVER_DESPAWNS {
            self.age += 1;
        }
        let change: f64 = (0..3).map(|a| (self.velocity[a] - before[a]).powi(2)).sum();
        self.needs_sync |= change > 0.01;
        self.removed |= self.age >= LIFETIME;
    }

    /// `getGravity`.
    fn gravity(&self) -> f64 {
        if self.no_gravity { 0.0 } else { GRAVITY }
    }

    /// `tryToMerge`, with `other` mergeable and within reach. The larger stack takes the other one,
    /// up to 64; what is left of the smaller one is not announced.
    pub(crate) fn merge(&mut self, other: &mut Self) {
        let fits = self.stack.count + other.stack.count <= other.stack.kind.max;
        let same = Arc::ptr_eq(&self.stack.kind, &other.stack.kind);
        let reserved_alike = self.target == other.target;
        if !fits || !reserved_alike || !(same || self.stack.kind == other.stack.kind) {
            return;
        }
        let (to, from) = if other.stack.count < self.stack.count {
            (self, other)
        } else {
            (other, self)
        };
        let moved = (to.stack.kind.max.min(64) - to.stack.count).min(from.stack.count);
        to.stack.count += moved;
        to.dirty = true;
        from.stack.count -= moved;
        to.pickup_delay = to.pickup_delay.max(from.pickup_delay);
        to.age = to.age.min(from.age);
        from.removed |= from.stack.count <= 0;
    }
}

pub(crate) mod nbt;

#[cfg(test)]
mod tests;
