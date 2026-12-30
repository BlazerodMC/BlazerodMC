//! Putting on what is worn (`Equippable.swapWithEquipmentSlot`) and its sound
//! (`LivingEntity.onEquipItem`). Vanilla sounds what a player sets in an armor or off hand slot
//! (`Slot.setByPlayer`) and what goes to the hand itself (`setItemSlot`): the right click, a
//! click, a creative slot, the off hand key. What goes through `Inventory.setItem` or `add` is
//! silent: the off hand key over a slot of the screen, `/give`, a pick up, a respawn.

use blazerod_nbt::Tag;
use blazerod_world::save::GameType;

use super::eating::{PLAYERS_SOURCE, compound, consumable, name_of, sound_id};
use super::{Game, Playing};
use crate::inventory::{Slot, Stack};
use crate::player::number;

/// The `Inventory` slots of what is worn and of the off hand, by the `slot` of `equippable`.
const WORN: [(&str, usize); 5] = [
    ("feet", 36),
    ("legs", 37),
    ("chest", 38),
    ("head", 39),
    ("offhand", 40),
];

const GENERIC: &str = "minecraft:item.armor.equip_generic";

/// What `equippable` says of a stack which a player can put on.
pub(super) struct Equippable {
    pub(super) swappable: bool,
    /// May be put on a player by a dispenser.
    dispensable: bool,
    /// `None` for a sound given inline, which is not played.
    sound: Option<String>,
}

pub(super) fn equippable(stack: &Stack) -> Option<Equippable> {
    stack.kind.equips.as_ref()?;
    match stack.patch("equippable") {
        None => {
            let item = stack.kind.item.defaults();
            Some(Equippable {
                swappable: item.swappable,
                // No item which a player wears says otherwise.
                dispensable: true,
                sound: item.equip_sound.map(str::to_owned),
            })
        }
        Some(set) => compound(set).map(|one| Equippable {
            swappable: one
                .get("swappable")
                .and_then(number)
                .is_none_or(|v| v != 0.0),
            dispensable: one
                .get("dispensable")
                .and_then(number)
                .is_none_or(|v| v != 0.0)
                && one.get("allowed_entities").is_none_or(names_players),
            sound: match one.get("equip_sound") {
                None => Some(GENERIC.to_owned()),
                set @ Some(Tag::String(_)) => name_of(set),
                Some(_) => None,
            },
        }),
    }
}

/// Whether `allowed_entities` names the player. A tag is not looked into.
fn names_players(allowed: &Tag) -> bool {
    let player = |name: &Tag| name_of(Some(name)).as_deref() == Some("minecraft:player");
    match allowed {
        Tag::List(names) => names.iter().any(player),
        name => player(name),
    }
}

/// The slot of a player where a dispenser may put `stack` on.
pub(super) fn dispensed_slot(stack: &Stack) -> Option<usize> {
    equippable(stack).filter(|one| one.dispensable)?;
    let equips = stack.kind.equips.as_deref();
    let found = WORN.into_iter().find(|&(name, _)| equips == Some(name));
    found.map(|(_, slot)| slot)
}

impl Playing {
    /// What [`Self::heard_equipping`] compares with.
    pub(super) fn worn_stacks(&mut self) -> [Slot; 5] {
        let inventory = self.player.inventory_mut();
        WORN.map(|(_, slot)| inventory.slots[slot].clone())
    }

    /// `onEquipItem` for what was put on since `before`: another stack, in the slot it is made
    /// for.
    pub(super) fn heard_equipping(&mut self, before: &[Slot; 5]) {
        if self.player.game_mode == GameType::Spectator {
            return;
        }
        for ((name, slot), before) in WORN.into_iter().zip(before) {
            let Slot::Stack(now) = &self.player.inventory_mut().slots[slot] else {
                continue;
            };
            if matches!(before, Slot::Stack(before) if before.kind == now.kind)
                || now.kind.equips.as_deref() != Some(name)
            {
                continue;
            }
            let sound = equippable(now).and_then(|one| one.sound);
            if let Some(event) = sound.as_deref().and_then(sound_id) {
                self.equip_sounds.push(event);
            }
        }
    }

    /// The right click with what can be put on: it changes places with what is worn there, one
    /// item of a stack. Refused over the curse of binding, or over the same item.
    pub(super) fn swap_equipment(&mut self, offhand: bool) {
        if self.player.game_mode == GameType::Spectator {
            return;
        }
        let hand = self.hand_slot(offhand);
        let Slot::Stack(held) = self.player.inventory_mut().slots[hand].clone() else {
            return;
        };
        // `Item.use` eats before it equips.
        let swaps = equippable(&held).is_some_and(|one| one.swappable);
        if !swaps || self.cooling_down(&held) || consumable(&held).is_some() {
            return;
        }
        let equips = held.kind.equips.as_deref();
        let Some((_, slot)) = WORN.into_iter().find(|&(name, _)| equips == Some(name)) else {
            return;
        };
        let creative = self.player.game_mode == GameType::Creative;
        let infinite = self.player.abilities.instabuild;
        let selected = self.player.selected_slot.into();
        let before = self.worn_stacks();
        let inventory = self.player.inventory_mut();
        let worn = inventory.slots[slot].clone();
        let kept = match &worn {
            Slot::Empty => false,
            Slot::Stack(worn) => (worn.kind.bound && !creative) || worn.kind == held.kind,
            Slot::Unreadable(_) => true,
        };
        if kept || !inventory.may_change(hand) || !inventory.may_change(slot) {
            return;
        }
        if held.count <= 1 {
            match worn {
                Slot::Stack(worn) => inventory.fill(hand, worn),
                // A creative player keeps what was put on.
                _ if !creative => inventory.slots[hand] = Slot::Empty,
                _ => {}
            }
            inventory.fill(slot, held);
        } else {
            let mut one = held;
            one.count = 1;
            if !infinite {
                inventory.take_one(hand);
            }
            inventory.fill(slot, one);
            if let Slot::Stack(mut old) = worn {
                inventory.add(&mut old, selected, infinite);
                if old.count > 0 {
                    self.drop_item(old, false);
                }
            }
        }
        self.body.equipment.touch();
        self.heard_equipping(&before);
    }
}

impl Game {
    /// Everyone near hears what the player `id` put on, the player too.
    pub(super) fn play_equip_sounds(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let at = playing.player.position;
        for event in std::mem::take(&mut playing.equip_sounds) {
            self.play_sound(None, at, event, PLAYERS_SOURCE, 1.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests;
