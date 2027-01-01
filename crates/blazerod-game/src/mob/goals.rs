//! What a creature decides to do: `GoalSelector` and the goals of a species. A goal holds its
//! controls until it stops or one of a lower priority number takes them.

use std::f64::consts::TAU;

use blazerod_data::MobEffect;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::Mob;
use super::family::Kin;
use crate::block::light_now;
use crate::collision::{BlockView, Collider};
use crate::experience_orb::Follower;
use crate::inventory::item_tagged;
use crate::raycast::clip_colliders;

/// `Goal.Flag`.
const MOVE: u8 = 1;
const LOOK: u8 = 2;
const JUMP: u8 = 4;
/// The attribute `tempt_range` of an animal.
const TEMPT_RANGE: f64 = 10.0;
/// `getMaxHeadYRot() + 20`.
const TEMPT_TURN: f32 = 95.0;
/// `reducedTickDelay(100)`.
const CALM: u8 = 50;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Goal {
    /// `FloatGoal`.
    Float,
    /// `RangedAttackGoal` of the centre head of a wither.
    WitherShoot,
    /// `PanicGoal`, with its speed.
    Panic(f64),
    /// `ZombieAttackGoal`, a `MeleeAttackGoal`, with its speed.
    Attack(f64),
    /// `EndermanFreezeWhenLookedAt`.
    Freeze,
    /// `SwellGoal`.
    Swell,
    /// `RangedBowAttackGoal`, with its speed.
    Bow(f64),
    /// `RangedAttackGoal`: a witch and its potions, with its speed.
    Throw(f64),
    /// The `MeleeAttackGoal` of a spider, with its speed: it goes on without seeing the target,
    /// and loses interest in the light.
    Bite(f64),
    /// `LeapAtTargetGoal`, with its speed upwards.
    Leap(f64),
    /// `BreedGoal`, with its speed.
    Breed(f64),
    /// `TemptGoal`, with its speed.
    Tempt(f64),
    /// `FollowParentGoal`, with its speed.
    FollowParent(f64),
    /// `WaterAvoidingRandomStrollGoal`, with its speed.
    Stroll(f64),
    /// `LookAtPlayerGoal`, with its distance.
    LookAtPlayer(f64),
    /// `RandomLookAroundGoal`.
    LookAround,
    /// `EatBlockGoal`.
    EatGrass,
    /// A drowned's: to the water by day, then ashore or up by night, with its speed.
    ToWater(f64),
    ToBeach(f64),
    SwimUp(f64),
    /// `Blaze.BlazeAttackGoal`.
    Blaze,
    /// `Shulker.ShulkerPeekGoal`.
    Peek,
    /// `StriderGoToLavaGoal`, with its speed.
    ToLava(f64),
    /// `SilverfishWakeUpFriendsGoal`.
    CallFriends,
    /// `SilverfishMergeWithStoneGoal`, a `RandomStrollGoal`, with its speed.
    Hide(f64),
    /// What a cube does: afloat, after its target, a way drawn, and hopping on.
    CubeFloat,
    CubeAttack,
    CubeTurn,
    CubeHop,
    /// What a ghast does: a place drawn to float to, facing its way, and its fireballs.
    Drift,
    FaceWay,
    Fireball,
}

impl Goal {
    fn controls(self) -> u8 {
        match self {
            Self::Float => JUMP,
            Self::Freeze => JUMP | MOVE,
            Self::Swell | Self::Hide(_) | Self::ToWater(_) => MOVE,
            Self::ToBeach(_) | Self::ToLava(_) => MOVE | JUMP,
            // `DrownedSwimUpGoal` holds no control.
            Self::SwimUp(_) => 0,
            Self::CallFriends => 0,
            Self::Leap(_) => JUMP | MOVE,
            Self::Panic(_) | Self::Stroll(_) => MOVE,
            Self::LookAtPlayer(_) => LOOK,
            Self::Attack(_)
            | Self::Bite(_)
            | Self::Bow(_)
            | Self::Throw(_)
            | Self::Breed(_)
            | Self::Blaze
            | Self::WitherShoot
            | Self::Tempt(_)
            | Self::LookAround => MOVE | LOOK,
            Self::EatGrass => MOVE | LOOK | JUMP,
            Self::CubeFloat | Self::CubeHop => JUMP | MOVE,
            Self::CubeAttack | Self::CubeTurn => LOOK,
            Self::Drift => MOVE,
            Self::FaceWay => LOOK,
            // They hold no control.
            Self::Fireball | Self::Peek => 0,
            Self::FollowParent(_) => 0,
        }
    }

