//! What experience orbs do among the [`Store`]'s entities: their tick, merging and being
//! touched. Their sections are parted by what may merge: the group of identities and the value.

use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{ExperienceOrb, GROUPS, SIZE, Surroundings, value_of};
use crate::collision::{BlockView, Bounds, Collider};
use crate::entities::{Entity, Key, Store, section};

/// The sections which hold the position of every orb whose box may meet `area`.
fn reached(area: Bounds) -> ([i32; 3], [i32; 3]) {
    // An orb meets the area from at most its size from it.
    let low = section(area.min.map(|c| c - SIZE));
    (low, section(area.max.map(|c| c + SIZE)))
}

fn meet(a: Bounds, b: Bounds) -> bool {
    (0..3).all(|i| a.min[i] < b.max[i] && a.max[i] > b.min[i])
}

/// The values the orbs of `amount` have, the largest first (`awardWithDirection`).
pub(crate) fn shares(mut amount: i32) -> impl Iterator<Item = i32> {
    std::iter::from_fn(move || {
        let value = (amount > 0).then(|| value_of(amount))?;
        amount -= value;
        Some(value)
    })
}

impl Store {
    /// The orbs still there whose box meets `area`, in ID order. Only those of the sections
    /// around it are looked at, unless they are so many that walking all of them costs less.
    pub(crate) fn orbs_touching(&self, area: Bounds) -> Vec<i32> {
        let (low, high) = reached(area);
        let near: Vec<&[usize]> = self
            .groups(low, high)
            .filter(|(key, _)| matches!(key, Key::Orb(..)))
            .map(|(_, group)| group.members.as_slice())
            .collect();
        let held = |orb: &&ExperienceOrb| !orb.removed && meet(orb.bounds(), area);
        let count: usize = near.iter().map(|members| members.len()).sum();
        let orbs = self.of::<ExperienceOrb>();
        // Reached through the index, the orbs are read out of order and then sorted: with a
        // good part of them around, the walk in order is faster.
        // The walk passes over every entity, not the orbs alone.
        if count > self.places() / 8 {
            return orbs.iter().filter(held).map(|orb| orb.id).collect();
        }
        let near = near.into_iter().flatten().filter_map(|&at| self.at(at));
        let mut found: Vec<i32> = near.filter(held).map(|orb| orb.id).collect();
        found.sort_unstable();
        found
    }

    /// The places of those of the group of `id` with this value whose box meets `area`.
    fn orbs_near(&self, area: Bounds, id: i32, value: i32) -> Vec<usize> {
        let (low, high) = reached(area);
        let key = Key::Orb(id.rem_euclid(GROUPS), value);
        let mut found = Vec::new();
        let keep = |_, entity: &Entity| {
            matches!(entity, Entity::Orb(orb)
                if orb.joins(id, value) && meet(orb.bounds(), area))
        };
        self.find(low, high, Some((key, i32::MAX)), keep, &mut found);
        found
    }

    /// `tryMergeToExisting`: an orb of `value` near `position`, in a group drawn at random,
    /// stands for one more. False without one: an orb is to be made.
    pub(crate) fn join_orb(
        &mut self,
        position: [f64; 3],
        value: i32,
        random: &mut LegacyRandom,
    ) -> bool {
        let area = Bounds {
            min: position.map(|c| c - 0.5),
            max: position.map(|c| c + 0.5),
        };
        let group = random.next_int_bounded(GROUPS);
        let near = self.orbs_near(area, group, value);
        let Some(orb) = near
            .first()
            .and_then(|&at| self.at_mut::<ExperienceOrb>(at))
        else {
            return false;
        };
        orb.count = orb.count.saturating_add(1);
        orb.age = 0;
        true
    }

    /// `ExperienceOrb.tick` of the orb at `at`. Those it takes go to `gone`.
    pub(crate) fn tick_orb(
        &mut self,
        at: usize,
        world: &impl BlockView,
        collider: &mut Collider,
        random: &mut LegacyRandom,
        around: &Surroundings,
        gone: &mut Vec<i32>,
    ) {
        let Some(orb) = self.at_mut::<ExperienceOrb>(at) else {
            return;
        };
        let Some(colliding) = orb.float(world, collider, around) else {
            return;
        };
        if orb.ticks % 20 == 1 {
            self.merge_orbs_into(at, gone);
        }
        if let Some(orb) = self.at_mut::<ExperienceOrb>(at) {
            orb.drift(colliding, world, collider, random, around);
        }
    }

    /// `scanForMerges`.
    fn merge_orbs_into(&mut self, at: usize, gone: &mut Vec<i32>) {
        let Some(orb) = self.at::<ExperienceOrb>(at) else {
            return;
        };
        let mut area = orb.bounds();
        area.min = area.min.map(|c| c - 0.5);
        area.max = area.max.map(|c| c + 0.5);
        for other in self.orbs_near(area, orb.id, orb.value) {
            let Some((orb, other)) = self.two_mut::<ExperienceOrb>(at, other) else {
                continue;
            };
            orb.count = orb.count.saturating_add(other.count);
            orb.age = orb.age.min(other.age);
            other.removed = true;
            gone.push(other.id);
        }
    }
}
