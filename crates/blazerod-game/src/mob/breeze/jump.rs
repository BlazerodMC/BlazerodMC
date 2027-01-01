//! `LongJump`: it inhales, then leaps to a spot behind its target.

use blazerod_data::{Block, MobEffect, SoundEvent};
use blazerod_protocol::play::entity::Pose;
use blazerod_worldgen::random::RandomSource;

use super::{EAGER_AFTER_LEAP, Left, Mob};
use crate::body::{cell, state_at};
use crate::collision::BlockView;
use crate::experience_orb::Follower;
use crate::mob::goals::{Seen, squared};
use crate::mob::path::burns;
use crate::raycast::{clip_collider, clip_colliders};

/// The ticks it inhales for, and those before the next leap, fewer for one just hurt.
const INHALE: u16 = 10;
const REST: u16 = 10;
const REST_HURT: u16 = 2;
/// The ticks after which a leap is given up.
const LONGEST: u32 = 200;
/// A target this close is not leapt at.
const TOO_CLOSE: f64 = 4.0;
/// The angles it tries, in a drawn order.
const ANGLES: [i32; 5] = [40, 55, 60, 75, 80];
/// The fastest it can leave, for each block of its follow range.
const SPEED_PER_BLOCK: f32 = 0.058_333_334;
/// What of the speed which would reach the spot it leaves with.
const SHORT: f64 = 0.95_f32 as f64;
const GRAVITY: f64 = 0.08;
/// The ticks for which it counts as just hurt (`HURT_BY`).
const HURT: u32 = 40;

/// `LongJumpUtil.calculateJumpVectorForAngle`: the speed with which to leave `from` at `angle`
/// degrees to land half a block short of `to`, unless that is faster than `most`.
pub(super) fn leap_velocity(
    from: [f64; 3],
    to: [f64; 3],
    angle: i32,
    most: f32,
) -> Option<[f64; 3]> {
    let [east, south] = [to[0] - from[0], to[2] - from[2]];
    let length = east.hypot(south);
    let [back_east, back_south] = match length < 1.0e-5 {
        true => [0.0; 2],
        false => [east / length * 0.5, south / length * 0.5],
    };
    let [east, south] = [east - back_east, south - back_south];
    let up = to[1] - from[1];
    let angle = f64::from(angle as f32 * std::f32::consts::PI / 180.0);
    let heading = south.atan2(east);
    let across = east * east + south * south;
    let (sin, cos) = angle.sin_cos();
    let twice = f64::from(2.0 * angle as f32).sin();
    let square = across * GRAVITY / (across.sqrt() * twice - 2.0 * up * cos * cos);
    // Not a number and under nothing both give no leap.
    let speed = (square >= 0.0).then(|| square.sqrt())?;
    if speed > f64::from(most) {
        return None;
    }
    let flat = speed * cos;
    let velocity = [flat * heading.cos(), speed * sin, flat * heading.sin()];
    Some(velocity.map(|v| v * SHORT))
}

impl Mob {
    /// Whether it is in the air on a leap: nothing slows it down (`setDiscardFriction`).
    pub(crate) fn leaping(&self) -> bool {
        self.breeze.pose == Some(Pose::LongJumping)
    }

    /// Whether a leap is under way, from the inhaling on.
    pub(super) fn jumping(&self) -> bool {
        self.breeze.until.is_some()
    }

    /// Whether one started (`LongJump.canRun`).
    pub(super) fn start_leap<V: BlockView>(&mut self, seen: &Seen<V>, target: Follower) -> bool {
        let (water, lava) = seen.fluids;
        if !self.breeze.rest.gone() || (!self.on_ground && water <= 0.0) {
            return false;
        }
        if water > self.shallow() || lava > 0.0 {
            return false;
        }
        let range = self.follow_range();
        let far = squared(self.position, target.position);
        if far >= range * range {
            self.forget();
            return false;
        }
        if far.sqrt() - TOO_CLOSE <= 0.0 || !self.room_to_leap(seen.world) {
            return false;
        }
        let Some(spot) = self.landing(seen.world, target) else {
            return false;
        };
        let middle = spot.map(|c| f64::from(c) + 0.5);
        let over = [middle[0], middle[1] + 4.0, middle[2]];
        if ![middle, over]
            .iter()
            .any(|&at| self.sees_spot(seen.world, at))
        {
            return false;
        }
        self.breeze.spot = spot;
        self.breeze.until = Some(self.ticks + LONGEST);
        self.breeze.inhaling.set(INHALE);
        self.breeze.pose = Some(Pose::Inhaling);
        self.noise(SoundEvent::ENTITY_BREEZE_CHARGE, 1.0, 1.0);
        self.control.look_at(middle);
        true
    }