    /// `requiresUpdateEveryTick`.
    fn every_tick(self) -> bool {
        !matches!(
            self,
            Self::LookAtPlayer(_)
                | Self::Freeze
                | Self::Panic(_)
                | Self::Leap(_)
                | Self::Breed(_)
                | Self::Tempt(_)
                | Self::FollowParent(_)
                | Self::Stroll(_)
                | Self::ToWater(_)
                | Self::SwimUp(_)
                | Self::CallFriends
                | Self::Hide(_)
                | Self::EatGrass
                | Self::CubeTurn
                | Self::CubeHop
                | Self::Drift
        )
    }
}

/// The state of the goals of one creature.
#[derive(Debug, Clone)]
pub(crate) struct Ai {
    pub(crate) random: LegacyRandom,
    /// A bit for each goal of the species which runs.
    pub(super) running: u16,
    /// The ticks of its goals left in the bite of grass it takes.
    pub(super) bite: u8,
    /// The player looked at.
    pub(super) look_at: Option<i32>,
    /// The ticks left of the goal which looks.
    pub(super) look_time: i32,
    /// Where `LookAround` looks, from the creature.
    toward: [f64; 2],
    /// The player followed, and the times `Tempt` is still asked before it looks again.
    pub(super) tempter: Option<i32>,
    calm: u8,
    /// The partner courted or the parent followed, the askings of the courtship so far, and
    /// those left before a new way to the parent.
    pub(super) mate: Option<i32>,
    pub(super) courting: u8,
    pub(super) way_in: u8,
    /// Where `Panic` or `Stroll` goes.
    pub(super) spot: [f64; 3],
}

impl Ai {
    pub(crate) fn new(seed: i64) -> Self {
        Self {
            random: LegacyRandom::new(seed),
            running: 0,
            bite: 0,
            look_at: None,
            look_time: 0,
            toward: [0.0; 2],
            spot: [0.0; 3],
            tempter: None,
            calm: 0,
            mate: None,
            courting: 0,
            way_in: 0,
        }
    }
}

/// What the goals see of the world.
pub(crate) struct Seen<'a, V: BlockView> {
    pub(crate) world: &'a V,
    pub(crate) players: &'a [Follower],
    /// The creatures of another kind it minds: a zombie's villagers, a villager's zombies.
    pub(crate) others: &'a [Follower],
    /// Those of its species, if it looks for any.
    pub(crate) kin: &'a [Kin],
    /// How high water and lava stand above the feet.
    pub(crate) fluids: (f64, f64),
    pub(crate) min_y: i32,
}

/// `getVisibilityPercent`: from how far of `range` a player is noticed, less if discreet.
fn seen_from(player: &Follower, range: f64) -> f64 {
    range * if player.crouching { 0.8 } else { 1.0 }
}

