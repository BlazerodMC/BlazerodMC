//! A villager's brain (`Brain`, `VillagerGoalPackages`): what its senses remember, the activity
//! it is in, and what it does in it, down to where it walks and looks. Idle and panic so far.

use blazerod_worldgen::random::RandomSource;

use super::Mob;
use super::goals::{Seen, squared};
use crate::body::cell;
use crate::collision::{BlockView, Collider};

/// The ticks between two readings of the senses (`Sensor`).
const SCAN: u32 = 20;
/// How far a villager or a player is looked at or walked up to.
const NEAR: f64 = 8.0;
/// How near the one who hurt it still frightens it (`VillagerCalmDown`).
const CALM_WITHIN: f64 = 6.0;
/// The speeds of walking about and of running away.
const STROLL: f64 = 0.5;
const PANIC: f64 = 0.75;
const LOOK_TURN: f32 = 45.0;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Activity {
    #[default]
    Idle,
    Panic,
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
    pub(crate) walk_target: Option<WalkTarget>,
    pub(crate) look_target: Option<Aim>,
    /// The zombie it sees close by and whether it was hurt, as last sensed.
    hostile: bool,
    hurt: bool,
    /// Who hurt it: kept after the hit is forgotten, while they are about and it panics
    /// (`HURT_BY_ENTITY`).
    pub(super) hurt_by: Option<i32>,
    sense_in: Option<u32>,
    /// The way being walked to the target: where it led, and until which tick.
    walking: Option<([f64; 3], u32)>,
    /// Until which tick the target is looked at.
    looking: Option<u32>,
    /// Until which tick it does nothing about where to go, and about whom to look at.
    rests: u32,
    stares: u32,
}

/// The choices of `RunOne`, with their weights.
#[derive(Debug, Clone, Copy)]
enum Choice {
    /// `InteractWith` a villager.
    Visit,
    /// `VillageBoundRandomStroll`.
    Stroll,
    /// `SetWalkTargetFromLookTarget`.
    Approach,
    Villager,
    Player,
    Nothing,
}

impl Mob {
    /// `from` to `until` ticks, both ends drawn.
    fn ticks_between(&mut self, from: u32, until: u32) -> u32 {
        let bound = i32::try_from(until - from + 1).unwrap_or(1);
        let drawn = self.ai.random.next_int_bounded(bound);
        self.ticks + from + u32::try_from(drawn).unwrap_or(0)
    }

