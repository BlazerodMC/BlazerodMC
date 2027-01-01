//! What a villager senses and does (`VillagerGoalPackages`): idle, panic, rest, and the play of children so far.

use super::super::goals::{Seen, squared};
use super::{Activity, Aim, Behaviour as Frame, Kind, Mob, Sense, clip, one_of};
use blazerod_worldgen::random::RandomSource;

use crate::block::Direction;
use crate::body::{cell, state_at};
use crate::collision::{BlockView, Collider};

/// The ticks between two readings of a sense.
pub(super) const SCAN: u32 = 20;
/// How far a villager or a player is looked at or walked up to.
const NEAR: f64 = 8.0;
/// How near the one who hurt it still frightens it (`VillagerCalmDown`).
const CALM_WITHIN: f64 = 6.0;
/// The speeds of walking about and of running away.
const STROLL: f64 = 0.5;
const PANIC: f64 = 0.75;
/// The ticks between two readings of the schedule.
const RESCHEDULED: u32 = 20;

/// The `villager_schedule` timeline: from which tick of the day each activity lasts, the last
/// one through midnight.
const GROWN: [(i64, Activity); 5] = [
    (10, Activity::Idle),
    (2000, Activity::Work),
    (9000, Activity::Meet),
    (11_000, Activity::Idle),
    (12_000, Activity::Rest),
];
const CHILD: [(i64, Activity); 5] = [
    (10, Activity::Idle),
    (3000, Activity::Play),
    (6000, Activity::Idle),
    (10_000, Activity::Play),
    (12_000, Activity::Rest),
];

/// What the schedule asks for at `time`.
pub(super) fn scheduled(baby: bool, time: i64) -> Activity {
    let day = time.rem_euclid(24_000);
    let table = if baby { &CHILD } else { &GROWN };
    let past = table.iter().rev().find(|&&(from, _)| from <= day);
    past.unwrap_or(&table[4]).1
}

#[derive(Debug, Clone, Copy)]
pub(in super::super) enum Behaviour {
    /// `VillagerPanicTrigger`.
    Frighten,
    /// `VillagerCalmDown`.
    CalmDown,
    /// `SetWalkTargetAwayFrom` the hostile or who hurt it.
    Flee,
    /// `InteractWith` a villager.
    Visit,
    /// `VillageBoundRandomStroll`.
    Stroll,
    /// `SetWalkTargetFromLookTarget`.
    Approach,
    /// `SetEntityLookTarget`.
    LookAtVillager,
    LookAtPlayer,
    /// `UpdateActivityFromSchedule`.
    Schedule,
    /// `InsideBrownianWalk`.
    Shelter,
    /// `AcquirePoi` of a home.
    ClaimBed,
    WalkHome,
    CheckHome,
    SleepInBed,
    /// `AcquirePoi` of a job site, `GoToPotentialJobSite`, `AssignProfessionFromJobSite`,
    /// `ResetProfession` and `ValidateNearbyPoi`.
    ClaimJob,
    ApproachJob,
    TakeJob,
    LoseJob,
    CheckJob,
}

const fn of(behaviour: Behaviour) -> Frame {
    Frame::Villager(behaviour)
}

const IDLE: Frame = one_of(&[
    (of(Behaviour::Visit), 2),
    (of(Behaviour::Stroll), 1),
    (of(Behaviour::Approach), 1),
    (Frame::DoNothing(30, 60), 1),
]);

/// `getFullLookBehavior`, of what there is to look at.
const LOOK: Frame = one_of(&[
    (of(Behaviour::LookAtVillager), 2),
    (of(Behaviour::LookAtPlayer), 2),
    (Frame::DoNothing(30, 60), 2),
]);

/// `getMinimalLookBehavior`.
const GLANCE: Frame = one_of(&[
    (of(Behaviour::LookAtVillager), 2),
    (of(Behaviour::LookAtPlayer), 2),
    (Frame::DoNothing(30, 60), 8),
]);

/// What one without a bed does at night.
const REST: Frame = one_of(&[(of(Behaviour::Shelter), 4), (Frame::DoNothing(20, 40), 2)]);

/// A child's games, of which there is no other child to chase yet.
const PLAY: Frame = one_of(&[
    (of(Behaviour::Visit), 2),
    (of(Behaviour::Stroll), 1),
    (of(Behaviour::Approach), 1),
    (Frame::DoNothing(20, 40), 2),
]);

