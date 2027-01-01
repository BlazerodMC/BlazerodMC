//! A minecart (`AbstractMinecart`, `OldMinecartBehavior`): it rolls along rails, and over
//! the ground where there is none. The game places and breaks it (`game/carts.rs`).

mod nbt;
#[cfg(test)]
mod tests;
mod track;

use std::ops::{Deref, DerefMut};

use crate::body::Body;
use crate::collision::{BlockView, Collider};
use crate::fluid::{current, wets};

/// `sized`.
const WIDTH: f64 = 0.98_f32 as f64;
const HEIGHT: f64 = 0.7_f32 as f64;
/// `getDefaultGravity`, out of water and in it.
const GRAVITY: [f64; 2] = [0.04, 0.005];

#[derive(Debug, Clone)]
pub struct Minecart {
    pub id: i32,
    pub uuid: u128,
    pub(crate) body: Body,
    pub(crate) yaw: f32,
    /// Which end leads (`isFlipped`).
    pub(crate) flipped: bool,
    /// The ticks of the shake which a knock gives, its side, and what the knocks add up to.
    pub(crate) shake: i32,
    pub(crate) side: i32,
    pub(crate) damage: f32,
    pub(crate) needs_sync: bool,
    /// What it shows has changed.
    pub(crate) dirty: bool,
    pub(crate) removed: bool,
    /// Who sits in it, one at most, and whether that has changed. Not saved.
    pub(crate) riders: Vec<i32>,
    pub(crate) riders_changed: bool,
    /// Riders of its file which are of a kind we cannot hold: written back with it, and set
    /// down when it goes.
    pub(crate) stowed: Vec<blazerod_nbt::Compound>,
    /// The way its rider holds the keys towards (`getLastClientMoveIntent`), as `[x, z]`.
    pub(crate) intent: [f64; 2],
    /// Whether it was in water after its last movement (`isInWater`).
    wet: bool,
    /// The entry it was read from, for what is not held here.
    saved: Option<Box<blazerod_nbt::Compound>>,
}

impl Deref for Minecart {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for Minecart {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

impl Minecart {
    #[must_use]
    pub fn new(id: i32, uuid: u128, position: [f64; 3]) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(WIDTH, HEIGHT, position, [0.0; 3]),
            yaw: 0.0,
            flipped: false,
            shake: 0,
            side: 1,
            damage: 0.0,
            needs_sync: false,
            dirty: false,
            removed: false,
            riders: Vec::new(),
            riders_changed: false,
            stowed: Vec::new(),
            intent: [0.0; 2],
            wet: false,
            saved: None,
        }
    }

    /// `setCustomName`: the one of the item it was made from.
    pub(crate) fn set_name(&mut self, name: blazerod_nbt::Tag) {
        let saved = self.saved.get_or_insert_with(Box::default);
        saved.insert("CustomName", name);
    }

    /// `hurtServer`: whether it breaks. Each point of damage counts for ten, and more than
    /// forty breaks it.
    pub(crate) fn knock(&mut self, damage: f32) -> bool {
        self.side = -self.side;
        self.shake = 10;
        self.damage += damage * 10.0;
        (self.dirty, self.needs_sync) = (true, true);
        self.damage > 40.0
    }

    pub(crate) fn tick(&mut self, world: &impl BlockView, collider: &mut Collider, min_y: i32) {
        if self.shake > 0 {
            self.shake -= 1;
            self.dirty = true;
        }
        if self.damage > 0.0 {
            self.damage -= 1.0;
            self.dirty = true;
        }
        let from = self.body.position;
        let wet = self.wet;
        self.body.velocity[1] -= GRAVITY[usize::from(wet)];
        match track::under(world, from) {
            Some(rail) => track::roll(self, world, collider, rail, wet),
            None => self.leave_track(world, collider, wet),
        }
        self.turn_to(from);
        self.meet_water(world);
        if self.body.position[1] < f64::from(min_y - 64) {
            self.removed = true;
        }
    }

    /// `updateFluidInteraction`: after its movement, water takes it along.
    fn meet_water(&mut self, world: &impl BlockView) {
        let bounds = self.body.bounds();
        self.wet = wets(world, bounds);
        let mut push = current(world, bounds);
        let [vx, vy, vz] = self.body.velocity;
        let length = push.iter().map(|c| c * c).sum::<f64>().sqrt();
        // What hardly moves is still moved a little (`applyCurrentsTo`).
        let still = (vx + push[0]).powi(2) + (vz + push[2]).powi(2) < 9.0e-6;
        if still && length > f64::from(1.0e-5_f32) && length < 0.004_500_000_000_000_000_5 {
            push = push.map(|c| c / length * 0.004_500_000_000_000_000_5);
        }
        self.body.velocity = [vx + push[0], vy + push[1], vz + push[2]];
    }

    /// `comeOffTrack`.
    fn leave_track(&mut self, world: &impl BlockView, collider: &mut Collider, wet: bool) {
        let most = track::most_speed(wet);
        for axis in [0, 2] {
            self.body.velocity[axis] = self.body.velocity[axis].clamp(-most, most);
        }
        if self.body.on_ground {
            self.body.velocity = self.body.velocity.map(|v| v * 0.5);
        }
        self.body.travel(world, collider, false, GRAVITY[0]);
        if !self.body.on_ground {
            self.body.velocity = self.body.velocity.map(|v| v * f64::from(0.95_f32));
        }
    }

    /// It faces along the way it went, and keeps the end it leads with.
    fn turn_to(&mut self, from: [f64; 3]) {
        let before = self.yaw;
        let [x, z] = [
            from[0] - self.body.position[0],
            from[2] - self.body.position[2],
        ];
        if x * x + z * z > 0.001 {
            self.yaw = (z.atan2(x) * 180.0 / std::f64::consts::PI) as f32;
            if self.flipped {
                self.yaw += 180.0;
            }
        }
        let turned = crate::game::wrap_degrees(self.yaw - before);
        if !(-170.0..170.0).contains(&turned) {
            self.yaw += 180.0;
            self.flipped = !self.flipped;
        }
        self.yaw %= 360.0;
    }
}
