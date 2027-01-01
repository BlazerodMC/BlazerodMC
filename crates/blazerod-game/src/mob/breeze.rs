//! What a breeze does about its target (`BreezeAi`): it slides to a spot around it, then
//! shoots a wind charge from there. A tick only notes the shot, [`crate::game`] makes it.

use blazerod_data::{EntityType, MobEffect, SoundEvent};
use blazerod_protocol::play::entity::Pose;
use blazerod_worldgen::mth::{cos, sin};
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::goals::{Seen, squared};
use crate::body::cell;
use crate::collision::{BlockView, Collider};
use crate::experience_orb::Follower;

mod jump;

/// The ticks a charge is inhaled, then those before another could leave.
const CHARGE: u16 = 15;
const RECOVER: u16 = 4;
/// The ticks the whole shot lasts, and those before the next.
const SHOT: u32 = 20;
const COOLDOWN: u16 = 10;
/// The ticks during which it wants to shoot, once a slide is over.
const EAGER: u16 = 60;
/// And once a leap is.
const EAGER_AFTER_LEAP: u16 = 100;
/// The ticks for which a hit is remembered.
const HURT: u16 = 40;
/// It shoots at what is closer than 16 blocks, squared.
const RANGE: f64 = 256.0;
/// A slide is given up after 20 to 40 ticks.
const SLIDE: u32 = 20;
const SLIDE_SPEED: f64 = 0.6;
/// The inner and the middle circle around the target.
const INNER: f64 = 4.0;
const MIDDLE: f64 = 8.0;

/// What a memory with a time to live holds: present for that many ticks after the one which
/// set it.
#[derive(Debug, Clone, Copy, Default)]
struct Left(u16);

impl Left {
    fn set(&mut self, ticks: u16) {
        self.0 = ticks + 1;
    }

    fn pass(&mut self) {
        self.0 = self.0.saturating_sub(1);
    }

