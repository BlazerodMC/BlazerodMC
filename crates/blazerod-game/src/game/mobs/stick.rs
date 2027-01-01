//! A stick with food on it (`FoodOnAStickItem.use`): a boost for the creature steered with it,
//! which wears it down to a fishing rod.

use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};

use super::super::Game;
use crate::inventory::{Slot, Stack};
use crate::mob::Mob;

/// `hurtAndConvertOnBreak`: a fishing rod with what the stick had, worn by nothing.
fn rod(stick: &Stack) -> Stack {
    let mut entry = stick.entry();
    entry.insert("id", Tag::String(Item::FISHING_ROD.name().into()));
    if let Some(Tag::Compound(components)) = entry.get("components") {
        let mut kept = Compound::new();
        for (key, value) in components.iter() {
            if key.to_string_lossy() != "minecraft:damage" {
                kept.insert(key.clone(), value.clone());
            }
        }
        entry.insert("components", Tag::Compound(kept));
    }
    Stack::new(Item::FISHING_ROD, 1, entry)
}

impl Game {
    /// A use of what is in the hand by who may be riding.
    pub(in crate::game) fn urge_on(&mut self, id: i32, offhand: bool) {
        let Some(mount) = self.steered_mob(id) else {
            return;
        };
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let slot = playing.hand_slot(offhand);
        let Some(stick) = playing.held(offhand) else {
            return;
        };
        let Some(taken) = self.mobs().get(mount).and_then(Mob::saddle) else {
            return;
        };
        if stick.kind.item != taken.stick {
            return;
        }
        if !self
            .entities
            .store
            .get_mut::<Mob>(mount)
            .is_some_and(Mob::boost)
        {
            return;
        }
        self.damage_item(id, slot, taken.wear);
        if let Some(playing) = self.players.get_mut(&id)
            && matches!(playing.player.inventory().slots[slot], Slot::Empty)
        {
            playing.player.inventory_mut().slots[slot] = Slot::Stack(rod(&stick));
            playing.body.equipment.refresh();
        }
        self.swing_arm_of_all(id, offhand);
    }
}
