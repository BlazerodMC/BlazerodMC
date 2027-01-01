//! The others of its kind which a creature looks for: a partner when in love, a parent when
//! young (`BreedGoal`, `FollowParentGoal`).

use super::Mob;
use super::goals::{Goal, Seen, squared};
use crate::collision::{BlockView, Collider};
use crate::entities::{Entity, Store, section};
use blazerod_data::EntityType;

/// The goal which courts is asked every other tick: 60 ticks are 30 askings, and twice as many
/// are the most it goes on for (`BreedGoal`).
const BIRTH: u8 = 30;
const COURTSHIP: u8 = 60;
/// How far a partner or a parent is chosen from, and how near a calf follows no farther.
const CHOSEN_WITHIN: f64 = 8.0;
const PARENT_ABOVE: f64 = 4.0;
/// The askings between two ways to a parent (`adjustedTickDelay(10)`).
const WAY_AGAIN: u8 = 5;

/// What a creature knows of another of its species.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Kin {
    pub(crate) id: i32,
    pub(crate) position: [f64; 3],
    pub(crate) eye_height: f64,
    /// The height of its box.
    height: f64,
    half_width: f64,
    pub(crate) grown: bool,
    pub(crate) in_love: bool,
    pub(crate) panicking: bool,
    /// The cell it leaves and the one it goes to, if it walks.
    pub(crate) going: Option<[[i32; 3]; 2]>,
}

impl Kin {
    pub(crate) fn of(mob: &Mob) -> Self {
        let [width, height, _] = mob.dimensions();
        Self {
            id: mob.id,
            position: mob.position,
            eye_height: mob.eye_height(),
            height: height.into(),
            half_width: f64::from(width) / 2.0,
            grown: mob.age >= 0,
            in_love: mob.love > 0,
            panicking: mob.panicking(),
            going: mob.walk.going(),
        }
    }
}

impl Store {
    /// Gives the creature at `at` those of its species which it may court or follow: those
    /// alive around it, and the one it is with however far.
    pub(crate) fn gather_kin(&mut self, at: usize) {
        let Some(mob) = self.at::<Mob>(at) else {
            return;
        };
        // A villager looks around for others every half second.
        let looks = mob.villager() && !mob.no_ai && !mob.dead();
        let looks = looks && mob.ticks.wrapping_add(mob.id as u32).is_multiple_of(10);
        if !(mob.seeks_kin() || looks) {
            return;
        }
        let (species, id, mate) = (mob.species, mob.id, mob.ai.mate);
        let bounds = mob.body.bounds();
        // With the margin by which the sections are searched.
        let low = section(bounds.min.map(|c| c - CHOSEN_WITHIN - 2.0));
        let high = section(bounds.max.map(|c| c + CHOSEN_WITHIN + 2.0));
        let kin_of = |entity: &Entity| match entity {
            Entity::Mob(other) => {
                std::ptr::eq(other.species, species) && other.id != id && !other.dead()
            }
            _ => false,
        };
        let mut found = std::mem::take(&mut self.scratch);
        found.clear();
        self.find(low, high, None, |_, entity| kin_of(entity), &mut found);
        let mut kin = std::mem::take(&mut self.kin);
        kin.clear();
        kin.extend(
            found
                .iter()
                .filter_map(|&at| self.at::<Mob>(at))
                .map(Kin::of),
        );
        if let Some(mate) = mate.filter(|&mate| kin.iter().all(|one| one.id != mate)) {
            let other = self.get::<Mob>(mate).filter(|other| !other.dead());
            kin.extend(other.map(Kin::of));
        }
        self.scratch = found;
        if let Some(mob) = self.at_mut::<Mob>(at) {
            // The list it had is kept for the next one.
            self.kin = std::mem::replace(&mut mob.kin, kin);
        }
    }
}

impl Mob {
    /// Whether it has any use for those around it.
    fn seeks_kin(&self) -> bool {
        // A kind with neither goal has no use for them, young or not.
        let social = |goal| matches!(goal, Goal::Breed(_) | Goal::FollowParent(_));
        self.species.goals.iter().any(|&(_, goal)| social(goal))
            && !self.no_ai
            && !self.dead()
            && (self.love > 0 || self.baby() || self.ai.mate.is_some())
    }

