//! `RangedBowAttackGoal`: coming into range, strafing around the target, drawing the bow and
//! letting go. A tick only notes the shot, [`crate::game`] makes the arrow.

use blazerod_nbt::Tag;
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::goals::Seen;
use crate::collision::{BlockView, Collider};
use crate::experience_orb::Follower;

/// `attackRadius`, squared.
const RANGE: f64 = 15.0 * 15.0;
/// The ticks of seeing the target before it stands, and between two draws of its strafing.
const SETTLE: i32 = 20;
/// The ticks a bow is drawn before it lets go, and unseen ticks which make it give up.
const DRAWN: u32 = 20;
const LOST: i32 = -60;
/// The ticks between two arrows; `Hard` shortens them.
const INTERVAL: i32 = 40;
const HARD_INTERVAL: i32 = 20;

/// What an archer remembers between two ticks.
#[derive(Debug, Clone)]
pub(crate) struct Bow {
    /// Ticks the target has been seen, or (below zero) has not.
    seen_for: i32,
    /// Ticks before it may draw again.
    pub(crate) wait: i32,
    /// Ticks since it last drew its strafing, -1 while it walks.
    strafing: i32,
    clockwise: bool,
    backwards: bool,
    /// Ticks the bow has been drawn, if it is.
    pub(crate) drawn: Option<u32>,
    /// An arrow for the game to shoot at this player.
    pub(crate) shot: Option<i32>,
}

impl Default for Bow {
    fn default() -> Self {
        Self {
            seen_for: 0,
            wait: -1,
            strafing: -1,
            clockwise: false,
            backwards: false,
            drawn: None,
            shot: None,
        }
    }
}

impl Mob {
    /// Whether the main hand holds a bow.
    pub(crate) fn holds_bow(&self) -> bool {
        let Some(Tag::Compound(worn)) = self.tag("equipment") else {
            return false;
        };
        let Some(Tag::Compound(held)) = worn.get("mainhand") else {
            return false;
        };
        matches!(held.get("id"), Some(Tag::String(id)) if id.to_string_lossy() == "minecraft:bow")
    }

    /// `Hard` draws again sooner.
    pub(crate) fn hasten_bow(&mut self) {
        self.bow.wait = HARD_INTERVAL;
    }

    pub(super) fn lower_bow(&mut self) {
        let shot = self.bow.shot;
        self.bow = Bow {
            shot,
            clockwise: self.bow.clockwise,
            backwards: self.bow.backwards,
            ..Bow::default()
        };
        self.hunt.aggressive = false;
    }

    /// `RangedBowAttackGoal.tick`.
    pub(super) fn shoot_at_target<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        modifier: f64,
    ) {
        let Some(player) = self.target_of(seen) else {
            return;
        };
        let far = super::goals::squared(self.position, player.position);
        let sees = self.sees(&player, seen);
        if sees != (self.bow.seen_for > 0) {
            self.bow.seen_for = 0;
        }
        self.bow.seen_for += if sees { 1 } else { -1 };
        if far <= RANGE && self.bow.seen_for >= SETTLE {
            self.walk.stop();
            self.bow.strafing += 1;
        } else {
            self.walk_to(seen, collider, player.position, modifier);
            self.bow.strafing = -1;
        }
        if self.bow.strafing >= SETTLE {
            if self.ai.random.next_float() < 0.3 {
                self.bow.clockwise = !self.bow.clockwise;
            }
            if self.ai.random.next_float() < 0.3 {
                self.bow.backwards = !self.bow.backwards;
            }
            self.bow.strafing = 0;
        }
        let [x, y, z] = player.position;
        let eyes = [x, y + player.eye_height, z];
        if self.bow.strafing > -1 {
            if far > RANGE * 0.75 {
                self.bow.backwards = false;
            } else if far < RANGE * 0.25 {
                self.bow.backwards = true;
            }
            let forward = if self.bow.backwards { -0.5 } else { 0.5 };
            let right = if self.bow.clockwise { 0.5 } else { -0.5 };
            self.walk.strafe = Some([forward, right]);
            self.face(&player);
        }
        self.control.look_at_by(eyes, 30.0);
        self.draw(&player, sees);
    }

    /// `lookAt`: the body itself turns, by 30 degrees at most.
    fn face(&mut self, player: &Follower) {
        let [x, _, z] = player.position;
        let (east, south) = (x - self.position[0], z - self.position[2]);
        let toward = south.atan2(east).to_degrees() as f32 - 90.0;
        let turn = super::control::wrap(toward - self.yaw).clamp(-30.0, 30.0);
        self.yaw = (self.yaw + turn).rem_euclid(360.0);
    }

    fn draw(&mut self, player: &Follower, sees: bool) {
        let Some(drawn) = self.bow.drawn else {
            self.bow.wait -= 1;
            if self.bow.wait <= 0 && self.bow.seen_for >= LOST {
                self.bow.drawn = Some(0);
            }
            return;
        };
        let drawn = drawn + 1;
        self.bow.drawn = Some(drawn);
        if !sees && self.bow.seen_for < LOST {
            self.bow.drawn = None;
        } else if sees && drawn >= DRAWN {
            self.bow.drawn = None;
            self.bow.shot = Some(player.id);
            self.bow.wait = INTERVAL;
        }
    }
}

#[cfg(test)]
mod tests;
