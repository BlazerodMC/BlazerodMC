//! The saddle of a pig or a strider (`mobInteract` of both, `Equippable.equipOnTarget`,
//! `Mob.attemptToShearEquipment`): put on, sat on, and taken off with shears.

use blazerod_data::{Item, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{EquipmentSlot, SetEquipment};
use blazerod_protocol::play::item::ItemStack;

use super::super::Game;
use super::super::drops::DEFAULT_PICKUP_DELAY;
use crate::entity_data::SHIFT;
use crate::game::equipment::for_others;
use crate::inventory::{Stack, item_tagged, wire_stack};
use crate::mob::Mob;

/// The chance of a guaranteed drop (`DropChances.PRESERVE_ITEM_THRESHOLD` and over).
const GUARANTEED: f32 = 2.0;

impl Mob {
    pub(crate) fn saddled(&self) -> bool {
        self.equipped("saddle").is_some()
    }
}

impl Game {
    /// What `id` does to the strider `target` with what the hand holds, if that is anything to
    /// its saddle. Whether it was.
    pub(super) fn tend_saddle(
        &mut self,
        id: i32,
        target: i32,
        offhand: bool,
        stack: Option<&Stack>,
    ) -> bool {
        let Some((mob, taken)) = self
            .mobs()
            .get(target)
            .and_then(|mob| Some((mob, mob.saddle()?)))
        else {
            return false;
        };
        let (saddled, ridden, baby) = (mob.saddled(), !mob.riders.is_empty(), mob.baby());
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let sneaks = playing.body.data.flag(SHIFT);
        let slot = playing.hand_slot(offhand);
        let item = stack.map(|stack| stack.kind.item);
        let food = item.zip(mob.species.food);
        let food = food.is_some_and(|(item, tag)| item_tagged(item, tag));
        // `Entity.interact`, before what the strider itself does: not for who sneaks.
        if !sneaks
            && item == Some(Item::SHEARS)
            && saddled
            && !ridden
            && self.unsaddle(id, target, slot)
        {
            return true;
        }
        if !food && saddled && !ridden && !sneaks {
            self.board_mob(id, target);
            return true;
        }
        let Some(stack) = stack else {
            return false;
        };
        if stack.kind.item != Item::SADDLE || saddled || baby {
            return false;
        }
        self.put_saddle(target, stack, taken.sound);
        self.use_up(id, slot);
        self.swing_arm_of_all(id, offhand);
        true
    }

    fn put_saddle(&mut self, target: i32, stack: &Stack, sound: SoundEvent) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
            return;
        };
        let mut entry = stack.entry();
        entry.insert("count", Tag::Int(1));
        mob.set_equipped("saddle", Some(entry));
        let mut chances = match mob.tag("drop_chances") {
            Some(Tag::Compound(chances)) => chances.clone(),
            _ => Compound::new(),
        };
        chances.insert("saddle", Tag::Float(GUARANTEED));
        mob.set_tag("drop_chances", Tag::Compound(chances));
        self.show_saddle(target, Some(stack));
        self.saddle_sound(target, sound);
    }

    /// `shearItem`. One which is cursed to stay only comes off in creative.
    fn unsaddle(&mut self, id: i32, target: i32, slot: usize) -> bool {
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let creative = playing.player.abilities.instabuild;
        let Some(mob) = self.entities.store.get_mut::<Mob>(target) else {
            return false;
        };
        let Some(saddle) = mob.equipped("saddle") else {
            return false;
        };
        let bound = crate::tool::enchantments(Some(&saddle))
            .iter()
            .any(|(name, _)| *name == "minecraft:binding_curse");
        if bound && !creative {
            return false;
        }
        mob.set_equipped("saddle", None);
        let [x, y, z] = mob.position;
        // Where a rider sits.
        let at = [x, y + mob.seat_height(), z];
        self.damage_item(id, slot, 1);
        let mut item = self.new_item(at, saddle);
        item.pickup_delay = DEFAULT_PICKUP_DELAY;
        self.add_item(item);
        self.show_saddle(target, None);
        self.saddle_sound(target, SoundEvent::ITEM_SADDLE_UNEQUIP);
        true
    }

    fn show_saddle(&mut self, target: i32, stack: Option<&Stack>) {
        let shown = match stack {
            Some(stack) => {
                let shown = std::sync::Arc::new(wire_stack(stack));
                std::sync::Arc::unwrap_or_clone(for_others(&shown))
            }
            None => ItemStack::EMPTY,
        };
        let packet = Clientbound::SetEquipment(SetEquipment {
            entity_id: VarInt(target),
            slots: vec![(EquipmentSlot::Saddle, shown)],
        });
        self.send_to_viewers(target, &packet);
    }

    fn saddle_sound(&mut self, target: i32, sound: SoundEvent) {
        let Some(mob) = self.mobs().get(target) else {
            return;
        };
        let (at, source) = (mob.position, mob.species.category.sound_source());
        self.creature_sound(target, at, i32::from(sound.id()), source, (1.0, 1.0));
    }
}
