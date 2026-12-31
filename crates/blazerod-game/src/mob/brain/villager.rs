//! What a villager senses and does (`VillagerGoalPackages`): idle and panic so far.

use super::super::goals::{Seen, squared};
use super::{Activity, Aim, Behaviour as Frame, Kind, Mob, Sense, clip, one_of};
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

pub(super) const KIND: Kind = Kind {
    sensors: &[(Sense::Hostiles, SCAN), (Sense::HurtBy, SCAN)],
    behaviours: &[
        (0, Activity::Core, Frame::InteractWithDoor),
        (0, Activity::Core, Frame::LookAtTarget),
        (0, Activity::Core, of(Behaviour::Frighten)),
        (0, Activity::Panic, of(Behaviour::CalmDown)),
        (1, Activity::Core, Frame::MoveToTarget),
        (1, Activity::Panic, of(Behaviour::Flee)),
        (2, Activity::Idle, IDLE),
        (5, Activity::Idle, LOOK),
        (5, Activity::Panic, GLANCE),
    ],
};

impl Mob {
    pub(in super::super) fn tick_brain<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
    ) {
        self.sense(&KIND, seen);
        if self.tag("sleeping_pos").is_some() {
            // Saved asleep, it stays so until something frightens it (`WakeUp`).
            if !self.scared() {
                return;
            }
            self.remove_tag("sleeping_pos");
        }
        self.behave(&KIND, seen, collider);
    }

    fn scared(&self) -> bool {
        self.brain.hurt.is_set() || self.brain.hostile.is_set()
    }

    pub(super) fn read<V: BlockView>(&mut self, sense: Sense, seen: &Seen<V>) {
        match sense {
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
                self.brain.activity = Activity::Idle;
                self.brain.hurt_by.erase();
                self.brain.walk_target.erase();
                self.brain.look_target.erase();
                true
            }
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
