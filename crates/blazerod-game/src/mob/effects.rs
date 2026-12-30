//! The status effects of a creature (`LivingEntity.addEffect` and `tickEffects`). What hurts it
//! is noted for the game, as the rest of what the world does to it.

use blazerod_data::synced::TAGS;
use blazerod_data::{EntityType, MobEffect};

use super::{Mob, harm::Harm, value_of};
use crate::effect::{Added, INFINITE, Instance};
use crate::game::effects::applies;
use crate::player::effect_modifiers;

/// `canBeAffected`: whether creatures of this kind are spared `effect`.
fn immune(kind: EntityType, effect: MobEffect) -> bool {
    let tag = match effect {
        MobEffect::INFESTED => "minecraft:immune_to_infested",
        MobEffect::FREEZING => "minecraft:immune_to_freezing",
        MobEffect::OOZING => "minecraft:immune_to_oozing",
        MobEffect::REGENERATION => "minecraft:immune_to_regeneration",
        MobEffect::POISON => "minecraft:immune_to_poison",
        MobEffect::WITHER => "minecraft:immune_to_wither",
        MobEffect::WEAKNESS => "minecraft:immune_to_weakness",
        _ => return false,
    };
    TAGS.iter()
        .filter(|registry| registry.registry == EntityType::REGISTRY.name)
        .flat_map(|registry| registry.tags)
        .any(|(name, ids)| *name == tag && ids.contains(&kind.id()))
}

impl Mob {
    /// Whether something changed.
    pub(crate) fn add_effect(&mut self, effect: MobEffect, instance: Instance) -> bool {
        if immune(self.species.kind, effect) {
            return false;
        }
        let changed = self.effects.add(effect, instance) != Added::Unchanged;
        if changed {
            self.effect_changed(effect);
        }
        changed
    }

    /// Whether there was one.
    pub(crate) fn remove_effect(&mut self, effect: MobEffect) -> bool {
        let there = self.effects.remove(effect).is_some();
        if there {
            self.effect_changed(effect);
        }
        there
    }

    /// Its particles and flags are to be shown again, and its attributes made again.
    fn effect_changed(&mut self, effect: MobEffect) {
        self.dirty = true;
        if effect.data().modifiers.is_empty() {
            return;
        }
        let amplifier = self.effects.get(effect).map(|i| i.amplifier);
        let species = self.species;
        let default = |name: &str| match name {
            "minecraft:movement_speed" => species.speed,
            "minecraft:max_health" => species.max_health,
            _ => crate::player::default_of(name),
        };
        let list = effect_modifiers(self.attributes(), effect, amplifier, default);
        self.set_tag("attributes", list);
        self.refresh_speed();
        self.set_health(self.health);
        self.harms.push(Harm::Attributes);
    }

    pub(super) fn refresh_speed(&mut self) {
        let range = (self.species.speed, 0.0, 1024.0);
        self.speed = value_of(self.attributes(), "minecraft:movement_speed", range);
    }

    /// Each effect does what it does on this tick, then counts down.
    pub(super) fn tick_effects(&mut self) {
        let held: Vec<MobEffect> = self.effects.iter().map(|e| e.0).collect();
        for effect in held {
            let Some(instance) = self.effects.get(effect) else {
                continue;
            };
            // An infinite one goes by the age of the creature.
            let tick = match instance.duration {
                INFINITE => self.ticks as i32,
                duration => duration,
            };
            if instance.lasts() && applies(effect, tick, instance.amplifier) {
                // Java's shift takes the amplifier modulo 32.
                let doubled =
                    |base: i32| base.wrapping_shl(instance.amplifier.into()).max(0) as f32;
                match effect {
                    MobEffect::REGENERATION => self.heal(1.0),
                    MobEffect::INSTANT_HEALTH => self.heal(doubled(4)),
                    MobEffect::INSTANT_DAMAGE => self.harms.push(Harm::Magic(doubled(6))),
                    // Poison does not kill.
                    MobEffect::POISON if self.health > 1.0 => self.harms.push(Harm::Magic(1.0)),
                    MobEffect::WITHER => self.harms.push(Harm::Wither),
                    _ => {}
                }
            }
            // What ended, what took its place, and the reminder of every thirty seconds.
            if !self.effects.tick_one(effect).is_empty() {
                self.effect_changed(effect);
            }
        }
    }
}

#[cfg(test)]
mod tests;
