//! What a piglin does (`PiglinAi`): it idles about, and admires the gold it is handed before
//! it throws something back (`ADMIRE_ITEM`).

use super::super::goals::{Seen, squared};
use super::{Activity, Aim, Ask, Behaviour as Frame, Kind, Mob, Sense, one_of};
use crate::collision::{BlockView, Collider};
use crate::experience_orb::Follower;
use blazerod_data::SoundEvent;
use blazerod_nbt::{Compound, Tag};

const SPEED: f64 = 0.6;
/// The ticks between two looks for one without gold.
pub(super) const SCAN: u32 = 20;
/// How long an anger lasts.
pub(crate) const ANGER: u32 = 600;
/// How far a player is looked at.
const LOOKS: f64 = 8.0;

#[derive(Debug, Clone, Copy)]
pub(in super::super) enum Behaviour {
    /// `StopHoldingItemIfNoLongerAdmiring`.
    StopAdmiring,
    /// `SetEntityLookTarget` a player.
    LookAtPlayer,
    /// `RandomStroll.stroll`.
    Stroll,
    /// `SetWalkTargetFromLookTarget`.
    Approach,
    /// A brute's `StrollToPoi` and `StrollAroundPoi` of its home.
    StrollHome,
    StrollByHome,
}

const fn of(behaviour: Behaviour) -> Frame {
    Frame::Piglin(behaviour)
}

const LOOK: Frame = one_of(&[
    (of(Behaviour::LookAtPlayer), 1),
    (Frame::DoNothing(30, 60), 1),
]);

const MOVE: Frame = one_of(&[
    (of(Behaviour::Stroll), 2),
    (of(Behaviour::Approach), 2),
    (Frame::DoNothing(30, 60), 1),
]);

/// A brute keeps by its home.
const GUARD: Frame = one_of(&[
    (of(Behaviour::Stroll), 2),
    (of(Behaviour::StrollHome), 2),
    (of(Behaviour::StrollByHome), 2),
    (Frame::DoNothing(30, 60), 1),
]);

const BRUTE: Kind = Kind {
    sensors: &[(Sense::Bare, SCAN)],
    behaviours: &[
        (0, Activity::Core, Frame::InteractWithDoor),
        (0, Activity::Core, Frame::LookAtTarget),
        (1, Activity::Core, Frame::MoveToTarget(150, 250)),
        (10, Activity::Idle, LOOK),
        (10, Activity::Idle, GUARD),
    ],
};

const KIND: Kind = Kind {
    sensors: &[(Sense::Bare, SCAN)],
    behaviours: &[
        (0, Activity::Core, Frame::InteractWithDoor),
        (0, Activity::Core, Frame::LookAtTarget),
        (0, Activity::Core, of(Behaviour::StopAdmiring)),
        (1, Activity::Core, Frame::MoveToTarget(150, 250)),
        (10, Activity::Idle, LOOK),
        (10, Activity::Idle, MOVE),
    ],
};