    fn gone(self) -> bool {
        self.0 == 0
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Breeze {
    eager: Left,
    cooldown: Left,
    charging: Left,
    recovering: Left,
    /// Until which tick the shot and the slide under way last.
    shooting: Option<u32>,
    sliding: Option<u32>,
    pose: Option<Pose>,
    /// The leap: the ticks before the next, those it still inhales, until which tick it
    /// lasts at most, where to, and whether it left from water.
    rest: Left,
    inhaling: Left,
    until: Option<u32>,
    spot: [i32; 3],
    from_water: bool,
    /// The ticks for which it counts as just hurt (`HURT_BY`), by anything.
    hurt: Left,
    /// The player a charge leaves for in this tick.
    pub(crate) shot: Option<i32>,
}

impl Mob {
    pub(crate) fn is_breeze(&self) -> bool {
        self.species.kind == EntityType::BREEZE
    }

    /// It was hurt (`HurtBySensor`).
    pub(crate) fn hurt_felt(&mut self) {
        self.breeze.hurt.set(HURT);
    }

    /// Whether it is on a slide, during which nothing else of its fight goes on.
    pub(super) fn sliding(&self) -> bool {
        self.breeze.sliding.is_some()
    }

    /// The pose a living creature is told in.
    pub(crate) fn pose(&self) -> Pose {
        self.breeze.pose.unwrap_or(Pose::Standing)
    }

    pub(super) fn tick_breeze<V: BlockView>(&mut self, seen: &Seen<V>, collider: &mut Collider) {
        let breeze = &mut self.breeze;
        for left in [
            &mut breeze.eager,
            &mut breeze.cooldown,
            &mut breeze.charging,
            &mut breeze.recovering,
            &mut breeze.rest,
            &mut breeze.inhaling,
            &mut breeze.hurt,
        ] {
            left.pass();
        }
        let target = self.target_of(seen);
        if target.is_none() {
            self.breeze.eager = Left::default();
        }
        self.go_on_sliding(target);
        if self.breeze.sliding.is_none() && !self.jumping() {
            self.go_on_shooting(target);
        }
        // After the shot, which a landing thus leaves to the next tick.
        self.go_on_leaping(seen);
        let Some(target) = target else {
            return;
        };
        let busy = self.breeze.shooting.is_some() || self.breeze.sliding.is_some();
        if busy || self.jumping() {
            return;
        }
        if self.breeze.eager.gone() && self.start_leap(seen, target) {
            return;
        }
        // `ShootWhenStuck`: it cannot slide, so it shoots from where it is.
        let afloat = seen.fluids.0 > 0.0 || self.effects.get(MobEffect::LEVITATION).is_some();
        if self.breeze.eager.gone() {
            if afloat {
                self.breeze.eager.set(EAGER);
            } else if self.on_ground && self.breeze.rest.gone() {
                self.start_sliding(seen, collider, target);
            }
        }
    }

    /// `SlideToTargetSink`: once the way is walked, or given up, it wants to shoot.
    fn go_on_sliding(&mut self, target: Option<Follower>) {
        let Some(until) = self.breeze.sliding else {
            return;
        };
        if !self.walk.done() && self.ticks <= until {
            return;
        }
        self.walk.stop();
        self.breeze.sliding = None;
        self.breeze.pose = None;
        if target.is_some() {
            self.breeze.eager.set(EAGER);
        }
    }

    /// `Shoot`.
    fn go_on_shooting(&mut self, target: Option<Follower>) {
        let Some(target) = target else {
            return self.stop_shooting();
        };
        if self.breeze.shooting.is_none() {
            let ready = !self.breeze.eager.gone()
                && self.breeze.cooldown.gone()
                && self.breeze.charging.gone()
                && self.breeze.recovering.gone();
            if !ready {
                return;
            }
            if squared(self.position, target.position) >= RANGE {
                self.breeze.eager = Left::default();
                return;
            }
            self.breeze.pose = Some(Pose::Shooting);
            self.breeze.charging.set(CHARGE);
            self.breeze.shooting = Some(self.ticks + SHOT);
            self.noise(SoundEvent::ENTITY_BREEZE_INHALE, 1.0, 1.0);
        }
        let over = self.breeze.shooting.is_some_and(|until| self.ticks > until);
        if over || self.breeze.eager.gone() {
            return self.stop_shooting();
        }
        let [x, y, z] = target.position;
        self.control.look_at_by([x, y + target.eye_height, z], 30.0);
        if self.breeze.charging.gone() && self.breeze.recovering.gone() {
            self.breeze.recovering.set(RECOVER);
            self.breeze.shot = Some(target.id);
            self.noise(SoundEvent::ENTITY_BREEZE_SHOOT, 1.5, 1.0);
        }
    }

    fn stop_shooting(&mut self) {
        if self.breeze.shooting.take().is_none() {
            return;
        }
        self.breeze.pose = None;
        self.breeze.cooldown.set(COOLDOWN);
        self.breeze.eager = Left::default();
    }

    /// `Slide`: away from a target which is in the inner circle, else behind it or in the
    /// middle circle.
    fn start_sliding<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        target: Follower,
    ) {
        let away = self.encircled(target.position).then(|| {
            let spot = self.spot_away(seen, [5, 5], true, Some(target.position))?;
            let farther = squared(spot, target.position) > squared(self.position, target.position);
            let clear = crate::raycast::clip_colliders(seen.world, self.position, spot);
            (farther && clear.is_none()).then_some(spot)
        });
        let spot = away.flatten().unwrap_or_else(|| {
            if self.ai.random.next_bool() {
                self.behind(target)
            } else {
                self.middle(target.position)
            }
        });
        let spot = cell(spot).map(f64::from);
        let spot = [spot[0] + 0.5, spot[1], spot[2] + 0.5];
        if self.walk_to(seen, collider, spot, SLIDE_SPEED) {
            let longer = self.ai.random.next_int_bounded(SLIDE as i32 + 1);
            let until = self.ticks + SLIDE + u32::try_from(longer).unwrap_or(0);
            self.breeze.sliding = Some(until);
            self.breeze.pose = Some(Pose::Sliding);
            self.noise(SoundEvent::ENTITY_BREEZE_SLIDE, 1.0, 1.0);
        }
    }

    /// `withinInnerCircleRange`: less than four blocks across and ten up or down from the
    /// middle of its cell.
    fn encircled(&self, [x, y, z]: [f64; 3]) -> bool {
        let [a, b, c] = cell(self.position).map(|c| f64::from(c) + 0.5);
        (x - a).hypot(z - c) < INNER && (y - b).abs() < 10.0
    }

    /// A spot four to eight blocks behind the target, within a quarter turn or so.
    fn behind(&mut self, target: Follower) -> [f64; 3] {
        let turn = self.ai.random.next_gaussian() as f32 * 90.0 / 2.0;
        let angle = (target.yaw + 180.0 + turn).to_radians();
        let far = 4.0 + f64::from(self.ai.random.next_float()) * (MIDDLE - INNER);
        let [x, y, z] = target.position;
        [
            x - f64::from(sin(angle)) * far,
            y,
            z + f64::from(cos(angle)) * far,
        ]
    }

    /// A spot on the way to the target, four to eight blocks short of it.
    fn middle(&mut self, target: [f64; 3]) -> [f64; 3] {
        let way = [0, 1, 2].map(|i| target[i] - self.position[i]);
        let length = squared(self.position, target).sqrt();
        let short = MIDDLE + self.ai.random.next_double() * (INNER - MIDDLE);
        let walked = if length < 1.0e-5 {
            0.0
        } else {
            (length - short) / length
        };
        [0, 1, 2].map(|i| self.position[i] + way[i] * walked)
    }
}

#[cfg(test)]
mod tests;