pub(super) const KIND: Kind = Kind {
    sensors: &[(Sense::Hostiles, SCAN), (Sense::HurtBy, SCAN)],
    behaviours: &[
        (0, Activity::Core, Frame::InteractWithDoor),
        (0, Activity::Core, Frame::LookAtTarget),
        (0, Activity::Core, of(Behaviour::Frighten)),
        (0, Activity::Core, of(Behaviour::CheckJob)),
        (0, Activity::Panic, of(Behaviour::CalmDown)),
        (0, Activity::Play, Frame::MoveToTarget(80, 120)),
        (1, Activity::Core, Frame::MoveToTarget(150, 250)),
        (1, Activity::Panic, of(Behaviour::Flee)),
        (2, Activity::Idle, IDLE),
        (2, Activity::Rest, of(Behaviour::WalkHome)),
        (3, Activity::Core, Frame::FollowCustomer),
        (3, Activity::Rest, of(Behaviour::CheckHome)),
        (3, Activity::Rest, of(Behaviour::SleepInBed)),
        (5, Activity::Idle, LOOK),
        (5, Activity::Panic, GLANCE),
        (5, Activity::Rest, REST),
        (5, Activity::Rest, GLANCE),
        (5, Activity::Play, LOOK),
        (5, Activity::Play, PLAY),
        (6, Activity::Core, of(Behaviour::ClaimJob)),
        (7, Activity::Core, of(Behaviour::ApproachJob)),
        (10, Activity::Core, of(Behaviour::ClaimBed)),
        (10, Activity::Core, of(Behaviour::TakeJob)),
        (10, Activity::Core, of(Behaviour::LoseJob)),
        (99, Activity::Core, of(Behaviour::Schedule)),
    ],
};