impl Mob {
    pub(in super::super) fn tick_piglin<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
    ) {
        let kind = if self.brute() { &BRUTE } else { &KIND };
        self.sense(kind, seen);
        // `StopBeingAngryIfTargetDead`, the game rule being what it is by default.
        let dead = |uuid| {
            seen.players
                .iter()
                .any(|one| one.uuid == uuid && !one.alive)
        };
        if self.brain.angry_at.get().is_some_and(dead) {
            self.brain.angry_at.erase();
        }
        let foe = self.foe(seen);
        let activity = match foe {
            _ if self.brain.admiring.is_set() => Activity::Admire,
            Some(_) => Activity::Fight,
            None => Activity::Idle,
        };
        if activity != self.brain.activity {
            self.turn_to(activity);
        }
        self.hunt.target = foe.filter(|_| activity == Activity::Fight);
        self.hunt.aggressive = activity == Activity::Fight;
        self.behave(kind, seen, collider);
        // `MeleeAttack` and the way to the target.
        if activity == Activity::Fight {
            self.attack(seen, collider, 1.0, true);
        }
    }

    /// `findNearestValidAttackTarget`, of players: who it is angry at, else the nearest without
    /// gold. A child attacks nobody.
    fn foe<V: BlockView>(&self, seen: &Seen<V>) -> Option<i32> {
        if self.baby() {
            return None;
        }
        let fair = |id: i32| {
            seen.players
                .iter()
                .any(|one| one.id == id && one.attackable)
        };
        let hated = self.brain.angry_at.get().and_then(|uuid| {
            let mut players = seen.players.iter();
            players.find(|one| one.uuid == uuid).map(|one| one.id)
        });
        let angry = hated.filter(|&id| fair(id));
        angry.or_else(|| self.brain.bare.get().filter(|&id| fair(id)))
    }

    /// The way it was on is left, and it is heard to change (`updateActivity`).
    fn turn_to(&mut self, activity: Activity) {
        self.brain.activity = activity;
        self.halt();
        let sound = match activity {
            Activity::Fight if self.brute() => SoundEvent::ENTITY_PIGLIN_BRUTE_ANGRY,
            Activity::Fight => SoundEvent::ENTITY_PIGLIN_ANGRY,
            Activity::Admire => SoundEvent::ENTITY_PIGLIN_ADMIRING_ITEM,
            _ => return,
        };
        let pitch = self.voice_pitch();
        self.noise(sound, self.volume(), pitch);
    }

    /// `PiglinSpecificSensor`: the nearest player it sees, within its follow range, who may be
    /// hurt and wears no gold.
    pub(super) fn look_for_bare<V: BlockView>(&mut self, seen: &Seen<V>) {
        let far = self.follow_range();
        let from = self.position;
        let mut bare: Vec<_> = seen
            .players
            .iter()
            .filter(|one| one.attackable && (self.brute() || !one.gilded))
            .map(|one| (squared(from, one.position), one))
            // `isEntityAttackable`: sneaking and invisibility bring one nearer before it is
            // noticed, neither once it is the target.
            .filter(|&(away, one)| {
                let share = if self.hunt.target == Some(one.id) {
                    1.0
                } else {
                    one.visibility
                };
                let within = (far * share).max(2.0);
                away <= within * within
            })
            .collect();
        bare.sort_by(|a, b| a.0.total_cmp(&b.0));
        match bare.into_iter().find(|one| self.sees(one.1, seen)) {
            Some((_, player)) => self.brain.bare.set(player.id),
            None => self.brain.bare.erase(),
        }
    }

    /// `angerNearbyPiglins`, of one of those near: one which has nothing else to do turns
    /// against `one`, if that is someone to attack and near enough.
    pub(crate) fn takes_offence(&mut self, one: &Follower) {
        if self.brain.activity != Activity::Idle || !one.attackable {
            return;
        }
        let within = (self.follow_range() * one.visibility).max(2.0);
        if squared(self.position, one.position) <= within * within {
            self.anger_at(one.uuid);
        }
    }

    /// `setAngerTarget`.
    pub(crate) fn anger_at(&mut self, uuid: u128) {
        self.brain.angry_at.set_for(uuid, ANGER);
    }

    pub(super) fn piglin_start<V: BlockView>(
        &mut self,
        behaviour: Behaviour,
        seen: &Seen<V>,
    ) -> bool {
        let walking = self.brain.walk_target.is_set();
        match behaviour {
            Behaviour::StopAdmiring => {
                // Anything else stays in its hand, and a child keeps what it has.
                let done = !self.brain.admiring.is_set() && !self.baby() && self.holds_currency();
                if done && !self.brain.asks.contains(&Ask::Barter) {
                    self.brain.asks.push(Ask::Barter);
                }
                done
            }
            Behaviour::LookAtPlayer => {
                let near = seen
                    .players
                    .iter()
                    .find(|one| one.alive && squared(self.position, one.position) <= LOOKS * LOOKS);
                if let Some(player) = near {
                    self.brain.look_target.set(Aim::Body(player.id));
                }
                near.is_some()
            }
            Behaviour::Stroll => {
                if !walking && let Some(at) = self.random_spot(seen, [10, 7], true) {
                    self.walk_at(Aim::Spot(at), SPEED, 0);
                }
                !walking
            }
            // To its home from within 100 blocks, no sooner than four seconds after.
            Behaviour::StrollHome => self.stroll_home(100.0, 80, 2),
            Behaviour::StrollByHome => {
                let near = self.home_within(5.0).is_some();
                if near && self.brain.strolls_by.is_none_or(|from| self.ticks > from) {
                    if let Some(at) = self.random_spot(seen, [8, 6], true) {
                        self.walk_at(Aim::Spot(at), SPEED, 1);
                    }
                    self.brain.strolls_by = Some(self.ticks + 180);
                }
                near
            }
            Behaviour::Approach => {
                let aim = self.brain.look_target.get().filter(|_| !walking);
                aim.map(|aim| self.walk_at(aim, SPEED, 3)).is_some()
            }
        }
    }

    fn home_within(&self, far: f64) -> Option<[f64; 3]> {
        // A home of another dimension is none to walk to.
        let home = self
            .brain
            .home
            .filter(|_| self.brain.home_in == self.dimension);
        let [x, y, z] = home?.map(f64::from);
        let at = [x + 0.5, y, z + 0.5];
        (squared(self.position, [at[0], y + 0.5, at[2]]) < far * far).then_some(at)
    }

    fn stroll_home(&mut self, within: f64, every: u32, close: i32) -> bool {
        let Some(at) = self.home_within(within) else {
            return false;
        };
        if self.brain.strolls_to.is_none_or(|from| self.ticks > from) {
            self.walk_at(Aim::Spot(at), SPEED, close);
            self.brain.strolls_to = Some(self.ticks + every);
        }
        true
    }

    /// `holdInOffhand` and `admireGoldItem`: it stands and admires what it was given.
    pub(crate) fn admire(&mut self, ticks: u32) {
        self.brain.admiring.set_for((), ticks);
        self.halt();
    }

    /// `holdInOffHand`: what it takes it drops for certain when it dies
    /// (`setGuaranteedDrop`).
    pub(crate) fn hold_gold(&mut self, one: Compound) {
        self.set_offhand(Some(one));
        let mut chances = Compound::new();
        if let Some(Tag::Compound(all)) = self.tag("drop_chances") {
            for (slot, chance) in all.iter() {
                if slot.as_bytes() != b"offhand" {
                    chances.insert(slot.clone(), chance.clone());
                }
            }
        }
        chances.insert("offhand", Tag::Float(2.0));
        self.set_tag("drop_chances", Tag::Compound(chances));
    }

    /// What of its other hand it leaves for certain, taken from it.
    pub(crate) fn drop_offhand(&mut self) -> Option<Tag> {
        let Some(Tag::Compound(chances)) = self.tag("drop_chances") else {
            return None;
        };
        if !matches!(chances.get("offhand"), Some(&Tag::Float(chance)) if chance > 1.0) {
            return None;
        }
        let Some(Tag::Compound(worn)) = self.tag("equipment") else {
            return None;
        };
        let held = worn.get("offhand")?.clone();
        self.set_offhand(None);
        Some(held)
    }

    /// Sends it to what it has in sight on the ground.
    pub(crate) fn seek(&mut self, at: [f64; 3]) {
        self.walk_at(Aim::Spot(at), 1.0, 0);
    }

    pub(crate) fn admiring(&self) -> bool {
        self.brain.admiring.is_set()
    }

    /// Whether gold on the ground may catch its eye.
    pub(crate) fn may_seek(&self) -> bool {
        !self.brain.admiring_disabled.is_set() && !self.brain.walk_off.is_set()
    }

    /// `DISABLE_WALK_TO_ADMIRE_ITEM`.
    pub(crate) fn give_up_walking(&mut self, ticks: u32) {
        self.brain.walk_off.set_for((), ticks);
    }

    /// `canAdmire`, what is held aside.
    pub(crate) fn may_admire(&self) -> bool {
        !self.baby()
            && !self.brain.admiring.is_set()
            && !self.brain.admiring_disabled.is_set()
            && !self.holds_in_offhand()
    }

    /// `wasHurtBy`: it admires no longer, and after a player not again for a while.
    pub(crate) fn stop_admiring(&mut self, by_player: bool, for_ticks: u32) {
        self.brain.admiring.erase();
        if by_player {
            self.brain.admiring_disabled.set_for((), for_ticks);
        }
    }
}
