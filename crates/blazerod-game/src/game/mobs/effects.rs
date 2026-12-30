//! The effects which creatures are given, and what players are told of them. What an effect does
//! is in [`crate::mob`].

use blazerod_data::{MobEffect, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::UpdateAttributes;
use blazerod_protocol::{List, VarInt};

use super::super::Game;
use super::attributes;
use crate::effect::Instance;
use crate::mob::Mob;
use crate::mob::harm::Harm;

impl Game {
    /// `addEffect` on the creature `id`: whether something changed.
    pub(in crate::game) fn add_mob_effect(
        &mut self,
        id: i32,
        effect: MobEffect,
        instance: Instance,
    ) -> bool {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return false;
        };
        let new = mob.effects.get(effect).is_none();
        if mob.dead() || !mob.add_effect(effect, instance) {
            return false;
        }
        let (at, source) = (mob.position, mob.species.category.sound_source());
        self.tell_attributes(id);
        let sound = effect.data().sound.and_then(SoundEvent::from_name);
        if let Some(sound) = sound.filter(|_| new) {
            let sound = i32::from(sound.id());
            self.creature_sound(id, at, sound, source, (1.0, 1.0));
        }
        true
    }

    /// `removeEffect`, or `removeAllEffects` without one: whether there was any.
    pub(in crate::game) fn remove_mob_effect(
        &mut self,
        id: i32,
        effect: Option<MobEffect>,
    ) -> bool {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return false;
        };
        let held: Vec<MobEffect> = match effect {
            Some(effect) => vec![effect],
            None => mob.effects.iter().map(|e| e.0).collect(),
        };
        let mut removed = false;
        for effect in held {
            removed |= mob.remove_effect(effect);
        }
        self.tell_attributes(id);
        removed
    }

    /// Sends the attributes which were noted to have changed, at once.
    fn tell_attributes(&mut self, id: i32) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let noted = mob.harms.contains(&Harm::Attributes);
        mob.harms.retain(|harm| *harm != Harm::Attributes);
        if noted {
            self.send_mob_attributes(id);
        }
    }

    pub(super) fn send_mob_attributes(&mut self, id: i32) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let update = UpdateAttributes {
            entity_id: VarInt(id),
            attributes: List(attributes(mob, mob.ticks > 0)),
        };
        self.send_to_viewers(id, &Clientbound::UpdateAttributes(update));
    }
}

#[cfg(test)]
mod tests;
