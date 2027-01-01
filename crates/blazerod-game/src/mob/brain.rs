//! The frame of the brain (`Brain`): memories, senses read at their interval, and behaviours
//! which start, run and stop, each in an activity and at a priority. What a kind senses and does
//! is its [`Kind`]; the villager's is in [`villager`].

use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::goals::{Seen, squared};
use crate::body::cell;
use crate::collision::{BlockView, Collider};

mod bed;
mod doors;
mod piglin;
mod site;

pub(crate) use bed::Ask;
mod villager;

/// How near a customer is followed from, how near it walks up to it, and how fast.
const FOLLOWED_WITHIN: f64 = 4.0;
const FOLLOW_CLOSE: i32 = 2;
const FOLLOW_SPEED: f64 = 0.5;

/// The most a `RunOne` chooses from: vanilla's villagers have ten at most.
const CHOICES: usize = 16;
const LOOK_TURN: f32 = 45.0;

/// Something remembered, for good or for a time (`MemorySlot`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Memory<T> {
    value: Option<T>,
    /// The ticks it still lasts, if not for good.
    left: Option<u32>,
}

impl<T> Default for Memory<T> {
    fn default() -> Self {
        Self {
            value: None,
            left: None,
        }
    }
}

impl<T: Copy> Memory<T> {
    pub(crate) fn get(&self) -> Option<T> {
        self.value
    }

    pub(crate) fn is_set(&self) -> bool {
        self.value.is_some()
    }

    pub(crate) fn set(&mut self, value: T) {
        (self.value, self.left) = (Some(value), None);
    }

    /// `setMemoryWithExpiry`.
    pub(crate) fn set_for(&mut self, value: T, ticks: u32) {
        (self.value, self.left) = (Some(value), Some(ticks));
    }

    /// The ticks it has left, for one which is kept for a time.
    pub(crate) fn left(&self) -> Option<u32> {
        self.left
    }

    pub(crate) fn erase(&mut self) {
        (self.value, self.left) = (None, None);
    }

