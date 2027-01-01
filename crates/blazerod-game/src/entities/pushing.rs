//! Creatures which overlap push each other apart, and too many of them in one place hurt
//! (`LivingEntity.pushEntities`, `Entity.push`). Players and vehicles push nobody yet, and
//! teams, which can forbid it, do not exist yet.

use blazerod_worldgen::random::RandomSource;

use super::{Entity, Store, section};
use crate::collision::{BlockView, Bounds};
use crate::experience_orb::Surroundings;
use crate::mob::Mob;
use crate::mob::harm::Harm;

/// Whether two boxes share some room: touching is not enough (`AABB.intersects`).
fn overlap(one: Bounds, other: Bounds) -> bool {
    (0..3).all(|axis| one.min[axis] < other.max[axis] && one.max[axis] > other.min[axis])
}

/// `isPushable`, for a creature against another.
fn pushable(mob: &Mob, world: &impl BlockView, around: &Surroundings) -> bool {
    let [x, _, z] = section(mob.position);
    // A dragon has `noPhysics`: `Entity.push` does nothing for one or against one.
    !mob.dead() && !mob.is_dragon() && !mob.on_climbable(world) && (around.simulated)([x, z])
}

/// What `Entity.push` takes from the one pushed, and gives to the other, `from` being where
/// the one stands and `to` the other. Nothing when they are nearly on one spot.
fn impulse(from: [f64; 3], to: [f64; 3]) -> Option<[f64; 2]> {
    let [x, z] = [to[0] - from[0], to[2] - from[2]];
    let far = x.abs().max(z.abs());
    if far < f64::from(0.01_f32) {
        return None;
    }
    let far = far.sqrt();
    let scale = (1.0 / far).min(1.0);
    Some([x, z].map(|c| c / far * scale * f64::from(0.05_f32)))
}

impl Store {
    /// The creature at `at` pushes those it overlaps, once its own move is done.
    pub(crate) fn push_neighbours(
        &mut self,
        at: usize,
        world: &impl BlockView,
        around: &Surroundings,
    ) {
        let Some(mob) = self.at::<Mob>(at).filter(|mob| !mob.is_dragon()) else {
            return;
        };
        let (id, position, bounds) = (mob.id, mob.position, mob.body.bounds());
        let root = self.root(id);
        // One which carries another, or does not move by itself, only pushes.
        let moves = mob.riders.is_empty() && !mob.no_ai && pushable(mob, world, around);
        // With the margin by which the sections are searched.
        let low = section(bounds.min.map(|c| c - 2.0));
        let high = section(bounds.max.map(|c| c + 2.0));
        let mut found = std::mem::take(&mut self.scratch);
        found.clear();
        let overlapping = |_, entity: &Entity| match entity {
            Entity::Mob(other) => {
                other.id != id
                    && overlap(other.body.bounds(), bounds)
                    && pushable(other, world, around)
            }
            _ => false,
        };
        self.find(low, high, None, overlapping, &mut found);
        // `max_entity_cramming`: a chance in four, and riders do not count.
        let limit = usize::try_from(around.cramming).unwrap_or(0);
        let crowded = limit > 0
            && found.len() >= limit
            && self
                .at_mut::<Mob>(at)
                .is_some_and(|mob| mob.ai.random.next_int_bounded(4) == 0)
            && found
                .iter()
                .filter_map(|&at| self.at::<Mob>(at))
                .filter(|other| other.vehicle.is_none())
                .count()
                >= limit;
        let mut own = [0.0; 2];
        for &other_at in &found {
            let Some(other) = self.at::<Mob>(other_at) else {
                continue;
            };
            // `LivingEntity.push` does nothing for one who sleeps.
            if other.asleep.is_some() || self.root(other.id) == root {
                continue;
            }
            let Some([x, z]) = impulse(other.position, position) else {
                continue;
            };
            own = [own[0] + x, own[1] + z];
            let takes = other.riders.is_empty() && !other.no_ai;
            if let Some(other) = self.at_mut::<Mob>(other_at)
                && takes
            {
                other.pushed([-x, -z]);
            }
        }
        self.scratch = found;
        if let Some(mob) = self.at_mut::<Mob>(at) {
            if moves && own != [0.0; 2] {
                mob.pushed(own);
            }
            if crowded {
                mob.harms.push(Harm::Block("minecraft:cramming", 6.0));
            }
        }
    }

    /// The lowest of what this one sits on, or itself.
    fn root(&self, mut id: i32) -> i32 {
        while let Some(under) = self.get::<Mob>(id).and_then(|mob| mob.vehicle) {
            id = under;
        }
        id
    }
}

#[cfg(test)]
mod tests;
