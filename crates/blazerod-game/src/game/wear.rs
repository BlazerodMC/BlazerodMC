//! How items wear out (`ItemStack.hurtAndBreak`): the tools used, and the armor hit
//! (`LivingEntity.doHurtEquipment`).

use blazerod_data::Item;
use blazerod_protocol::Identifier;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::EntityEvent;
use blazerod_worldgen::random::RandomSource;

use super::Game;
use super::equipment::hand;
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::player::{codec_int, identifier};
use crate::{enchantment, tool};

/// The `Inventory` slots of the armor, in the order vanilla hurts them: feet to head.
pub(super) const ARMOR: [usize; 4] = [36, 37, 38, 39];

/// `entityEventForEquipmentBreak` of the `Inventory` slot `slot`.
fn break_event(slot: usize) -> i8 {
    match slot {
        OFFHAND => 48,
        39 => 49,
        38 => 50,
        37 => 51,
        36 => 52,
        _ => 47,
    }
}

/// The stack after `amount` points of wear (`processDurabilityChange` without the creative rule,
/// then `applyDamage`): `None` if nothing changes. One which breaks has one item less.
fn worn(stack: &Stack, amount: i32, random: &mut dyn RandomSource) -> Option<Stack> {
    let (damage, max) = stack.durability()?;
    let mut amount = amount;
    if amount > 0 {
        let mut left = amount as f32;
        for (name, level) in tool::enchantments(Some(stack)) {
            left = enchantment::durability_change(name, level, stack.kind.item, left, random);
        }
        amount = left as i32;
    }
    if amount == 0 {
        return None;
    }
    // The sum of `int`s of vanilla wraps, and `setDamageValue` clamps what comes of it.
    let damage = damage.wrapping_add(amount).clamp(0, max);
    let mut after = stack.damaged(damage);
    if damage >= max {
        after.count -= 1;
    }
    Some(after)
}

/// The points an armor piece takes of a hit of `damage`.
fn of_hit(damage: f32) -> i32 {
    (damage / 4.0).max(1.0) as i32
}

/// The most types a `damage_resistant` is read with: as many as there are.
const MOST_TYPES: usize = blazerod_data::synced::DAMAGE_TYPE.registry.entries.len();

/// Whether the armor piece is worn down by a hit of the type `kind`: an `equippable` with
/// `damage_on_hurt`, on a stack which the type can hurt (`damage_resistant`).
fn hurt_by(stack: &Stack, kind: u16) -> bool {
    let defaults = stack.kind.item.defaults();
    let wears = match stack.patch("equippable") {
        None => defaults.equippable.is_some() && defaults.damage_on_hurt,
        Some(None) => false,
        Some(Some(written)) => match written {
            blazerod_nbt::Tag::Compound(data) => {
                let written = data.get("damage_on_hurt").and_then(codec_int);
                written.is_none_or(|value| value != 0)
            }
            _ => false,
        },
    };
    let resisted = |set: &str| match set.strip_prefix('#') {
        Some(tag) => super::damage::tagged(kind, tag),
        None => {
            let id = blazerod_data::synced::DAMAGE_TYPE.registry.id(set);
            id == Some(kind)
        }
    };
    let resistant = match stack.patch("damage_resistant") {
        None => defaults.damage_resistant.is_some_and(resisted),
        Some(None) => false,
        Some(Some(blazerod_nbt::Tag::Compound(data))) => match data.get("types") {
            // Counted before anything is read: this happens at each hit. A list longer than the
            // types there are, which only a made up stack has, is read as that of the item.
            Some(blazerod_nbt::Tag::List(sets)) if sets.len() > MOST_TYPES => {
                defaults.damage_resistant.is_some_and(resisted)
            }
            Some(blazerod_nbt::Tag::String(set)) => resisted(&set.to_string_lossy()),
            Some(blazerod_nbt::Tag::List(sets)) => sets
                .iter()
                .filter_map(identifier)
                .any(|id: Identifier| resisted(id.as_str())),
            _ => false,
        },
        Some(Some(_)) => false,
    };
    wears && !resistant
}

/// Whether the item tag or item `set` holds `item`.
pub(crate) fn item_in(set: &str, item: Item) -> bool {
    let Some(tag) = set.strip_prefix('#') else {
        return Item::from_name(set) == Some(item);
    };
    let tags = blazerod_data::synced::TAGS
        .iter()
        .find(|t| t.registry == "minecraft:item");
    let ids = tags.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
    ids.is_some_and(|t| t.1.contains(&item.id()))
}

impl Game {
    /// `ItemStack.hurtAndBreak` of the stack in the `Inventory` slot `slot` of `id`, equipped or
    /// held. Creative players wear nothing out.
    pub(super) fn damage_item(&mut self, id: i32, slot: usize, amount: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.player.abilities.instabuild {
            return;
        }
        let Some(Slot::Stack(stack)) = playing.player.inventory_mut().slots.get(slot) else {
            return;
        };
        let Some(after) = worn(stack, amount, &mut self.loot.level) else {
            return;
        };
        let broke = after.count < stack.count;
        let before = broke.then(|| stack.clone());
        playing.player.inventory_mut().slots[slot] = match after.count > 0 {
            true => Slot::Stack(after),
            false => Slot::Empty,
        };
        playing.body.equipment.touch();
        // `onEquippedItemBroken`, before the slot is sent: the client takes the particles from
        // the stack it still has. The modifiers go at once, before the rest of the hit.
        if let Some(broken) = before {
            playing.lose_modifiers(slot, &broken);
            let packet = Clientbound::EntityEvent(EntityEvent {
                entity_id: id,
                event: break_event(slot),
            });
            self.show_to_viewers_and_self(id, packet);
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        // `containerMenu.broadcastChanges`: the owner is told too.
        if ARMOR.contains(&slot) {
            let now = playing.player.inventory_mut().slots[slot].clone();
            playing
                .body
                .equipment
                .send_changed(slot, &now, &mut playing.out);
        } else {
            playing.body.equipment.resend(hand(slot));
        }
    }

    /// `doHurtEquipment` of the armor in `slots` for a hit of `damage` of the type `kind`.
    pub(super) fn wear_armor(&mut self, id: i32, kind: u16, damage: f32, slots: &[usize]) {
        if damage <= 0.0 {
            return;
        }
        for &slot in slots {
            let Some(playing) = self.players.get_mut(&id) else {
                return;
            };
            let hurt = match playing.player.inventory_mut().slots.get(slot) {
                Some(Slot::Stack(stack)) => hurt_by(stack, kind),
                _ => false,
            };
            if hurt {
                self.damage_item(id, slot, of_hit(damage));
            }
        }
    }
}

#[cfg(test)]
mod tests;
