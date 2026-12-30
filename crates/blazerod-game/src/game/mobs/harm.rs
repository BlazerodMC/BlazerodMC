//! The damage of the world to creatures: what their tick noted, and the void.

use super::super::entities::MIN_Y;
use super::super::movement::{View, cell};
use blazerod_data::SoundEvent;
use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::damage::{fall_amount, fall_on};
use super::combat::NEUTRAL_SOURCE;
use crate::mob::Mob;
use crate::mob::harm::Harm;

/// The entity event of the bubbles of drowning.
const DROWN_EVENT: i8 = 67;
/// How far under the world the void starts.
const VOID_DEPTH: i32 = 64;

impl Game {
    /// Hurts the creatures as their tick noted, in ID order.
    pub(in crate::game) fn harm_mobs(&mut self) {
        let floor = f64::from(MIN_Y - VOID_DEPTH);
        let found: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| !mob.harms.is_empty() || mob.position[1] < floor)
            .map(|mob| mob.id)
            .collect();
        for id in found {
            let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
                continue;
            };
            let mut harms = std::mem::take(&mut mob.harms);
            if mob.position[1] < floor {
                self.harm_mob(id, "minecraft:out_of_world", 4.0);
            }
            for harm in harms.drain(..) {
                match harm {
                    Harm::Burn => {
                        self.harm_mob(id, "minecraft:on_fire", 1.0);
                    }
                    Harm::Wall => {
                        self.harm_mob(id, "minecraft:in_wall", 1.0);
                    }
                    Harm::Drown => {
                        let event = EntityEvent {
                            entity_id: id,
                            event: DROWN_EVENT,
                        };
                        self.send_to_viewers(id, &Clientbound::EntityEvent(event));
                        self.harm_mob(id, "minecraft:drown", 2.0);
                    }
                    Harm::Fall(distance, on) => self.fall_of_mob(id, distance, on),
                    Harm::Fire(damage) => {
                        self.harm_mob(id, "minecraft:in_fire", damage);
                    }
                    Harm::Lava => self.lava_on_mob(id),
                    Harm::Magic(damage) => {
                        self.harm_mob(id, "minecraft:magic", damage);
                    }
                    Harm::Wither => {
                        self.harm_mob(id, "minecraft:wither", 1.0);
                    }
                    Harm::Attributes => self.send_mob_attributes(id),
                }
            }
            // The list keeps its room for the next tick.
            if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                mob.harms = harms;
            }
        }
    }

    fn harm_mob(&mut self, id: i32, kind: &str, damage: f32) -> bool {
        let kind = DAMAGE_TYPE.registry.id(kind);
        kind.is_some_and(|kind| self.hurt_mob(id, kind, damage, None))
    }

    /// `causeFallDamage` with the safe distance and the multiplier of a cow.
    fn fall_of_mob(&mut self, id: i32, distance: f64, on: blazerod_data::BlockState) {
        let Some((kind, distance, modifier)) = fall_on(on, distance) else {
            return;
        };
        let damage = fall_amount(distance, modifier, 3.0, 1.0);
        let Some(at) = self.mobs().get(id).map(|mob| mob.position) else {
            return;
        };
        if damage <= 0 {
            return;
        }
        let sound = if damage > 4 {
            SoundEvent::ENTITY_GENERIC_BIG_FALL
        } else {
            SoundEvent::ENTITY_GENERIC_SMALL_FALL
        };
        let sound = i32::from(sound.id());
        self.play_sound(None, at, sound, NEUTRAL_SOURCE, 1.0, 1.0);
        // `playBlockFallSound`.
        let [x, y, z] = at;
        let under = View::new(&self.chunks).state(cell([x, y - f64::from(0.2_f32), z]));
        if let Some(sound) = under.block().fall_sound() {
            let (volume, pitch) = (sound.volume * 0.5, sound.pitch * 0.75);
            self.play_sound(None, at, sound.event, NEUTRAL_SOURCE, volume, pitch);
        }
        self.harm_mob(id, kind, damage as f32);
    }

    /// `lavaHurt`, with its hiss.
    fn lava_on_mob(&mut self, id: i32) {
        if !self.harm_mob(id, "minecraft:lava", 4.0) {
            return;
        }
        if let Some(at) = self.mobs().get(id).map(|mob| mob.position) {
            let pitch = 2.0 + self.entities.random.next_float() * 0.4;
            let sound = i32::from(SoundEvent::ENTITY_GENERIC_BURN.id());
            self.play_sound(None, at, sound, NEUTRAL_SOURCE, 0.4, pitch);
        }
    }
}

#[cfg(test)]
mod tests;
