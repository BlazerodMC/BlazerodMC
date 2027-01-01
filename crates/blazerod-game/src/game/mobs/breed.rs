//! The young born of two creatures (`Animal.spawnChildFromBreeding`).

use blazerod_data::EntityType;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_worldgen::random::RandomSource;

use crate::experience_orb::ExperienceOrb;
use crate::game::Game;
use crate::mob::Mob;

/// The age of a young one just born, and the ticks before its parents may have another.
const YOUNG: i32 = -24_000;
const REST: i32 = 6_000;
/// `handleEntityEvent` of an animal: hearts.
const HEARTS: i8 = 18;

impl Game {
    /// Makes the young ones which the tick of the creatures asked for.
    pub(in crate::game) fn bear_young(&mut self) {
        let asked: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.bred_with.is_some())
            .map(|mob| mob.id)
            .collect();
        for id in asked {
            self.bear(id);
        }
    }

    fn bear(&mut self, id: i32) {
        let store = &mut self.entities.store;
        let Some(partner) = store.get_mut::<Mob>(id).and_then(|m| m.bred_with.take()) else {
            return;
        };
        // Both may ask in the same tick: the first birth ends the love of the two.
        let Some(other) = store.get::<Mob>(partner).filter(|other| other.love > 0) else {
            return;
        };
        let (theirs, their_color) = (other.variant, other.color());
        let Some(parent) = store.get_mut::<Mob>(id) else {
            return;
        };
        let (species, position) = (parent.species, parent.position);
        let variant = if parent.ai.random.next_bool() {
            parent.variant
        } else {
            theirs
        };
        let points = 1 + parent.ai.random.next_int_bounded(7);
        let ours = parent.color();
        let color = species.wool.then(|| self.mixed_color(ours, their_color));
        for one in [id, partner] {
            if let Some(mob) = self.entities.store.get_mut::<Mob>(one) {
                mob.set_age(REST);
                mob.love = 0;
            }
        }
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let mut young = Mob::new(species, self.last_entity_id, uuid, position);
        young.variant = variant;
        // `Hoglin.getBreedOffspring`.
        young.persistent = species.kind == EntityType::HOGLIN;
        if let Some(color) = color {
            young.set_color(color);
        }
        young.set_age(YOUNG);
        let event = EntityEvent {
            entity_id: id,
            event: HEARTS,
        };
        self.send_to_viewers(id, &Clientbound::EntityEvent(event));
        // Added as they were made: the store holds its entities in the order of their IDs.
        self.add_entity(young);
        // One orb of all the points, which joins no other.
        let uuid = self.random_uuid();
        self.last_entity_id += 1;
        let random = &mut self.entities.random;
        let orb = ExperienceOrb::thrown(
            self.last_entity_id,
            uuid,
            position,
            [0.0; 3],
            points,
            random,
        );
        self.add_entity(orb);
    }
}

#[cfg(test)]
mod tests;
