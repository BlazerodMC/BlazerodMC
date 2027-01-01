//! What a piglin does (`PiglinAi`): it idles about, and admires the gold it is handed before
//! it throws something back (`ADMIRE_ITEM`).

use blazerod_worldgen::random::RandomSource;

use super::super::goals::Seen;
use super::{Activity, Aim, Ask, Behaviour as Frame, Kind, Mob, one_of};
use crate::collision::{BlockView, Collider};

const SPEED: f64 = 0.6;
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

const KIND: Kind = Kind {
    sensors: &[],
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
        self.sense(&KIND, seen);
        self.brain.activity = if self.brain.admiring.is_set() {
            Activity::Admire
        } else {
            Activity::Idle
        };
        self.behave(&KIND, seen, collider);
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
                let near = seen.players.iter().find(|one| {
                    one.alive
                        && super::super::goals::squared(self.position, one.position)
                            <= LOOKS * LOOKS
                });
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
            Behaviour::Approach => {
                let aim = self.brain.look_target.get().filter(|_| !walking);
                aim.map(|aim| self.walk_at(aim, SPEED, 3)).is_some()
            }
        }
    }

    /// `holdInOffhand` and `admireGoldItem`: it stands and admires what it was given.
    pub(crate) fn admire(&mut self, ticks: u32) {
        self.brain.admiring.set_for((), ticks);
        self.halt();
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