    pub(super) fn panicking(&self) -> bool {
        let goals = self.species.goals.iter().enumerate();
        goals
            .filter(|(_, (_, goal))| matches!(goal, Goal::Panic(_)))
            .any(|(at, _)| self.runs(at))
    }

    fn mate<'a, V: BlockView>(&self, seen: &Seen<'a, V>) -> Option<&'a Kin> {
        seen.kin.iter().find(|one| Some(one.id) == self.ai.mate)
    }

    /// `BreedGoal.canUse`: in love, the nearest one which is too and does not flee.
    pub(super) fn finds_partner<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        if self.love <= 0 {
            return false;
        }
        let within = CHOSEN_WITHIN * CHOSEN_WITHIN;
        self.ai.mate = seen
            .kin
            .iter()
            .filter(|one| one.in_love && !one.panicking)
            .map(|one| (squared(self.position, one.position), one.id))
            .filter(|&(far, _)| far <= within)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id);
        self.ai.mate.is_some()
    }

    pub(super) fn goes_on_courting<V: BlockView>(&self, seen: &Seen<V>) -> bool {
        self.ai.courting < COURTSHIP
            && self
                .mate(seen)
                .is_some_and(|partner| partner.in_love && !partner.panicking)
    }

    /// `BreedGoal.tick`: walks to the partner, and after long enough beside it has a young one.
    pub(super) fn court<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        modifier: f64,
    ) {
        let Some(&partner) = self.mate(seen) else {
            return;
        };
        let [x, y, z] = partner.position;
        self.control
            .look_at_by([x, y + partner.eye_height, z], 10.0);
        self.walk_to(seen, collider, partner.position, modifier);
        self.ai.courting += 1;
        if self.ai.courting >= BIRTH && squared(self.position, partner.position) < 9.0 {
            self.bred_with = Some(partner.id);
        }
    }

    /// `FollowParentGoal.canUse`: a young one three blocks or more from the nearest grown one.
    pub(super) fn finds_parent<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        if !self.baby() || self.fights_instead() {
            return false;
        }
        let [x, y, z] = self.position;
        let own = self.body.bounds();
        // Those whose box meets its own, grown by the range.
        let near = |one: &&Kin| {
            let [ox, oy, oz] = one.position;
            let across = CHOSEN_WITHIN + one.half_width;
            (ox - x).abs() < across + (own.max[0] - x)
                && (oz - z).abs() < across + (own.max[2] - z)
                && oy + one.height > y - PARENT_ABOVE
                && oy < own.max[1] + PARENT_ABOVE
        };
        let nearest = seen
            .kin
            .iter()
            .filter(|one| one.grown)
            .filter(near)
            .map(|one| (squared(self.position, one.position), one.id))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        self.ai.mate = nearest.filter(|&(far, _)| far >= 9.0).map(|(_, id)| id);
        self.ai.mate.is_some()
    }

    /// `BabyFollowAdult` is in a hoglin's idle activity alone: not while it wants somebody.
    fn fights_instead(&self) -> bool {
        self.species.kind == EntityType::HOGLIN && self.hunt.target.is_some()
    }

    pub(super) fn goes_on_following<V: BlockView>(&self, seen: &Seen<V>) -> bool {
        self.baby()
            && !self.fights_instead()
            && self.mate(seen).is_some_and(|parent| {
                (9.0..=256.0).contains(&squared(self.position, parent.position))
            })
    }

    pub(super) fn follow_parent<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        modifier: f64,
    ) {
        self.ai.way_in = self.ai.way_in.saturating_sub(1);
        if self.ai.way_in > 0 {
            return;
        }
        self.ai.way_in = WAY_AGAIN;
        if let Some(&parent) = self.mate(seen) {
            self.walk_to(seen, collider, parent.position, modifier);
        }
    }
}

#[cfg(test)]
mod tests;
