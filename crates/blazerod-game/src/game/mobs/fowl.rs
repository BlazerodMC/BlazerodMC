//! What a bird asks of the game: the egg it lays, and the chicks of the ones which are thrown.

use blazerod_data::synced::CHICKEN_VARIANT;
use blazerod_data::{Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::drops::DEFAULT_PICKUP_DELAY;
use super::super::entities::ticks;
use super::super::movement::View;
use crate::entities::Entity;
use crate::inventory::Stack;
use crate::loot::Context;
use crate::mob::{BABY_AGE, CHICKEN, Mob, laying_wait};

/// One thrown egg in eight hatches, one hatching in thirty two gives four.
const HATCHES: i32 = 8;
const FOUR: i32 = 32;

impl Game {
    pub(in crate::game) fn lay_eggs(&mut self) {
        let due: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| mob.due_to_lay())
            // One which does not tick waits.
            .filter(|mob| {
                let chunk = [0, 2].map(|a| (mob.position[a].floor() as i32) >> 4);
                ticks(&self.chunks, &self.tickets, chunk)
            })
            .map(|mob| mob.id)
            .collect();
        for id in due {
            self.lay(id);
        }
    }

    /// The gift of the table, at its feet, with the pop of an egg if there was one.
    fn lay(&mut self, id: i32) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (at, Some(table)) = (mob.position, mob.species.lays) else {
            return;
        };
        let look = CHICKEN_VARIANT
            .registry
            .entries
            .get(usize::from(mob.variant));
        let context = Context {
            this_entity: true,
            chicken: look.copied(),
            ..Context::default()
        };
        let laid = self.roll_entity_loot(table, None, &context);
        let dropped = !laid.is_empty();
        for stack in laid {
            let mut item = self.new_item(at, stack);
            item.pickup_delay = DEFAULT_PICKUP_DELAY;
            self.add_item(item);
        }
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let random = &mut mob.ai.random;
        let pitch = dropped.then(|| (random.next_float() - random.next_float()) * 0.2 + 1.0);
        mob.egg_time = laying_wait(random);
        let source = mob.species.category.sound_source();
        if let Some(pitch) = pitch {
            let sound = i32::from(SoundEvent::ENTITY_CHICKEN_EGG.id());
            self.creature_sound(id, at, sound, source, (1.0, pitch));
        }
    }

    /// `ThrownEgg.onHit`: now and then chicks come of the egg `egg`, broken at `at`.
    pub(in crate::game) fn hatch(&mut self, egg: &Stack, at: [f64; 3], yaw: f32) {
        if self.entities.random.next_int_bounded(HATCHES) != 0 {
            return;
        }
        let four = self.entities.random.next_int_bounded(FOUR) == 0;
        let look = look_of(egg);
        for _ in 0..if four { 4 } else { 1 } {
            let uuid = self.random_uuid();
            self.last_entity_id += 1;
            let mut chick = Mob::new(&CHICKEN, self.last_entity_id, uuid, at);
            chick.set_age(BABY_AGE);
            chick.yaw = yaw;
            chick.variant = look.unwrap_or(chick.variant);
            let view = View::new(&self.chunks);
            if !chick.make_room_from(&view, &mut self.collider, [0.0; 2]) {
                break;
            }
            self.add_entity(Entity::from(chick));
        }
    }
}

/// The look the chicks of this egg have: the `chicken/variant` of the stack, else of its item.
fn look_of(egg: &Stack) -> Option<u16> {
    let rank = |name: &str| CHICKEN_VARIANT.registry.id(name);
    match egg.patch("chicken/variant") {
        Some(Some(Tag::String(name))) => {
            let name = name.to_string_lossy();
            match name.contains(':') {
                true => rank(&name),
                false => rank(&format!("minecraft:{name}")),
            }
        }
        Some(_) => None,
        None => rank(match egg.kind.item {
            Item::BROWN_EGG => "minecraft:warm",
            Item::BLUE_EGG => "minecraft:cold",
            _ => "minecraft:temperate",
        }),
    }
}

#[cfg(test)]
mod tests;
