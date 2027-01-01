//! What a witch shows and throws (`Witch.performRangedAttack`, and the client side of
//! `Witch.aiStep`).

use blazerod_data::{EntityType, Item, MobEffect, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_protocol::play::entity::{EquipmentSlot, SetEquipment};
use blazerod_protocol::play::item::ItemStack;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use crate::arrow::spread;
use crate::inventory::{Slot, Stack, read_slot, wire_stack};
use crate::mob::{Mob, News};
use crate::thrown::Thrown;

/// `rangedAttackUncertainty`.
const UNCERTAINTY: f32 = 8.0;
/// The entity event of the purple sparks.
const SPARKS: i8 = 15;

impl Game {
    pub(super) fn witch_news(&mut self, id: i32, news: News) {
        match news {
            News::Raises(pitch) => {
                self.show_hand(id);
                if let Some(pitch) = pitch {
                    self.witch_sound(id, SoundEvent::ENTITY_WITCH_DRINK, pitch);
                }
            }
            News::Swallowed => self.show_hand(id),
            News::Sparkles => {
                let event = EntityEvent {
                    entity_id: id,
                    event: SPARKS,
                };
                self.send_to_viewers(id, &Clientbound::EntityEvent(event));
            }
            News::Throws(player) => self.throw_potion(id, player),
        }
    }

    /// Tells those who see `id` what its main hand holds now.
    pub(super) fn show_hand(&mut self, id: i32) {
        self.show_worn(id, "mainhand", EquipmentSlot::MainHand);
    }

    /// Tells those who see `id` what it holds at `name`, which is their `slot`.
    pub(super) fn show_worn(&mut self, id: i32, name: &str, slot: EquipmentSlot) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let held = match mob.tag("equipment") {
            Some(Tag::Compound(worn)) => worn.get(name).map(read_slot),
            _ => None,
        };
        let shown = match held {
            Some(Slot::Stack(stack)) => {
                let shown = std::sync::Arc::new(wire_stack(&stack));
                std::sync::Arc::unwrap_or_clone(crate::game::equipment::for_others(&shown))
            }
            _ => ItemStack::EMPTY,
        };
        let packet = Clientbound::SetEquipment(SetEquipment {
            entity_id: VarInt(id),
            slots: vec![(slot, shown)],
        });
        self.send_to_viewers(id, &packet);
    }

    fn witch_sound(&mut self, id: i32, sound: SoundEvent, pitch: f32) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (at, source) = (mob.position, mob.species.category.sound_source());
        self.creature_sound(id, at, i32::from(sound.id()), source, (1.0, pitch));
    }

    /// The potion for the state the target is in, lobbed at where it is going.
    pub(super) fn throw_potion(&mut self, id: i32, player: i32) {
        let Some(playing) = self.players.get(&player) else {
            return;
        };
        // Vanilla adds the velocity the server holds for the target, which does not follow a
        // player's walk: nothing is led.
        let [tx, ty, tz] = playing.player.position;
        let eye = ty + f64::from(playing.size().eye);
        let health = playing.player.health;
        let has = |effect| playing.player.effects.get(effect).is_some();
        let [slowed, poisoned, weakened] = [
            has(MobEffect::SLOWNESS),
            has(MobEffect::POISON),
            has(MobEffect::WEAKNESS),
        ];
        let uuid = self.random_uuid();
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        if mob.drinks() {
            return;
        }
        let [x, y, z] = mob.position;
        let from_eye = y + mob.eye_height();
        let (east, south) = (tx - x, tz - z);
        let up = eye - f64::from(1.1_f32) - y;
        let far = (east * east + south * south).sqrt();
        let potion = if far >= 8.0 && !slowed {
            "slowness"
        } else if health >= 8.0 && !poisoned {
            "poison"
        } else if far <= 3.0 && !weakened && mob.ai.random.next_float() < 0.25 {
            "weakness"
        } else {
            "harming"
        };
        let pitch = (!mob.silent()).then(|| 0.8 + mob.ai.random.next_float() * 0.4);
        let owner = mob.uuid;

        let components = crate::mob::potion_components(potion);
        let mut entry = Compound::new();
        entry.insert("id", Tag::String(Item::SPLASH_POTION.name().into()));
        entry.insert("components", Tag::Compound(components));
        let stack = Stack::new(Item::SPLASH_POTION, 1, entry);
        self.last_entity_id += 1;
        let from = [x, from_eye - f64::from(0.1_f32), z];
        let kind = EntityType::SPLASH_POTION;
        let mut thrown = Thrown::new(self.last_entity_id, uuid, kind, from, stack);
        let aim = [east, up + far * 0.2, south];
        let power = if far <= 2.0 { 0.45 } else { 0.75 };
        thrown.launch(spread(aim, power, UNCERTAINTY, &mut self.entities.random));
        (thrown.owner, thrown.owner_id) = (Some(owner), id);
        self.add_entity(thrown);
        if let Some(pitch) = pitch {
            self.witch_sound(id, SoundEvent::ENTITY_WITCH_THROW, pitch);
        }
    }
}