    /// A tick of its time.
    fn forget(&mut self) {
        match self.left {
            Some(0) => self.erase(),
            Some(left) => self.left = Some(left - 1),
            None => {}
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Activity {
    /// Always active, beside one of the others.
    Core,
    #[default]
    Idle,
    Panic,
    Rest,
    /// A child's.
    Play,
    /// Needs a job site.
    Work,
    /// Needs a meeting point.
    Meet,
    /// A piglin with gold in its hand.
    Admire,
    /// After somebody.
    Fight,
}

/// What it walks to or looks at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Aim {
    Spot([f64; 3]),
    /// A player or another villager, followed as it moves.
    Body(i32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WalkTarget {
    pub(crate) aim: Aim,
    pub(crate) speed: f64,
    /// The blocks from it at which it is reached.
    pub(crate) close: i32,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Brain {
    pub(crate) activity: Activity,
    pub(crate) walk_target: Memory<WalkTarget>,
    pub(crate) look_target: Memory<Aim>,
    /// A zombie seen close by (`NEAREST_HOSTILE`).
    hostile: Memory<()>,
    /// Hurt not long ago (`HURT_BY`).
    hurt: Memory<()>,
    /// Who hurt it, kept after the hit is forgotten (`HURT_BY_ENTITY`).
    pub(super) hurt_by: Memory<i32>,
    /// The ticks before each sense of the kind is read again.
    sense_in: Vec<Option<u32>>,
    /// Until which tick each behaviour of the kind runs. Both lists are made once, as long as
    /// the kind's.
    running: Vec<Option<u32>>,
    /// When the schedule was last read.
    scheduled_at: Option<u32>,
    /// Where the way being walked leads.
    led: Option<[f64; 3]>,
    /// The doors it has walked through and not yet shut (`DOORS_TO_CLOSE`).
    pub(crate) opened: Vec<[i32; 3]>,
    /// From which ticks a brute strolls to its home again, and about it.
    strolls_to: Option<u32>,
    strolls_by: Option<u32>,
    /// The gold ingot a piglin has in sight, the ticks it has been walking to it, and whether
    /// it leaves what lies about for a while.
    pub(crate) wanted: Option<i32>,
    pub(crate) reaching: u32,
    walk_off: Memory<()>,
    /// A piglin's: it admires what it holds (`ADMIRING_ITEM`), and may not for now
    /// (`ADMIRING_DISABLED`).
    admiring: Memory<()>,
    admiring_disabled: Memory<()>,
    /// Who a piglin is angry at (`ANGRY_AT`), and the nearest player without gold it sees
    /// (`NEAREST_TARGETABLE_PLAYER_NOT_WEARING_GOLD`).
    pub(crate) angry_at: Memory<u128>,
    bare: Memory<i32>,
    /// The doors for the game to open or to shut.
    pub(crate) doors: Vec<([i32; 3], bool)>,
    /// The head of the bed it has claimed (`HOME`).
    pub(crate) home: Option<[i32; 3]>,
    /// The rank in `LEVELS` of the dimension of that bed.
    pub(crate) home_in: usize,
    /// Since which tick it has had no way home (`CANT_REACH_WALK_TARGET_SINCE`).
    cant_reach: Memory<u32>,
    /// Got up not long ago (`LAST_WOKEN`).
    woken: Memory<()>,
    /// The looks for a bed and for a job site.
    bed_seek: site::Seek,
    job_seek: site::Seek,
    /// Its job site (`JOB_SITE`), the one it has claimed and not yet taken
    /// (`POTENTIAL_JOB_SITE`), and the dimensions of both.
    pub(crate) job: Option<[i32; 3]>,
    pub(crate) job_in: usize,
    pub(crate) potential: Option<[i32; 3]>,
    pub(crate) potential_in: usize,
    /// Since which tick it has been walking to the latter.
    approached: Option<u32>,
    /// What the game is asked to do.
    pub(crate) asks: Vec<Ask>,
}

/// What a sense looks for (`Sensor`).
#[derive(Debug, Clone, Copy)]
pub(super) enum Sense {
    Hostiles,
    HurtBy,
    /// A piglin's: the nearest player in sight who wears no gold.
    Bare,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Behaviour {
    /// `LookAtTargetSink`.
    LookAtTarget,
    /// `MoveToTargetSink`, given up after so many ticks to so many.
    MoveToTarget(u32, u32),
    /// `InteractWithDoor`.
    InteractWithDoor,
    /// `LookAndFollowTradingPlayerSink`.
    FollowCustomer,
    /// `RunOne`: the first of these which starts, tried in a drawn order.
    /// Made by [`one_of`].
    RunOne(&'static [(Behaviour, u8)]),
    /// `DoNothing`, from so many ticks to so many.
    DoNothing(u32, u32),
    Villager(villager::Behaviour),
    Piglin(piglin::Behaviour),
}

/// A `RunOne` of these: too many do not compile in a constant.
const fn one_of(choices: &'static [(Behaviour, u8)]) -> Behaviour {
    assert!(choices.len() <= CHOICES);
    Behaviour::RunOne(choices)
}

/// How a behaviour which started goes on.
#[derive(Debug, Clone, Copy)]
pub(super) enum Started {
    Done,
    Until(u32),
}

/// What the creatures of one kind sense and do.
pub(super) struct Kind {
    /// Each with its interval in ticks.
    pub(super) sensors: &'static [(Sense, u32)],
    /// By priority, the least first (`addActivity`).
    pub(super) behaviours: &'static [(u8, Activity, Behaviour)],
}

impl Mob {
    /// `from` to `until` ticks from now, both ends drawn.
    fn ticks_between(&mut self, from: u32, until: u32) -> u32 {
        let bound = i32::try_from(until - from + 1).unwrap_or(1);
        let drawn = self.ai.random.next_int_bounded(bound);
        self.ticks + from + u32::try_from(drawn).unwrap_or(0)
    }

    /// Where `aim` is now, and how high its eyes are.
    fn place_of<V: BlockView>(aim: Aim, seen: &Seen<V>) -> Option<([f64; 3], f64)> {
        match aim {
            Aim::Spot(at) => Some((at, 0.0)),
            Aim::Body(id) => {
                let player = seen.players.iter().find(|one| one.id == id && one.alive);
                let player = player.map(|one| (one.position, one.eye_height));
                player.or_else(|| {
                    let one = seen.kin.iter().find(|one| one.id == id)?;
                    Some((one.position, one.eye_height))
                })
            }
        }
    }

    pub(super) fn walk_at(&mut self, aim: Aim, speed: f64, close: i32) {
        self.brain.walk_target.set(WalkTarget { aim, speed, close });
    }

    /// What it remembers ages, then the senses whose time has come are read.
    fn sense<V: BlockView>(&mut self, kind: &Kind, seen: &Seen<V>) {
        self.brain.walk_target.forget();
        self.brain.look_target.forget();
        self.brain.hostile.forget();
        self.brain.hurt.forget();
        self.brain.hurt_by.forget();
        self.brain.woken.forget();
        self.brain.admiring.forget();
        self.brain.walk_off.forget();
        self.brain.admiring_disabled.forget();
        self.brain.angry_at.forget();
        self.brain.sense_in.resize(kind.sensors.len(), None);
        for (i, &(sense, every)) in kind.sensors.iter().enumerate() {
            let left = match self.brain.sense_in[i] {
                Some(left) => left,
                None => {
                    let bound = i32::try_from(every).unwrap_or(1);
                    u32::try_from(self.ai.random.next_int_bounded(bound)).unwrap_or(0) + 1
                }
            };
            if left > 1 {
                self.brain.sense_in[i] = Some(left - 1);
                continue;
            }
            self.brain.sense_in[i] = Some(every);
            match sense {
                Sense::Bare => self.look_for_bare(seen),
                other => self.read(other, seen),
            }
        }
    }

    /// `Brain.tick` after the senses: what is not running starts if it can, by priority, then
    /// what runs goes on or stops.
    fn behave<V: BlockView>(&mut self, kind: &Kind, seen: &Seen<V>, collider: &mut Collider) {
        self.brain.running.resize(kind.behaviours.len(), None);
        for (slot, &(_, activity, behaviour)) in kind.behaviours.iter().enumerate() {
            // Read for each, as one of them may change it.
            let active = activity == Activity::Core || activity == self.brain.activity;
            if active && self.brain.running[slot].is_none() {
                let started = self.try_start(behaviour, seen, collider);
                if let Some(Started::Until(until)) = started {
                    self.brain.running[slot] = Some(until);
                }
            }
        }
        for (slot, &(_, _, behaviour)) in kind.behaviours.iter().enumerate() {
            let Some(until) = self.brain.running[slot] else {
                continue;
            };
            if self.ticks <= until && self.keeps(behaviour, seen) {
                self.go_on(behaviour, seen, collider);
            } else {
                self.brain.running[slot] = None;
                self.stop_behaviour(behaviour);
            }
        }
    }

    /// `tryStart`; `None` if it cannot.
    fn try_start<V: BlockView>(
        &mut self,
        behaviour: Behaviour,
        seen: &Seen<V>,
        collider: &mut Collider,
    ) -> Option<Started> {
        match behaviour {
            Behaviour::LookAtTarget => {
                self.brain.look_target.get()?;
                Some(Started::Until(self.ticks_between(45, 90)))
            }
            // Only while no way is being walked (`PATH` absent): one of these runs at a time.
            Behaviour::MoveToTarget(from, until) => (self.brain.led.is_none()
                && self.set_out(seen, collider))
            .then(|| Started::Until(self.ticks_between(from, until))),
            Behaviour::FollowCustomer => {
                self.customer_to_follow(seen)?;
                self.follow_customer(seen);
                Some(Started::Until(u32::MAX))
            }
            Behaviour::InteractWithDoor => {
                self.brain.led?;
                self.mind_doors(seen);
                Some(Started::Done)
            }
            Behaviour::RunOne(choices) => {
                for choice in self.shuffled(choices).into_iter().flatten() {
                    if let Some(started) = self.try_start(choice, seen, collider) {
                        return Some(started);
                    }
                }
                Some(Started::Done)
            }
            Behaviour::DoNothing(from, until) => {
                Some(Started::Until(self.ticks_between(from, until)))
            }
            Behaviour::Piglin(behaviour) => {
                self.piglin_start(behaviour, seen).then_some(Started::Done)
            }
            Behaviour::Villager(behaviour) => self
                .villager_start(behaviour, seen, collider)
                .then_some(Started::Done),
        }
    }

    /// `ShufflingList`: the choices in the order they are tried in, the heavier ones likelier
    /// first.
    fn shuffled(&mut self, choices: &[(Behaviour, u8)]) -> [Option<Behaviour>; CHOICES] {
        debug_assert!(choices.len() <= CHOICES, "choices would be dropped");
        let mut keyed = [(f64::INFINITY, None); CHOICES];
        for (key, &(choice, weight)) in keyed.iter_mut().zip(choices) {
            let drawn = f64::from(self.ai.random.next_float());
            *key = (-drawn.powf(1.0 / f64::from(weight)), Some(choice));
        }
        keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
        keyed.map(|(_, choice)| choice)
    }

    /// `canStillUse`, its time aside.
    fn keeps<V: BlockView>(&self, behaviour: Behaviour, seen: &Seen<V>) -> bool {
        match behaviour {
            // One no longer in sight is dropped.
            Behaviour::LookAtTarget => self.brain.look_target.get().is_some_and(|aim| {
                let [x, y, z] = self.position;
                let eyes = [x, y + self.eye_height(), z];
                Self::place_of(aim, seen).is_some_and(|([x, y, z], height)| {
                    matches!(aim, Aim::Spot(_)) || clip(seen, eyes, [x, y + height, z])
                })
            }),
            Behaviour::MoveToTarget(..) => self.brain.walk_target.get().is_some_and(|target| {
                let at = Self::place_of(target.aim, seen);
                !self.walk.done() && at.is_some_and(|(at, _)| !self.reached(at, target.close))
            }),
            Behaviour::FollowCustomer => self.customer_to_follow(seen).is_some(),
            _ => true,
        }
    }

    fn go_on<V: BlockView>(
        &mut self,
        behaviour: Behaviour,
        seen: &Seen<V>,
        collider: &mut Collider,
    ) {
        match behaviour {
            Behaviour::FollowCustomer => self.follow_customer(seen),
            Behaviour::LookAtTarget => {
                let aim = self.brain.look_target.get();
                if let Some(([x, y, z], eyes)) = aim.and_then(|aim| Self::place_of(aim, seen)) {
                    self.control.look_at_by([x, y + eyes, z], LOOK_TURN);
                }
            }
            // The way is taken again when the target has moved.
            Behaviour::MoveToTarget(..) => {
                let Some(target) = self.brain.walk_target.get() else {
                    return;
                };
                let Some((at, _)) = Self::place_of(target.aim, seen) else {
                    return;
                };
                if self.brain.led.is_some_and(|led| squared(led, at) <= 4.0) {
                    return;
                }
                if self.walk_to(seen, collider, at, target.speed) {
                    self.brain.led = Some(at);
                } else {
                    self.brain.walk_target.erase();
                }
            }
            _ => {}
        }
    }

    fn stop_behaviour(&mut self, behaviour: Behaviour) {
        match behaviour {
            Behaviour::LookAtTarget => self.brain.look_target.erase(),
            Behaviour::FollowCustomer => {
                self.brain.walk_target.erase();
                self.brain.look_target.erase();
            }
            Behaviour::MoveToTarget(..) => {
                self.walk.stop();
                self.brain.walk_target.erase();
                self.brain.led = None;
            }
            _ => {}
        }
    }

    /// The one who trades with it, while near, and neither hurt just now nor in water.
    fn customer_to_follow<V: BlockView>(&self, seen: &Seen<V>) -> Option<i32> {
        let id = self
            .customer
            .filter(|_| self.hurt_time == 0 && seen.fluids.0 <= 0.0)?;
        let player = seen.players.iter().find(|one| one.id == id && one.alive)?;
        (squared(self.position, player.position) <= FOLLOWED_WITHIN * FOLLOWED_WITHIN).then_some(id)
    }

    fn follow_customer<V: BlockView>(&mut self, seen: &Seen<V>) {
        if let Some(id) = self.customer_to_follow(seen) {
            self.walk_at(Aim::Body(id), FOLLOW_SPEED, FOLLOW_CLOSE);
            self.brain.look_target.set(Aim::Body(id));
        }
    }

    fn reached(&self, at: [f64; 3], close: i32) -> bool {
        let [a, b] = [cell(self.position), cell(at)];
        (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>() <= close
    }

    /// Whether it took a way to the walk target; one reached or with no way is given up.
    fn set_out<V: BlockView>(&mut self, seen: &Seen<V>, collider: &mut Collider) -> bool {
        let Some(target) = self.brain.walk_target.get() else {
            return false;
        };
        let at = Self::place_of(target.aim, seen)
            .map(|(at, _)| at)
            .filter(|&at| !self.reached(at, target.close));
        let walked = at.filter(|&at| self.walk_to(seen, collider, at, target.speed));
        // `CANT_REACH_WALK_TARGET_SINCE`: from the first way which does not lead there.
        if walked.is_some_and(|at| self.walk.ends_near(cell(at), target.close)) {
            self.brain.cant_reach.erase();
        } else if at.is_some() && !self.brain.cant_reach.is_set() {
            self.brain.cant_reach.set(self.ticks);
        }
        let Some(at) = walked else {
            self.brain.walk_target.erase();
            return false;
        };
        self.brain.led = Some(at);
        true
    }
}

/// Whether nothing stands between the two.
fn clip<V: BlockView>(seen: &Seen<V>, from: [f64; 3], to: [f64; 3]) -> bool {
    crate::raycast::clip_colliders(seen.world, from, to).is_none()
}

#[cfg(test)]
impl Mob {
    pub(crate) fn resting(&self) -> bool {
        self.brain.activity == Activity::Rest
    }

    pub(crate) fn playing(&self) -> bool {
        self.brain.activity == Activity::Play
    }

    pub(crate) fn in_panic(&self) -> bool {
        self.brain.activity == Activity::Panic
    }
}

#[cfg(test)]
mod tests;