    /// Four blocks of air or water over it, and no honey under its middle.
    fn room_to_leap(&self, world: &impl BlockView) -> bool {
        let [x, y, z] = cell(self.position);
        state_at(world, [x, y, z]).block() != Block::HONEY_BLOCK
            && (1..=4).all(|up| {
                let state = state_at(world, [x, y + up, z]);
                let water = state.fluid().name().ends_with("water");
                state.air() || water
            })
    }

    /// `snapToSurface`: the cell over the surface under the spot behind the target, or else
    /// over that above it, ten blocks at most.
    fn landing(&mut self, world: &impl BlockView, target: Follower) -> Option<[i32; 3]> {
        let from = self.behind(target);
        let met = |to: f64| {
            let end = [from[0], from[1] + to, from[2]];
            let (_, along) = clip_collider(world, from, end)?;
            Some([from[0], from[1] + to * along, from[2]])
        };
        let [x, y, z] = cell(met(-10.0).or_else(|| met(10.0))?);
        // `isBlockDangerous` of what lies under the cell leapt to.
        let under = state_at(world, [x, y, z]);
        let block = under.block();
        let hurts = matches!(
            block,
            Block::WITHER_ROSE | Block::SWEET_BERRY_BUSH | Block::CACTUS | Block::POWDER_SNOW
        );
        (!burns(under) && !hurts).then_some([x, y + 1, z])
    }

    fn sees_spot(&self, world: &impl BlockView, at: [f64; 3]) -> bool {
        let farthest = self.follow_range().max(50.0);
        squared(self.position, at) <= farthest * farthest
            && clip_colliders(world, self.position, at).is_none()
    }

    /// The rest of the leap: the take-off once it has inhaled, then the landing.
    pub(super) fn go_on_leaping<V: BlockView>(&mut self, seen: &Seen<V>) {
        let Some(until) = self.breeze.until else {
            return;
        };
        let afloat = seen.fluids.0 > 0.0;
        if !afloat {
            self.breeze.from_water = false;
        }
        if self.ticks > until || !self.breeze.rest.gone() {
            return self.end_leap();
        }
        match self.breeze.pose {
            Some(Pose::Inhaling) if self.breeze.inhaling.gone() => self.take_off(afloat),
            Some(Pose::LongJumping) => {
                if self.on_ground || afloat && !self.breeze.from_water {
                    self.land();
                }
            }
            _ => {}
        }
    }

    fn take_off(&mut self, afloat: bool) {
        let [x, y, z] = self.breeze.spot;
        let to = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
        let mut angles = ANGLES;
        for last in (1..angles.len()).rev() {
            let bound = i32::try_from(last + 1).unwrap_or(1);
            let drawn = self.ai.random.next_int_bounded(bound);
            angles.swap(last, usize::try_from(drawn).unwrap_or(0));
        }
        let most = SPEED_PER_BLOCK * self.follow_range() as f32;
        let found = angles
            .iter()
            .find_map(|&angle| leap_velocity(self.position, to, angle, most));
        let Some(mut velocity) = found else {
            return self.end_leap();
        };
        if let Some(boost) = self.effects.get(MobEffect::JUMP_BOOST) {
            let length = velocity.iter().map(|v| v * v).sum::<f64>().sqrt();
            let power = f64::from(0.1_f32 * (f32::from(boost.amplifier) + 1.0));
            velocity[1] += velocity[1] / length * power;
        }
        self.breeze.from_water = afloat;
        self.noise(SoundEvent::ENTITY_BREEZE_JUMP, 1.0, 1.0);
        self.breeze.pose = Some(Pose::LongJumping);
        self.velocity = velocity;
    }

    fn land(&mut self) {
        self.noise(SoundEvent::ENTITY_BREEZE_LAND, 1.0, 1.0);
        let hurt = self.hurt_within(HURT);
        self.breeze.rest.set(if hurt { REST_HURT } else { REST });
        self.breeze.eager.set(EAGER_AFTER_LEAP);
        self.end_leap();
    }

    fn end_leap(&mut self) {
        self.breeze.until = None;
        self.breeze.pose = None;
        self.breeze.inhaling = Left::default();
    }
}

#[cfg(test)]
mod tests;