impl Mob {
    pub(in super::super) fn tick_brain<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
    ) {
        self.sense(&KIND, seen);
        // Its first hour is read before anything starts.
        if self.brain.scheduled_at.is_none() {
            self.update_schedule();
        }
        if self.asleep.is_some() {
            self.update_schedule();
            let rested = self.brain.activity == Activity::Rest && !self.scared();
            self.keep_asleep(seen, rested);
        }
        self.behave(&KIND, seen, collider);
    }

    /// `updateActivityFromSchedule`: no sooner than a second after the last time. Work and
    /// the meeting need what nobody has yet, so that idle stands for them.
    fn update_schedule(&mut self) {
        let last = self.brain.scheduled_at;
        if last.is_some_and(|last| self.ticks - last <= RESCHEDULED) {
            return;
        }
        self.brain.scheduled_at = Some(self.ticks);
        self.brain.activity = match scheduled(self.baby(), self.day_time) {
            Activity::Work | Activity::Meet => Activity::Idle,
            other => other,
        };
    }

    /// `InsideBrownianWalk`: under a roof, to a roofed floor next to it.
    fn shelter<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        let here = cell(self.position);
        if self.brain.walk_target.is_set() || seen.world.sees_sky(here) {
            return false;
        }
        let mut around: [i32; 27] = std::array::from_fn(|i| i as i32);
        for last in (1..around.len()).rev() {
            let drawn = self.ai.random.next_int_bounded(last as i32 + 1);
            around.swap(last, usize::try_from(drawn).unwrap_or(0));
        }
        let top = 1 << (Direction::Up as u32 * 3);
        let floor = around.into_iter().find_map(|i| {
            let by = [i % 3, i / 9, i / 3 % 3];
            let at: [i32; 3] = std::array::from_fn(|axis| here[axis] + by[axis] - 1);
            let state = state_at(seen.world, at);
            let stands = seen.world.sturdy_faces(at, state) & top != 0;
            (stands && !seen.world.sees_sky(at)).then_some(at)
        });
        if let Some([x, y, z]) = floor {
            let at = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
            self.walk_at(Aim::Spot(at), STROLL, 0);
        }
        true
    }

    fn scared(&self) -> bool {
        self.brain.hurt.is_set() || self.brain.hostile.is_set()
    }

    pub(super) fn read<V: BlockView>(&mut self, sense: Sense, seen: &Seen<V>) {
        match sense {
            // No villager looks for gold.
            Sense::Bare => {}
            Sense::Hostiles => {
                let close = seen.others.iter().any(|one| {
                    squared(self.position, one.position) <= NEAR * NEAR && self.sees(one, seen)
                });
                if close {
                    self.brain.hostile.set(());
                } else {
                    self.brain.hostile.erase();
                }
            }
            Sense::HurtBy => {
                if self.fear == 0 {
                    self.brain.hurt.erase();
                    return;
                }
                self.brain.hurt.set(());
                if let Some(by) = self.attacker() {
                    self.brain.hurt_by.set(by);
                }
            }
        }
    }

    /// Where the one who hurt it is, if still about (`HurtBySensor` forgets the dead and gone).
    pub(in super::super) fn attacker_at<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
    ) -> Option<[f64; 3]> {
        let id = self.brain.hurt_by.get()?;
        let mut all = seen.players.iter().chain(seen.others);
        let found = all.find(|one| one.id == id && one.alive);
        if found.is_none() {
            self.brain.hurt_by.erase();
        }
        found.map(|one| one.position)
    }

    /// The nearest of these within reach of the eyes and of the senses.
    pub(super) fn nearest_of<V: BlockView>(
        &self,
        seen: &Seen<V>,
        among: impl Iterator<Item = (i32, [f64; 3], f64)>,
    ) -> Option<i32> {
        let [x, y, z] = self.position;
        let eyes = [x, y + self.eye_height(), z];
        // A ray only to one nearer than the best seen so far.
        let mut best = None;
        let mut nearest = NEAR * NEAR;
        for (id, at @ [x, y, z], height) in among {
            let far = squared(self.position, at);
            if far <= nearest && clip(seen, eyes, [x, y + height, z]) {
                (best, nearest) = (Some(id), far);
            }
        }
        best
    }

    fn nearest_villager<V: BlockView>(&self, seen: &Seen<V>) -> Option<i32> {
        let kin = seen.kin.iter();
        self.nearest_of(seen, kin.map(|one| (one.id, one.position, one.eye_height)))
    }

    /// Whether it could.
    pub(super) fn villager_start<V: BlockView>(
        &mut self,
        behaviour: Behaviour,
        seen: &Seen<V>,
        collider: &mut Collider,
    ) -> bool {
        let walking = self.brain.walk_target.is_set();
        match behaviour {
            Behaviour::Frighten => {
                if !self.scared() || self.brain.activity == Activity::Panic {
                    return false;
                }
                self.brain.activity = Activity::Panic;
                self.brain.walk_target.erase();
                self.brain.look_target.erase();
                true
            }
            Behaviour::CalmDown => {
                if self.scared() {
                    return false;
                }
                // Not while the one who hurt it stands near, however long ago the hit.
                let at = self.attacker_at(seen);
                let near = |at| squared(self.position, at) <= CALM_WITHIN * CALM_WITHIN;
                if at.is_some_and(near) {
                    return false;
                }
                self.brain.hurt_by.erase();
                self.update_schedule();
                if self.brain.activity == Activity::Panic {
                    return false;
                }
                self.brain.walk_target.erase();
                self.brain.look_target.erase();
                true
            }
            Behaviour::Schedule => {
                if self.brain.activity == Activity::Panic {
                    return false;
                }
                self.update_schedule();
                true
            }
            Behaviour::Shelter => self.brain.home.is_none() && self.shelter(seen),
            Behaviour::ClaimBed => {
                self.claim_bed(seen, collider);
                true
            }
            Behaviour::WalkHome => self.walk_home(STROLL),
            Behaviour::CheckHome => self.check_home(seen),
            Behaviour::SleepInBed => self.lie_in_bed(seen),
            Behaviour::ClaimJob => {
                self.claim_job(seen, collider);
                true
            }
            Behaviour::ApproachJob => self.approach_job(),
            Behaviour::TakeJob => self.take_job(seen),
            Behaviour::LoseJob => self.lose_job(),
            Behaviour::CheckJob => self.check_job(seen),
            Behaviour::Flee => {
                let spot = (!walking).then(|| self.flight(seen)).flatten();
                spot.map(|at| self.walk_at(Aim::Spot(at), PANIC, 0))
                    .is_some()
            }
            Behaviour::Visit => {
                let Some(id) = self.nearest_villager(seen) else {
                    return false;
                };
                self.brain.look_target.set(Aim::Body(id));
                self.walk_at(Aim::Body(id), STROLL, 2);
                true
            }
            Behaviour::Stroll => {
                if !walking && let Some(at) = self.random_spot(seen, [10, 7], true) {
                    self.walk_at(Aim::Spot(at), STROLL, 0);
                }
                !walking
            }
            Behaviour::Approach => {
                let aim = self.brain.look_target.get().filter(|_| !walking);
                aim.map(|aim| self.walk_at(aim, STROLL, 2)).is_some()
            }
            Behaviour::LookAtVillager | Behaviour::LookAtPlayer => {
                if self.brain.look_target.is_set() {
                    return false;
                }
                let found = if matches!(behaviour, Behaviour::LookAtVillager) {
                    self.nearest_villager(seen)
                } else {
                    let players = seen.players.iter().filter(|one| one.alive);
                    let players = players.map(|one| (one.id, one.position, one.eye_height));
                    self.nearest_of(seen, players)
                };
                found
                    .map(|id| self.brain.look_target.set(Aim::Body(id)))
                    .is_some()
            }
        }
    }
}
