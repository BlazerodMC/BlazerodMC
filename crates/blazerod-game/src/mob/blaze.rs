//! What a blaze does besides: it rises to its target, is hurt by water, and shoots in volleys
//! of three (`Blaze`, `Blaze.BlazeAttackGoal`). A tick only notes the shot, [`crate::game`]
//! makes it.

use blazerod_data::EntityType;
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::goals::{Seen, squared};
use super::harm::Harm;
use crate::collision::{BlockView, Collider};
use crate::experience_orb::Follower;

/// The ticks charged before the first shot, between two shots, and after the third.
const CHARGE: i32 = 60;
const BETWEEN: i32 = 6;
const REST: i32 = 100;
/// The ticks between two blows by hand.
const BLOW: i32 = 20;
/// The askings it walks on towards one it no longer sees.
const LOST: u8 = 5;
/// The ticks between two draws of how far above its eyes it lets its target be.
const HOVERS: i32 = 100;

#[derive(Debug, Clone, Default)]
pub(crate) struct Blaze {
    step: u8,
    time: i32,
    lost: u8,
    /// Burning to the eye, about to shoot.
    pub(crate) charged: bool,
    height: f64,
    height_in: i32,
    /// The way a small fireball leaves in this tick.
    pub(crate) shot: Option<[f64; 3]>,
}

impl Mob {
    pub(crate) fn is_blaze(&self) -> bool {
        self.species.kind == EntityType::BLAZE
    }

    /// Before it moves: it falls slowly, water hurts it, and it rises towards a target above
    /// (`aiStep`, `customServerAiStep`).
    pub(super) fn hover<V: BlockView>(&mut self, seen: &Seen<V>) {
        if !self.on_ground && self.velocity[1] < 0.0 {
            self.velocity[1] *= 0.6;
        }
        if seen.fluids.0 > 0.0 {
            self.harms.push(Harm::Block("minecraft:drown", 1.0));
        }
        self.blaze.height_in -= 1;
        if self.blaze.height_in <= 0 {
            self.blaze.height_in = HOVERS;
            self.blaze.height = self.ai.random.triangle(0.5, 6.891);
        }
        if let Some(target) = self.target_of(seen) {
            let theirs = target.position[1] + target.eye_height;
            if theirs > self.position[1] + self.eye_height() + self.blaze.height {
                let rise = f64::from(0.3_f32);
                self.velocity[1] += (rise - self.velocity[1]) * rise;
            }
        }
    }

    pub(super) fn starts_volley(&mut self) {
        self.blaze.step = 0;
    }

    pub(super) fn ends_volley(&mut self) {
        self.blaze.charged = false;
        self.blaze.lost = 0;
    }

    /// `BlazeAttackGoal.tick`.
    pub(super) fn fight<V: BlockView>(&mut self, seen: &Seen<V>, collider: &mut Collider) {
        self.blaze.time -= 1;
        let Some(target) = self.target_of(seen) else {
            return;
        };
        let sees = self.sees(&target, seen);
        self.blaze.lost = if sees {
            0
        } else {
            self.blaze.lost.saturating_add(1)
        };
        let far = squared(self.position, target.position);
        let range = self.follow_range();
        if far < 4.0 {
            if !sees {
                return;
            }
            if self.blaze.time <= 0 {
                self.blaze.time = BLOW;
                self.hunt.blow = Some(target.id);
            }
            self.walk_to(seen, collider, target.position, 1.0);
        } else if far < range * range && sees {
            if self.blaze.time <= 0 {
                self.volley(target, far);
            }
            let [x, y, z] = target.position;
            self.control.look_at_by([x, y + target.eye_height, z], 10.0);
        } else if self.blaze.lost < LOST {
            self.walk_to(seen, collider, target.position, 1.0);
        }
    }

    /// The next of the charge, three shots and the rest.
    fn volley(&mut self, target: Follower, far: f64) {
        self.blaze.step += 1;
        match self.blaze.step {
            1 => {
                self.blaze.time = CHARGE;
                self.blaze.charged = true;
            }
            2..=4 => self.blaze.time = BETWEEN,
            _ => {
                self.blaze.time = REST;
                self.blaze.step = 0;
                self.blaze.charged = false;
            }
        }
        if self.blaze.step > 1 {
            let spread = 2.297 * (far.sqrt().sqrt() * 0.5);
            let [x, y, z] = self.position;
            let middle = y + f64::from(self.dimensions()[1]) * 0.5;
            let [tx, ty, tz] = target.position;
            let up = ty + target.height * 0.5 - middle;
            let random = &mut self.ai.random;
            let east = random.triangle(tx - x, spread);
            let south = random.triangle(tz - z, spread);
            self.blaze.shot = Some([east, up, south]);
        }
    }
}
