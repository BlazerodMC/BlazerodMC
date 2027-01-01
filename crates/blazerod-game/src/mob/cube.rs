//! A creature which is a cube of some size and goes by hopping (`AbstractCubeMob`): its size,
//! what its goals ask of its legs, and what a tick has to be shown. [`crate::game`] does the
//! rest.

use blazerod_data::{EntityType, MobEffect};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::control::wrap;
use super::goals::Seen;
use crate::collision::BlockView;
use crate::effect::Instance;
use crate::experience_orb::Follower;

/// The most a size can be.
const MOST: i32 = 127;
/// The askings, one every other tick, after which it tires of chasing.
const PATIENCE: u16 = 150;
/// How far a look at the target turns in a tick.
const TURN: f32 = 10.0;

/// What a tick has to be shown or done by the game, in order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum CubeNews {
    /// It left the ground, with the pitch of the sound of it.
    Jumped(f32),
    /// It came down, with the pitch of the sound of it.
    Landed(f32),
    /// It is against this player.
    Touches(i32),
}

/// The entries of the file of a creature which those it becomes have too.
const PASSED_ON: [&str; 10] = [
    "AbsorptionAmount",
    "CustomName",
    "CustomNameVisible",
    "data",
    "Invulnerable",
    "NoAI",
    "NoGravity",
    "PortalCooldown",
    "Silent",
    "Tags",
];