pub(super) fn squared(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

impl Mob {
    pub(super) fn runs(&self, at: usize) -> bool {
        self.ai.running & (1 << at) != 0
    }

    /// `serverAiStep`: every other tick all the goals are asked, else those running which need
    /// every tick go on.
    pub(super) fn tick_goals<V: BlockView>(&mut self, seen: &Seen<V>, collider: &mut Collider) {
        let goals = self.species.goals;
        let odd = !(i64::from(self.ticks) + i64::from(self.id))
            .unsigned_abs()
            .is_multiple_of(2);
        let only_running = odd && self.ticks > 1;
        if !only_running {
            if self.hunts() {
                self.choose_target(seen);
            }
            for (at, &(_, goal)) in goals.iter().enumerate() {
                if self.runs(at) && !self.goes_on(goal, seen) {
                    self.stop(at);
                }
            }
            for (at, &(priority, goal)) in goals.iter().enumerate() {
                let holds = |mob: &Self, other: usize| {
                    mob.runs(other) && goals[other].1.controls() & goal.controls() != 0
                };
                // Every control wanted must be free, or held by one of a higher number.
                let held =
                    (0..goals.len()).any(|other| holds(self, other) && priority >= goals[other].0);
                if self.runs(at) || held || !self.may_start(goal, seen) {
                    continue;
                }
                for other in 0..goals.len() {
                    if holds(self, other) {
                        self.stop(other);
                    }
                }
                self.ai.running |= 1 << at;
                self.start(goal, seen, collider);
            }
        }
        for (at, &(_, goal)) in goals.iter().enumerate() {
            if self.runs(at) && (!only_running || goal.every_tick()) {
                self.act(goal, seen, collider);
            }
        }
    }

    /// `LeapAtTargetGoal.start`: towards `at`, keeping a fifth of the speed it had.
    fn leap(&mut self, at: [f64; 3], up: f64) {
        let [mut x, mut z] = [at[0] - self.position[0], at[2] - self.position[2]];
        let square = x * x + z * z;
        if square > 1.0e-7 {
            let [vx, _, vz] = self.velocity;
            let by = f64::from(0.4_f32) / square.sqrt();
            (x, z) = (x * by + vx * 0.2, z * by + vz * 0.2);
        }
        self.velocity = [x, up, z];
    }

    /// `getLightLevelDependentMagicValue` of a half or more at its eyes: a light of 12.
    pub(super) fn in_light<V: BlockView>(&self, seen: &Seen<V>) -> bool {
        let [x, y, z] = self.position;
        let eyes = [x, y + self.eye_height(), z].map(|c| c.floor() as i32);
        light_now(seen.world, eyes, self.darken) >= 12
    }

    /// `isFluidDeepEnoughToSwim` in water, or in lava.
    fn swims(&self, (water, lava): (f64, f64)) -> bool {
        water > self.shallow() || lava > 0.0
    }

    fn may_start<V: BlockView>(&mut self, goal: Goal, seen: &Seen<V>) -> bool {
        match goal {
            // Nobody to look at, one asking in twenty (`reducedTickDelay(40)`).
            Goal::Peek => {
                self.target_of(seen).is_none() && self.ai.random.next_int_bounded(20) == 0
            }
            Goal::Float => self.swims(seen.fluids),
            Goal::Swell => self.swells(seen),
            Goal::Freeze => self.enderman.watched && self.target_of(seen).is_some(),
            // Not asked again for a second.
            Goal::Attack(_) | Goal::Bite(_) => {
                let ticks = self.ticks;
                if (self.hunt.asked).is_some_and(|at| ticks.wrapping_sub(at) < 20) {
                    return false;
                }
                self.hunt.asked = Some(ticks);
                let target = self.target_of(seen);
                target.is_some_and(|target| self.dares(&target, seen))
            }
            Goal::Bow(_) => self.holds_bow() && self.target_of(seen).is_some(),
            Goal::Throw(_) => self.target_of(seen).is_some(),
            Goal::Panic(_) => {
                let spot = self.escape(seen);
                self.ai.spot = spot.unwrap_or(self.ai.spot);
                spot.is_some()
            }
            // Two to four blocks away, one chance in three (`reducedTickDelay(5)`).
            Goal::Leap(_) => {
                self.target_of(seen).is_some_and(|player| {
                    (4.0..=16.0).contains(&squared(self.position, player.position))
                }) && self.on_ground
                    && self.ai.random.next_int_bounded(3) == 0
            }
            Goal::Breed(_) => self.finds_partner(seen),
            Goal::Tempt(_) => self.tempted(seen),
            Goal::FollowParent(_) => self.finds_parent(seen),
            // A chance in 60 each time it is asked (`reducedTickDelay(120)`).
            Goal::Stroll(_) => {
                // A breeze strolls only while it wants nobody.
                if self.is_breeze() && self.hunt.target.is_some() {
                    return false;
                }
                // A strider strolls twice as often (`RandomStrollGoal` with 60).
                let one_in = if self.is_strider() { 30 } else { 60 };
                if self.idle >= 100 || self.ai.random.next_int_bounded(one_in) != 0 {
                    return false;
                }
                let spot = self.wander(seen);
                self.ai.spot = spot.unwrap_or(self.ai.spot);
                spot.is_some()
            }
            Goal::LookAtPlayer(distance) => {
                if self.ai.random.next_float() >= 0.02 {
                    return false;
                }
                self.ai.look_at = self.nearest(distance, seen);
                self.ai.look_at.is_some()
            }
            Goal::LookAround => self.ai.random.next_float() < 0.02,
            Goal::EatGrass => self.may_graze(seen),
            Goal::CallFriends => self.looks_for_friends(),
            Goal::ToWater(_) => self.looks_for_water(seen),
            Goal::ToBeach(_) => self.looks_for_bank(seen),
            Goal::SwimUp(_) => self.may_swim_up(),
            Goal::Blaze => self.target_of(seen).is_some(),
            Goal::Drift => self.wants_to_drift(),
            Goal::FaceWay => true,
            Goal::Fireball | Goal::WitherShoot => self.target_of(seen).is_some(),
            Goal::ToLava(_) => self.looks_for_lava(seen),
            Goal::Hide(_) => self.may_hide(seen),
            Goal::CubeFloat => seen.fluids.0 > 0.0 || seen.fluids.1 > 0.0,
            Goal::CubeAttack => self.target_of(seen).is_some(),
            Goal::CubeTurn => {
                let held = self.on_ground || seen.fluids.0 > 0.0 || seen.fluids.1 > 0.0;
                let floats = self.effects.get(MobEffect::LEVITATION).is_some();
                self.hunt.target.is_none() && (held || floats)
            }
            Goal::CubeHop => true,
        }
    }

    /// `getNearestPlayer`: within `distance` of the feet and seen from the eyes, the one closest
    /// to the eyes.
    fn nearest<V: BlockView>(&self, distance: f64, seen: &Seen<V>) -> Option<i32> {
        let [x, y, z] = self.position;
        let eyes = [x, y + self.eye_height(), z];
        let near = |player: &Follower| {
            let far = seen_from(player, distance);
            squared(self.position, player.position) <= far * far
        };
        let visible = |player: &Follower| {
            let [x, y, z] = player.position;
            let theirs = [x, y + player.eye_height, z];
            clip_colliders(seen.world, eyes, theirs).is_none()
        };
        seen.players
            .iter()
            .filter(|player| player.alive)
            .filter(|player| near(player))
            .filter(|player| visible(player))
            .map(|player| (squared(eyes, player.position), player))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, player)| player.id)
    }

    fn looked_at<V: BlockView>(&self, seen: &Seen<V>) -> Option<Follower> {
        let id = self.ai.look_at?;
        seen.players
            .iter()
            .copied()
            .find(|player| player.id == id && player.alive)
    }

    pub(super) fn goes_on<V: BlockView>(&mut self, goal: Goal, seen: &Seen<V>) -> bool {
        match goal {
            Goal::Peek => self.target_of(seen).is_none() && self.shell.time > 0,
            Goal::Float => self.swims(seen.fluids),
            Goal::Swell => self.swells(seen),
            Goal::Freeze => self.enderman.watched && self.target_of(seen).is_some(),
            // Asked anew, the nearest one with food at each asking.
            Goal::Tempt(_) => self.tempted(seen),
            Goal::Breed(_) => self.goes_on_courting(seen),
            Goal::FollowParent(_) => self.goes_on_following(seen),
            Goal::LookAtPlayer(distance) => self.looked_at(seen).is_some_and(|player| {
                squared(self.position, player.position) <= distance * distance
                    && self.ai.look_time > 0
            }),
            Goal::Panic(_) | Goal::Stroll(_) | Goal::ToWater(_) => !self.walk.done(),
            Goal::ToBeach(_) => self.goes_on_to_bank(seen),
            Goal::SwimUp(_) => self.goes_on_up(),
            Goal::ToLava(_) => self.goes_on_to_lava(seen),
            // Until its way is walked: it does not follow what it no longer sees.
            Goal::Attack(_) => {
                let target = self.target_of(seen);
                !self.walk.done() && target.is_some_and(|target| self.dares(&target, seen))
            }
            Goal::Bow(_) => {
                self.holds_bow() && (self.target_of(seen).is_some() || !self.walk.done())
            }
            Goal::Throw(_) => self.target_of(seen).is_some() || !self.walk.done(),
            Goal::Bite(_) => {
                if self.in_light(seen) && self.ai.random.next_int_bounded(100) == 0 {
                    // `HurtByTargetGoal` gives back at once the one who hurt it: the blows
                    // alone stop, for the second which the goal, asked again while there is no
                    // target yet, now waits.
                    self.hunt.asked = Some(self.ticks);
                    if !self.hunt.avenging {
                        self.forget();
                    }
                    return false;
                }
                self.target_of(seen).is_some()
            }
            Goal::Leap(_) => !self.on_ground,
            Goal::LookAround => self.ai.look_time >= 0,
            Goal::EatGrass => self.ai.bite > 0,
            Goal::CallFriends => self.looks_for_friends(),
            Goal::Hide(_) => self.strolls_still(),
            Goal::Blaze => self.target_of(seen).is_some(),
            Goal::CubeAttack => self.target_of(seen).is_some() && self.goes_on_chasing(),
            Goal::CubeFloat | Goal::CubeTurn | Goal::CubeHop => self.may_start(goal, seen),
            Goal::Drift => false,
            Goal::FaceWay => true,
            Goal::Fireball | Goal::WitherShoot => self.target_of(seen).is_some(),
        }
    }

    fn start<V: BlockView>(&mut self, goal: Goal, seen: &Seen<V>, collider: &mut Collider) {
        if let Goal::ToBeach(modifier) = goal {
            self.start_to_bank(seen, collider, modifier);
            return;
        }
        if goal == Goal::Peek {
            self.start_peek();
            return;
        }
        if let Goal::ToLava(modifier) = goal {
            self.start_to_lava(seen, collider, modifier);
            return;
        }
        if let Goal::SwimUp(_) = goal {
            self.set_searching(true);
            return;
        }
        if let Goal::Panic(modifier) | Goal::Stroll(modifier) | Goal::ToWater(modifier) = goal {
            self.walk_to(seen, collider, self.ai.spot, modifier);
            return;
        }
        if let Goal::Hide(modifier) = goal {
            if !self.hide() {
                self.walk_to(seen, collider, self.ai.spot, modifier);
            }
            return;
        }
        if let Goal::Leap(up) = goal {
            if let Some(player) = self.target_of(seen) {
                self.leap(player.position, up);
            }
            return;
        }
        if let Goal::Attack(modifier) | Goal::Bite(modifier) = goal {
            if let Some(player) = self.target_of(seen) {
                self.walk_to(seen, collider, player.position, modifier);
            }
            (self.hunt.recalc, self.hunt.cooldown, self.hunt.raising) = (0, 0, 0);
            self.hunt.pathed = None;
            // A zombie's first tick takes it back until its arms have been up a while.
            self.hunt.aggressive = true;
            return;
        }
        if goal == Goal::Swell || goal == Goal::Freeze {
            self.walk.stop();
            return;
        }
        if matches!(goal, Goal::EatGrass) {
            self.start_grazing();
        }
        if goal == Goal::Blaze {
            self.starts_volley();
            return;
        }
        if goal == Goal::Drift {
            self.drift_off(seen);
            return;
        }
        if goal == Goal::Fireball {
            self.starts_charge();
            return;
        }
        if matches!(goal, Goal::Bow(_)) {
            self.hunt.aggressive = true;
            return;
        }
        if goal == Goal::CubeAttack {
            self.starts_chase();
        }
        let random = &mut self.ai.random;
        match goal {
            Goal::CubeFloat | Goal::CubeAttack | Goal::CubeTurn | Goal::CubeHop => {}
            Goal::Float
            | Goal::Swell
            | Goal::Freeze
            | Goal::Panic(_)
            | Goal::Attack(_)
            | Goal::Bite(_)
            | Goal::Leap(_)
            | Goal::Bow(_)
            | Goal::Throw(_)
            | Goal::Breed(_)
            | Goal::Tempt(_)
            | Goal::Stroll(_)
            | Goal::ToWater(_)
            | Goal::ToBeach(_)
            | Goal::SwimUp(_)
            | Goal::ToLava(_)
            | Goal::CallFriends
            | Goal::Blaze
            | Goal::Drift
            | Goal::Peek
            | Goal::FaceWay
            | Goal::Fireball
            | Goal::WitherShoot
            | Goal::Hide(_)
            | Goal::EatGrass => {}
            Goal::FollowParent(_) => self.ai.way_in = 0,
            // Counted every other tick (`adjustedTickDelay`).
            Goal::LookAtPlayer(_) => {
                self.ai.look_time = (40 + random.next_int_bounded(40) + 1) / 2;
            }
            Goal::LookAround => {
                let turn = TAU * random.next_double();
                self.ai.toward = [turn.cos(), turn.sin()];
                self.ai.look_time = 20 + random.next_int_bounded(20);
            }
        }
    }

    fn stop(&mut self, at: usize) {
        let goal = self.species.goals[at].1;
        if goal == Goal::Peek && self.hunt.target.is_none() {
            self.set_peek(0);
        }
        if matches!(
            goal,
            Goal::Panic(_)
                | Goal::Attack(_)
                | Goal::Bite(_)
                | Goal::Tempt(_)
                | Goal::Stroll(_)
                | Goal::Hide(_)
                | Goal::ToWater(_)
                | Goal::ToBeach(_)
                | Goal::ToLava(_)
        ) {
            self.walk.stop();
        }
        if matches!(goal, Goal::SwimUp(_)) {
            self.set_searching(false);
        }
        if matches!(goal, Goal::EatGrass) {
            self.ai.bite = 0;
        }
        if goal == Goal::Blaze {
            self.ends_volley();
        }
        if goal == Goal::WitherShoot {
            self.centre_head_rests();
        }
        if goal == Goal::Fireball {
            self.ends_charge();
        }
        if matches!(goal, Goal::Attack(_) | Goal::Bite(_)) {
            self.hunt.aggressive = false;
        }
        if matches!(goal, Goal::Bow(_)) {
            self.lower_bow();
        }
        if matches!(goal, Goal::Throw(_)) {
            self.lower_potion();
        }
        if matches!(goal, Goal::Tempt(_)) {
            self.ai.tempter = None;
            self.ai.calm = CALM;
        }
        if matches!(goal, Goal::Breed(_) | Goal::FollowParent(_)) {
            (self.ai.mate, self.ai.courting) = (None, 0);
        }
        self.ai.running &= !(1 << at);
    }

    /// `TemptGoal.canUse`: not for a while after it stopped, then the nearest player with its
    /// food in a hand.
    fn tempted<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        if self.ai.calm > 0 {
            self.ai.calm -= 1;
            return false;
        }
        let (food, lure) = (self.species.food, self.species.lure);
        let tempting =
            |item| food.is_some_and(|food| item_tagged(item, food)) || lure == Some(item);
        let near = |player: &&Follower| {
            let far = seen_from(player, TEMPT_RANGE);
            squared(self.position, player.position) <= far * far
        };
        self.ai.tempter = seen
            .players
            .iter()
            .filter(|player| player.alive)
            .filter(near)
            .filter(|player| player.hands.iter().any(|&item| tempting(item)))
            .map(|player| (squared(self.position, player.position), player.id))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id);
        self.ai.tempter.is_some()
    }

    fn act<V: BlockView>(&mut self, goal: Goal, seen: &Seen<V>, collider: &mut Collider) {
        match goal {
            Goal::Panic(_) | Goal::Stroll(_) | Goal::Hide(_) | Goal::Leap(_) | Goal::ToWater(_) => {
            }
            Goal::ToBeach(modifier) => self.go_on_to_bank(seen, collider, modifier),
            Goal::SwimUp(modifier) => self.go_on_up(seen, collider, modifier),
            Goal::ToLava(modifier) => self.go_on_to_lava(seen, collider, modifier),
            Goal::CallFriends => self.go_on_looking(),
            Goal::Blaze => self.fight(seen),
            Goal::Drift => {}
            Goal::FaceWay => self.face_way(seen),
            Goal::Fireball => self.charge(seen),
            Goal::WitherShoot => self.centre_head(seen),
            Goal::EatGrass => self.go_on_grazing(),
            Goal::CubeFloat => {
                if self.ai.random.next_float() < 0.8 {
                    self.control.jump = true;
                }
                self.hops_at(1.2);
            }
            Goal::CubeAttack => self.chase(seen),
            Goal::CubeTurn => self.drift(),
            Goal::CubeHop => self.hops_at(1.0),
            Goal::Attack(modifier) => self.attack(seen, collider, modifier, false),
            Goal::Bite(modifier) => self.attack(seen, collider, modifier, true),
            Goal::Bow(modifier) => self.shoot_at_target(seen, collider, modifier),
            Goal::Throw(modifier) => self.throw_at_target(seen, collider, modifier),
            Goal::Swell => self.swell(seen),
            Goal::Freeze => {
                if let Some(player) = self.target_of(seen) {
                    let [x, y, z] = player.position;
                    self.control.look_at([x, y + player.eye_height, z]);
                }
            }
            Goal::Breed(modifier) => self.court(seen, collider, modifier),
            Goal::FollowParent(modifier) => self.follow_parent(seen, collider, modifier),
            Goal::Tempt(modifier) => {
                let tempter = self.ai.tempter;
                let player = seen.players.iter().find(|one| Some(one.id) == tempter);
                let Some(&player) = player else {
                    return;
                };
                let [x, y, z] = player.position;
                self.control
                    .look_at_by([x, y + player.eye_height, z], TEMPT_TURN);
                if squared(self.position, player.position) < 2.5 * 2.5 {
                    self.walk.stop();
                } else {
                    self.walk_to(seen, collider, player.position, modifier);
                }
            }
            Goal::Peek => self.shell.time -= 1,
            Goal::Float => {
                if self.ai.random.next_float() < 0.8 {
                    self.control.jump = true;
                }
            }
            Goal::LookAtPlayer(_) => {
                if let Some(player) = self.looked_at(seen) {
                    let [x, y, z] = player.position;
                    self.control.look_at([x, y + player.eye_height, z]);
                    self.ai.look_time -= 1;
                }
            }
            Goal::LookAround => {
                self.ai.look_time -= 1;
                let [x, y, z] = self.position;
                let [dx, dz] = self.ai.toward;
                let at = [x + dx, y + self.eye_height(), z + dz];
                self.control.look_at(at);
            }
        }
    }
}

#[cfg(test)]
mod tests;
