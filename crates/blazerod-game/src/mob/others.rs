//! The creatures of another kind one minds: the villagers a zombie hunts
//! (`NearestAttackableTargetGoal<AbstractVillager>`), the zombies a villager runs from
//! (`VillagerHostilesSensor`), and the flight itself (`VillagerPanicTrigger`).

use blazerod_data::EntityType;
use blazerod_data::Item;

use super::Mob;
use super::effects::is_in;
use super::goals::{Seen, squared};
use super::species::Species;
use crate::collision::BlockView;
use crate::entities::{Entity, Store, section};
use crate::experience_orb::Follower;

/// The ticks between two looks around.
const SCAN: u32 = 10;
/// How near a zombie is noticed by a villager, and how near it runs from it.
const NOTICED: f64 = 8.0;
const TOO_CLOSE: f64 = 6.0;

impl Mob {
    /// Whether it goes after creatures of another kind: a zombie after villagers, a wither
    /// skeleton after piglins.
    fn hunts_others(&self) -> bool {
        self.species.is_zombie()
            || matches!(
                self.species.kind,
                EntityType::WITHER_SKELETON | EntityType::ENDERMAN
            )
            || self.is_wither()
    }

    /// The creature as something to go after or to run from.
    fn as_other(&self) -> Follower {
        let [width, height, eye] = self.dimensions();
        Follower {
            id: self.id,
            position: self.position,
            eye_height: eye.into(),
            yaw: self.head_yaw,
            height: height.into(),
            width: width.into(),
            alive: true,
            attackable: true,
            visibility: 1.0,
            hands: [Item::AIR; 2],
            crouching: false,
            gilded: false,
            uuid: 0,
        }
    }

    /// Where a villager runs to: away from a zombie it sees close by, or from the one who hurt
    /// it; else a few steps, as long as it is frightened.
    pub(super) fn flight<V: BlockView>(&mut self, seen: &Seen<V>) -> Option<[f64; 3]> {
        let zombie = seen
            .others
            .iter()
            .map(|one| (squared(self.position, one.position), one))
            .filter(|&(far, one)| far <= NOTICED * NOTICED && self.sees(one, seen))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, one)| one.position);
        let attacker = self.attacker_at(seen);
        if zombie.is_none() && attacker.is_none() && self.fear == 0 {
            return None;
        }
        let threat = zombie.or(attacker);
        match threat {
            Some(at) if squared(self.position, at) < TOO_CLOSE * TOO_CLOSE => {
                // Ten askings of ten cells each, as vanilla's flight.
                (0..10).find_map(|_| self.spot_away(seen, [16, 7], true, Some(at)))
            }
            _ => self.random_spot(seen, [2, 2], true),
        }
    }
}

/// Whether `hunter`, a zombie, an enderman or a wither skeleton, goes after `other`.
fn preys(hunter: &Species, other: &Mob) -> bool {
    if hunter.kind == EntityType::ENDERMAN {
        other.species.kind == EntityType::ENDERMITE
    } else if hunter.is_zombie() {
        other.villager()
    } else {
        matches!(
            other.species.kind,
            EntityType::PIGLIN | EntityType::PIGLIN_BRUTE
        )
    }
}

impl Store {
    /// Gives the creature at `at` the others it minds, looked for in the sections around.
    pub(crate) fn gather_others(&mut self, at: usize) {
        let Some(mob) = self.at::<Mob>(at) else {
            return;
        };
        let all = mob.species.kind == EntityType::ZOGLIN;
        let hunter = all || mob.hunts_others();
        // A wither minds all but its friends, and its heads each their own.
        let wither = mob.is_wither();
        if !(hunter || mob.villager()) || mob.no_ai || mob.dead() {
            return;
        }
        let id = mob.id;
        // One who has a target only follows that one.
        let target = mob.hunt.target.filter(|_| hunter && !wither);
        let due = mob.ticks.wrapping_add(mob.id as u32).is_multiple_of(SCAN);
        if target.is_none() && !wither && !due {
            return;
        }
        let species = mob.species;
        let wanted = |other: &Mob| {
            let kind = if all {
                !matches!(other.species.kind, EntityType::ZOGLIN | EntityType::CREEPER)
                    && other.id != id
            } else if wither {
                other.id != id
                    && !is_in(other.species.kind, "minecraft:wither_friends")
                    && !other.is_wither()
            } else if hunter {
                preys(species, other)
            } else {
                other.species.is_zombie()
            };
            // `canBeSeenAsEnemy`: an invulnerable one is left alone.
            let spared = hunter
                && other
                    .tag("Invulnerable")
                    .and_then(blazerod_nbt::Tag::as_int)
                    == Some(1);
            // `Mob.canAttack`: no creature takes a ghast for its enemy.
            let ghast = (hunter || wither) && other.is_ghast();
            kind && !ghast && !spared && !other.dead()
        };
        let range = if hunter { mob.follow_range() } else { NOTICED };
        let bounds = mob.body.bounds();
        // An enderman looks four blocks up and down for its endermites.
        let up = if mob.is_enderman() { 4.0 } else { range };
        let reach = [range, up, range];
        let mut found = std::mem::take(&mut self.scratch);
        found.clear();
        if target.is_none() {
            // With the margin by which the sections are searched.
            let low = section(std::array::from_fn(|a| bounds.min[a] - reach[a] - 2.0));
            let high = section(std::array::from_fn(|a| bounds.max[a] + reach[a] + 2.0));
            let is_wanted = |_, entity: &Entity| matches!(entity, Entity::Mob(one) if wanted(one));
            self.find(low, high, None, is_wanted, &mut found);
        }
        // Filled again in the room it has.
        let held = self
            .at_mut::<Mob>(at)
            .map(|mob| std::mem::take(&mut mob.others));
        let mut others = held.unwrap_or_default();
        others.clear();
        match target {
            Some(target) => {
                let one = self.get::<Mob>(target).filter(|other| wanted(other));
                others.extend(one.map(Mob::as_other));
            }
            None => {
                let mobs = found.iter().filter_map(|&at| self.at::<Mob>(at));
                others.extend(mobs.map(Mob::as_other));
            }
        }
        self.scratch = found;
        if let Some(mob) = self.at_mut::<Mob>(at) {
            mob.others = others;
        }
    }
}

#[cfg(test)]
mod tests;
