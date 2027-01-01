//! The damage of the world to creatures: what their tick noted, and the void.

use super::super::movement::{View, cell};
use crate::game::entities::ticks;
use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, MobEffect, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::damage::{fall_amount, fall_on};
use crate::effect::Instance;
use crate::mob::harm::Harm;
use crate::mob::{Category, Mob};

/// The entity event of the bubbles of drowning.
const DROWN_EVENT: i8 = 67;
/// `LevelEvent.PARTICLES_SHULKER_TELEPORT`.
const TELEPORTED: i32 = 2016;
/// How far under the world the void starts.
const VOID_DEPTH: i32 = 64;

impl Game {
    /// A shulker is elsewhere than in `from`: the level event 2016 says by how much.
    pub(super) fn jumped(&mut self, id: i32, from: [i32; 3]) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let to = mob.position.map(|c| c.floor() as i32);
        // `BlockUtil.packDifferenceInPosition` with a radius of eight.
        let [x, y, z] = [0, 1, 2].map(|a| (to[a] - from[a] + 8) & 0xFF);
        self.level_event(TELEPORTED, from, x << 16 | y << 8 | z);
        self.entity_moved(id);
    }

    /// `isSensitiveToWater`, in the rain.
    fn rain_on_striders(&mut self) {
        if !self.is_raining() {
            return;
        }
        let soaked: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| (mob.is_strider() || mob.is_enderman()) && !mob.dead())
            .filter(|mob| {
                let [x, _, z] = mob.position.map(|c| (c.floor() as i32) >> 4);
                ticks(&self.chunks, &self.tickets, [x, z])
            })
            .filter(|mob| {
                let [x, y, z] = mob.position;
                let top = mob.body.bounds().max[1];
                [y, top]
                    .into_iter()
                    .any(|y| self.is_raining_at([x, y, z].map(|c| c.floor() as i32)))
            })
            .map(|mob| mob.id)
            .collect();
        for id in soaked {
            if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                mob.harms
                    .push(crate::mob::harm::Harm::Block("minecraft:drown", 1.0));
            }
        }
    }

    /// Hurts the creatures as their tick noted, in ID order.
    pub(in crate::game) fn harm_mobs(&mut self) {
        self.rain_on_striders();
        let floor = f64::from(self.min_y() - VOID_DEPTH);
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
                    Harm::Block(kind, damage) => {
                        self.harm_mob(id, kind, damage);
                    }
                    Harm::Magic(damage) => {
                        self.harm_mob(id, "minecraft:magic", damage);
                    }
                    Harm::Wither => {
                        self.harm_mob(id, "minecraft:wither", 1.0);
                    }
                    Harm::Attributes => self.send_mob_attributes(id),
                    Harm::Convert(at) => self.convert_mob(id, at),
                    Harm::Zombify => self.zombify_mob(id),
                    Harm::Jumped(from) => self.jumped(id, from),
                }
            }
            // The list keeps its room for the next tick.
            if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                mob.harms = harms;
            }
        }
    }

    /// `Mob.convertTo` by the conversion `at` of its species: another takes the place of the
    /// creature `id`, with what was its own.
    fn convert_mob(&mut self, id: i32, at: usize) {
        let uuid = self.random_uuid();
        let next = self.last_entity_id + 1;
        let Some(mob) = self.mobs().get(id).filter(|mob| !mob.dead()) else {
            return;
        };
        let Some(conversion) = mob.species.conversions().get(at) else {
            return;
        };
        let mut new = mob.converted(conversion.into, next, uuid);
        self.last_entity_id = next;
        if let Some(draws) = conversion.draws {
            let special = self.special_difficulty(new.position);
            draws(&mut new, &mut self.entities.random, special);
        }
        let silent = new.tag("Silent").and_then(Tag::as_int).unwrap_or(0) != 0;
        let block = new.position.map(|c| c.floor() as i32);
        self.add_entity(new);
        self.remove_entities(&[id]);
        if !silent {
            self.level_event(conversion.event, block, 0);
        }
    }

    /// `finishConversion` of a piglin or a hoglin: a zombie of its kind takes its place, sick.
    fn zombify_mob(&mut self, id: i32) {
        let uuid = self.random_uuid();
        let next = self.last_entity_id + 1;
        let Some(mob) = self.mobs().get(id).filter(|mob| !mob.dead()) else {
            return;
        };
        let Some(into) = mob.zombified() else {
            return;
        };
        let sound = match mob.species.kind {
            EntityType::HOGLIN => SoundEvent::ENTITY_HOGLIN_CONVERTED_TO_ZOMBIFIED,
            EntityType::PIGLIN_BRUTE => SoundEvent::ENTITY_PIGLIN_BRUTE_CONVERTED_TO_ZOMBIFIED,
            _ => SoundEvent::ENTITY_PIGLIN_CONVERTED_TO_ZOMBIFIED,
        };
        // `PiglinAi.cancelAdmiring`: a piglin drops what it holds in its other hand; a brute,
        // which admires nothing, keeps it.
        let mut old = mob.clone();
        let held = old.piglin().then(|| old.offhand()).flatten();
        if held.is_some() {
            old.set_offhand(None);
        }
        let new = old.converted(into, next, uuid);
        let (at, source) = (mob.position, mob.species.category.sound_source());
        self.creature_sound(id, at, i32::from(sound.id()), source, (1.0, 1.0));
        self.last_entity_id = next;
        self.add_entity(new);
        self.remove_entities(&[id]);
        if let Some(stack) = held {
            self.spawn_item(at, stack);
        }
        self.add_mob_effect(next, MobEffect::NAUSEA, Instance::new(200, 0));
    }

    /// Where the creature `id` is heard from, and as what.
    fn heard_from(&self, id: i32) -> Option<([f64; 3], Category)> {
        let mobs = self.mobs();
        let mob = mobs.get(id)?;
        Some((mob.position, mob.species.category))
    }

    fn harm_mob(&mut self, id: i32, kind: &str, damage: f32) -> bool {
        let kind = DAMAGE_TYPE.registry.id(kind);
        kind.is_some_and(|kind| self.hurt_mob(id, kind, damage, None))
    }

    /// `causeFallDamage`, by the attributes of the creature: what Jump Boost adds is in them.
    fn fall_of_mob(&mut self, id: i32, distance: f64, on: blazerod_data::BlockState) {
        // `fall_damage_immune`: the birds, and the breeze, which is heard to land.
        let landing = self.mobs().get(id).filter(|mob| mob.is_breeze());
        if let Some((mob, at)) = landing.map(|mob| (mob, mob.position))
            && distance > 3.0
        {
            let source = mob.species.category.sound_source();
            let sound = i32::from(SoundEvent::ENTITY_BREEZE_LAND.id());
            self.creature_sound(id, at, sound, source, (1.0, 1.0));
        }
        let immune = |mob: &Mob| {
            mob.species.lays.is_some()
                || mob.is_breeze()
                || mob.is_blaze()
                || mob.is_ghast()
                || mob.is_wither()
                || mob.is_dragon()
                || mob.magma()
        };
        if self.mobs().get(id).is_some_and(immune) {
            return;
        }
        let Some((kind, distance, modifier)) = fall_on(on, distance) else {
            return;
        };
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let safe = mob.value("minecraft:safe_fall_distance", 3.0, [-1024.0, 1024.0]);
        let multiplier = mob.value("minecraft:fall_damage_multiplier", 1.0, [0.0, 100.0]);
        let damage = fall_amount(distance, modifier, safe, multiplier);
        let Some((at, category)) = self.heard_from(id) else {
            return;
        };
        if damage <= 0 {
            return;
        }
        let [small, big] = category.fall_sounds();
        let sound = i32::from(if damage > 4 { big } else { small }.id());
        let source = category.sound_source();
        self.creature_sound(id, at, sound, source, (1.0, 1.0));
        // `playBlockFallSound`.
        let [x, y, z] = at;
        let under = View::new(&self.chunks).state(cell([x, y - f64::from(0.2_f32), z]));
        if let Some(sound) = under.block().fall_sound() {
            let (volume, pitch) = (sound.volume * 0.5, sound.pitch * 0.75);
            self.creature_sound(id, at, sound.event, source, (volume, pitch));
        }
        self.harm_mob(id, kind, damage as f32);
    }

    /// `lavaHurt`, with its hiss.
    fn lava_on_mob(&mut self, id: i32) {
        if !self.harm_mob(id, "minecraft:lava", 4.0) {
            return;
        }
        if let Some((at, category)) = self.heard_from(id) {
            let pitch = 2.0 + self.entities.random.next_float() * 0.4;
            let sound = i32::from(SoundEvent::ENTITY_GENERIC_BURN.id());
            self.creature_sound(id, at, sound, category.sound_source(), (0.4, pitch));
        }
    }
}

#[cfg(test)]
mod tests;