/// What a creature hands to each of those it splits into (`ConversionType.convertCommon`).
pub(crate) struct PassedOn {
    entries: Vec<(&'static str, Tag)>,
    effects: Vec<(MobEffect, Instance)>,
    persistent: bool,
    no_ai: bool,
    no_gravity: bool,
    left_handed: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Cube {
    /// 1 and up for a cube, 0 for any other creature.
    size: u8,
    /// Where its next hop goes, and how fast if one is asked for.
    heading: f32,
    pace: Option<f64>,
    hurried: bool,
    wait: i32,
    patience: u16,
    /// The way drawn while nothing is chased, and the askings left before another.
    chosen: f32,
    next: i32,
    pub(crate) was_on_ground: bool,
    pub(crate) news: Vec<CubeNews>,
}

impl Mob {
    /// Whether it is a cube at all.
    pub(crate) fn cube_size(&self) -> Option<u8> {
        (self.cube.size > 0).then_some(self.cube.size)
    }

    /// Whether it is one of the smallest cubes.
    pub(crate) fn tiny(&self) -> bool {
        self.cube.size == 1
    }

    /// Whether it is a magma cube.
    pub(crate) fn magma(&self) -> bool {
        self.species.kind == EntityType::MAGMA_CUBE
    }

    /// `jumpFromGround` and `jumpInLiquid` of a magma cube: the speed upwards it leaves with,
    /// from the ground or from lava.
    pub(super) fn magma_leap(&self, ground: f64, in_lava: bool) -> f64 {
        let size = f32::from(self.cube.size);
        if in_lava {
            f64::from(0.22_f32 + size * 0.05)
        } else {
            ground + f64::from(size * 0.1)
        }
    }

    /// `setSize`, at the full health of that size.
    pub(crate) fn set_size(&mut self, size: i32) {
        let kind = self.species.kind;
        if kind != EntityType::SLIME && kind != EntityType::MAGMA_CUBE {
            return;
        }
        let size = size.clamp(1, MOST);
        self.cube.size = size as u8;
        self.set_base("minecraft:max_health", f64::from(size * size));
        let speed = 0.2_f32 + 0.1_f32 * size as f32;
        self.set_base("minecraft:movement_speed", f64::from(speed));
        self.set_base("minecraft:attack_damage", f64::from(size));
        if kind == EntityType::MAGMA_CUBE {
            self.set_base("minecraft:armor", f64::from(size * 3));
        }
        self.refit();
        self.health = self.max_health();
    }

    pub(crate) fn passed_on(&self) -> PassedOn {
        let held = |&key: &&'static str| Some((key, self.tag(key)?.clone()));
        let effects = self.effects.iter();
        PassedOn {
            entries: PASSED_ON.iter().filter_map(held).collect(),
            effects: effects.map(|(effect, one)| (effect, one.clone())).collect(),
            persistent: self.persistent,
            no_ai: self.no_ai,
            no_gravity: self.no_gravity,
            left_handed: self.left_handed,
        }
    }

    /// Takes what was passed on, once its size is set, and is in full health with it.
    pub(crate) fn take_over(&mut self, passed: &PassedOn) {
        for (key, value) in &passed.entries {
            self.set_tag(key, value.clone());
        }
        (self.persistent, self.no_ai) = (passed.persistent, passed.no_ai);
        (self.no_gravity, self.left_handed) = (passed.no_gravity, passed.left_handed);
        for (effect, one) in &passed.effects {
            self.add_effect(*effect, one.clone());
        }
        self.health = self.max_health();
    }

    /// The pitch of what it says as it hops.
    fn hop_pitch(&mut self) -> f32 {
        let base = if self.tiny() { 1.4 } else { 0.8 };
        let random = &mut self.ai.random;
        ((random.next_float() - random.next_float()) * 0.2 + 1.0) * base
    }

    /// `CubeMobMoveControl.tick`.
    pub(super) fn hop(&mut self) {
        let turn = wrap(self.cube.heading - self.yaw).clamp(-90.0, 90.0);
        self.yaw = (self.yaw + turn).rem_euclid(360.0);
        self.head_yaw = self.yaw;
        self.control.body_yaw = self.yaw;
        let Some(pace) = self.cube.pace.take() else {
            self.walk.forward = 0.0;
            return;
        };
        let speed = (pace * self.movement_speed()) as f32;
        (self.walk.speed, self.walk.forward, self.walk.side) = (speed, speed, 0.0);
        if !self.on_ground {
            return;
        }
        let waited = self.cube.wait <= 0;
        self.cube.wait -= 1;
        if waited {
            self.cube.wait = self.ai.random.next_int_bounded(20) + 10;
            if self.magma() {
                self.cube.wait *= 4;
            }
            if self.cube.hurried {
                self.cube.wait /= 3;
            }
            self.control.jump = true;
            let pitch = self.hop_pitch();
            self.cube.news.push(CubeNews::Jumped(pitch));
        } else {
            (self.walk.speed, self.walk.forward) = (0.0, 0.0);
        }
    }

    pub(super) fn hops_at(&mut self, pace: f64) {
        self.cube.pace = Some(pace);
    }

    pub(super) fn starts_chase(&mut self) {
        self.cube.patience = PATIENCE;
    }

    /// Whether it has not tired of the chase yet.
    pub(super) fn goes_on_chasing(&mut self) -> bool {
        self.cube.patience = self.cube.patience.saturating_sub(1);
        self.cube.patience > 0
    }

    /// `CubeMobAttackGoal.tick`: it turns to its target and hops that way.
    pub(super) fn chase<V: BlockView>(&mut self, seen: &Seen<V>) {
        let Some(player) = self.target_of(seen) else {
            return;
        };
        let [x, y, z] = self.position;
        let [dx, dy, dz] = [
            player.position[0] - x,
            player.position[1] + player.eye_height - (y + self.eye_height()),
            player.position[2] - z,
        ];
        let degrees = |radians: f64| (radians * 180.0 / std::f64::consts::PI) as f32;
        let yaw = degrees(blazerod_worldgen::mth::atan2(dz, dx)) - 90.0;
        let level = (dx * dx + dz * dz).sqrt();
        let pitch = -degrees(blazerod_worldgen::mth::atan2(dy, level));
        self.yaw += wrap(yaw - self.yaw).clamp(-TURN, TURN);
        self.pitch += wrap(pitch - self.pitch).clamp(-TURN, TURN);
        (self.cube.heading, self.cube.hurried) =
            (self.yaw, (!self.tiny() || self.magma()) && !self.no_ai);
    }

    /// `CubeMobRandomDirectionGoal.tick`.
    pub(super) fn drift(&mut self) {
        self.cube.next -= 1;
        if self.cube.next <= 0 {
            // Counted in askings, one every other tick.
            self.cube.next = (40 + self.ai.random.next_int_bounded(60) + 1) / 2;
            self.cube.chosen = self.ai.random.next_int_bounded(360) as f32;
        }
        (self.cube.heading, self.cube.hurried) = (self.cube.chosen, false);
    }

    /// What `AbstractCubeMob.tick` adds once it has moved: the squash of a landing, and whom
    /// it is against.
    pub(super) fn squash<V: BlockView>(&mut self, seen: &Seen<V>) {
        if self.on_ground && !self.cube.was_on_ground {
            // The particles are the client's, but their draws are made here too.
            let size = self.dimensions()[0] * 2.0;
            let mut drawn = 0;
            while (drawn as f32) < size * 16.0 {
                self.ai.random.next_float();
                self.ai.random.next_float();
                drawn += 1;
            }
            let random = &mut self.ai.random;
            let pitch = ((random.next_float() - random.next_float()) * 0.2 + 1.0) / 0.8;
            self.cube.news.push(CubeNews::Landed(pitch));
        }
        self.cube.was_on_ground = self.on_ground;
        // Even the smallest magma cube burns by its blow (`canDealDamage`).
        if (self.tiny() && !self.magma()) || self.no_ai || self.dead() {
            return;
        }
        let touched = |player: &&Follower| {
            player.attackable && self.within_reach(player) && self.sees(player, seen)
        };
        let found: Vec<_> = seen.players.iter().filter(touched).map(|p| p.id).collect();
        let found = found.into_iter().map(CubeNews::Touches);
        self.cube.news.extend(found);
    }
}