    /// `ShufflingList`: the choices in the order they are tried in, the heavier ones likelier
    /// first.
    fn shuffled<const N: usize>(&mut self, choices: [(Choice, u8); N]) -> [Choice; N] {
        let mut keyed = choices.map(|(choice, weight)| {
            let drawn = f64::from(self.ai.random.next_float());
            (-drawn.powf(1.0 / f64::from(weight)), choice)
        });
        keyed.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        keyed.map(|(_, choice)| choice)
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

    /// The nearest of these within reach of the eyes and of the senses.
    fn nearest_of<V: BlockView>(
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

    fn sense<V: BlockView>(&mut self, seen: &Seen<V>) {
        let left = match self.brain.sense_in {
            Some(left) => left,
            None => {
                let bound = SCAN as i32;
                u32::try_from(self.ai.random.next_int_bounded(bound)).unwrap_or(0) + 1
            }
        };
        if left > 1 {
            self.brain.sense_in = Some(left - 1);
            return;
        }
        self.brain.sense_in = Some(SCAN);
        self.brain.hostile = seen
            .others
            .iter()
            .any(|one| squared(self.position, one.position) <= NEAR * NEAR && self.sees(one, seen));
        self.brain.hurt = self.fear > 0;
        if self.brain.hurt {
            self.brain.hurt_by = self.attacker();
        }
    }

    /// Where the one who hurt it is, if still about (`HurtBySensor` forgets the dead and gone).
    pub(super) fn attacker_at<V: BlockView>(&mut self, seen: &Seen<V>) -> Option<[f64; 3]> {
        let id = self.brain.hurt_by?;
        let mut all = seen.players.iter().chain(seen.others);
        let found = all.find(|one| one.id == id && one.alive);
        if found.is_none() {
            self.brain.hurt_by = None;
        }
        found.map(|one| one.position)
    }

    /// `VillagerPanicTrigger` and `VillagerCalmDown`.
    fn choose_activity<V: BlockView>(&mut self, seen: &Seen<V>) {
        let scared = self.brain.hurt || self.brain.hostile;
        if scared && self.brain.activity != Activity::Panic {
            self.brain.activity = Activity::Panic;
            (self.brain.walk_target, self.brain.look_target) = (None, None);
            (self.brain.rests, self.brain.stares) = (0, 0);
        }
        if !scared && self.brain.activity == Activity::Panic {
            // Not while the one who hurt it stands near, however long ago the hit.
            let at = self.attacker_at(seen);
            let near = |at| squared(self.position, at) <= CALM_WITHIN * CALM_WITHIN;
            if !at.is_some_and(near) {
                self.brain.activity = Activity::Idle;
                self.brain.hurt_by = None;
                (self.brain.walk_target, self.brain.look_target) = (None, None);
            }
        }
    }

    fn walk_at(&mut self, aim: Aim, speed: f64, close: i32) {
        self.brain.walk_target = Some(WalkTarget { aim, speed, close });
    }

    fn potter<V: BlockView>(&mut self, seen: &Seen<V>) {
        if self.ticks < self.brain.rests {
            return;
        }
        let choices = [
            (Choice::Visit, 2),
            (Choice::Stroll, 1),
            (Choice::Approach, 1),
            (Choice::Nothing, 1),
        ];
        for choice in self.shuffled(choices) {
            let free = self.brain.walk_target.is_none();
            match choice {
                Choice::Visit => {
                    let kin = seen.kin.iter();
                    let kin = kin.map(|one| (one.id, one.position, one.eye_height));
                    if let Some(id) = self.nearest_of(seen, kin) {
                        self.brain.look_target = Some(Aim::Body(id));
                        self.walk_at(Aim::Body(id), STROLL, 2);
                        return;
                    }
                }
                Choice::Stroll if free => {
                    if let Some(at) = self.random_spot(seen, [10, 7], true) {
                        self.walk_at(Aim::Spot(at), STROLL, 0);
                    }
                    return;
                }
                Choice::Approach if free => {
                    if let Some(aim) = self.brain.look_target {
                        self.walk_at(aim, STROLL, 2);
                        return;
                    }
                }
                Choice::Nothing => {
                    self.brain.rests = self.ticks_between(30, 60);
                    return;
                }
                _ => {}
            }
        }
    }

    fn panic<V: BlockView>(&mut self, seen: &Seen<V>) {
        if self.brain.walk_target.is_some() {
            return;
        }
        let spot = self.flight(seen).map(Aim::Spot);
        if let Some(aim) = spot {
            self.walk_at(aim, PANIC, 0);
        }
    }

    /// The look behaviour of the activity: someone to look at, or nothing for a while.
    fn choose_look<V: BlockView>(&mut self, seen: &Seen<V>) {
        if self.ticks < self.brain.stares {
            return;
        }
        let idle = self.brain.activity == Activity::Idle;
        let nothing = if idle { 2 } else { 8 };
        let choices = [
            (Choice::Villager, 2),
            (Choice::Player, 2),
            (Choice::Nothing, nothing),
        ];
        for choice in self.shuffled(choices) {
            let free = self.brain.look_target.is_none();
            let found = match choice {
                Choice::Villager if free => {
                    let kin = seen.kin.iter();
                    let kin = kin.map(|one| (one.id, one.position, one.eye_height));
                    self.nearest_of(seen, kin)
                }
                Choice::Player if free => {
                    let players = seen.players.iter().filter(|one| one.alive);
                    let players = players.map(|one| (one.id, one.position, one.eye_height));
                    self.nearest_of(seen, players)
                }
                Choice::Nothing => {
                    self.brain.stares = self.ticks_between(30, 60);
                    return;
                }
                _ => None,
            };
            if let Some(id) = found {
                self.brain.look_target = Some(Aim::Body(id));
                return;
            }
        }
    }

    /// `LookAtTargetSink`.
    fn look<V: BlockView>(&mut self, seen: &Seen<V>) {
        let Some(aim) = self.brain.look_target else {
            self.brain.looking = None;
            return;
        };
        let until = match self.brain.looking {
            Some(until) => until,
            None => self.ticks_between(45, 90),
        };
        // One no longer in sight is dropped.
        let [x, y, z] = self.position;
        let eyes = [x, y + self.eye_height(), z];
        let in_sight = |&([x, y, z], height): &([f64; 3], f64)| {
            matches!(aim, Aim::Spot(_)) || clip(seen, eyes, [x, y + height, z])
        };
        match Self::place_of(aim, seen).filter(in_sight) {
            Some(([x, y, z], eyes)) if self.ticks <= until => {
                self.brain.looking = Some(until);
                self.control.look_at_by([x, y + eyes, z], LOOK_TURN);
            }
            _ => (self.brain.look_target, self.brain.looking) = (None, None),
        }
    }

    /// `MoveToTargetSink`: a way to the target, taken again when it has moved, given up when
    /// reached, walked out or too long.
    fn walk_on<V: BlockView>(&mut self, seen: &Seen<V>, collider: &mut Collider) {
        let Some(target) = self.brain.walk_target else {
            if self.brain.walking.take().is_some() {
                self.walk.stop();
            }
            return;
        };
        let at = Self::place_of(target.aim, seen).map(|(at, _)| at);
        let reached = |at| {
            let [a, b] = [cell(self.position), cell(at)];
            (0..3).map(|i| (a[i] - b[i]).abs()).sum::<i32>() <= target.close
        };
        let over = match (at, self.brain.walking) {
            (None, _) => true,
            (Some(at), _) if reached(at) => true,
            (Some(_), Some((_, until))) => self.walk.done() || self.ticks > until,
            (Some(_), None) => false,
        };
        let Some(at) = at.filter(|_| !over) else {
            self.brain.walk_target = None;
            if self.brain.walking.take().is_some() {
                self.walk.stop();
            }
            return;
        };
        let until = match self.brain.walking {
            Some((led, until)) if squared(led, at) <= 4.0 => {
                self.brain.walking = Some((led, until));
                return;
            }
            Some((_, until)) => until,
            None => self.ticks_between(150, 250),
        };
        if self.walk_to(seen, collider, at, target.speed) {
            self.brain.walking = Some((at, until));
        } else {
            (self.brain.walk_target, self.brain.walking) = (None, None);
        }
    }

    /// `Brain.tick`: the senses, then what each priority does.
    pub(super) fn tick_brain<V: BlockView>(&mut self, seen: &Seen<V>, collider: &mut Collider) {
        self.sense(seen);
        if self.tag("sleeping_pos").is_some() {
            // Saved asleep, it stays so until something frightens it (`WakeUp`).
            if !(self.brain.hurt || self.brain.hostile) {
                return;
            }
            self.remove_tag("sleeping_pos");
        }
        self.look(seen);
        self.choose_activity(seen);
        self.walk_on(seen, collider);
        match self.brain.activity {
            Activity::Idle => self.potter(seen),
            Activity::Panic => self.panic(seen),
        }
        self.choose_look(seen);
    }
}

/// Whether nothing stands between the two.
fn clip<V: BlockView>(seen: &Seen<V>, from: [f64; 3], to: [f64; 3]) -> bool {
    crate::raycast::clip_colliders(seen.world, from, to).is_none()
}

#[cfg(test)]
impl Mob {
    pub(crate) fn in_panic(&self) -> bool {
        self.brain.activity == Activity::Panic
    }
}

#[cfg(test)]
mod tests;
