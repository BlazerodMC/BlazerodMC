//! The modifiers which what is held and worn gives to the attributes of a player
//! (`LivingEntity.collectEquipmentChanges`). Transient: the file does not keep them.

use std::collections::HashSet;

use blazerod_data::Item;
use blazerod_data::{Attribute, ModifierOperation};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;

use super::{Player, identifier, number};
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::{enchantment, tool};

/// `EquipmentSlot.VALUES` as far as a player has them, in vanilla's order.
pub(crate) const EQUIPMENT: [&str; 6] = ["mainhand", "offhand", "feet", "legs", "chest", "head"];
/// The places of the feet and the head in [`EQUIPMENT`].
pub(crate) const FEET_SLOT: usize = 2;
pub(crate) const HEAD_SLOT: usize = 5;

/// One modifier of an attribute, by operation as [`ModifierOperation`] numbers them.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Modifier {
    pub(crate) attribute: Attribute,
    pub(crate) id: Identifier,
    pub(crate) operation: usize,
    pub(crate) amount: f64,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Equipped {
    /// The stacks whose modifiers apply, in the order of [`EQUIPMENT`].
    was: [Slot; 6],
    /// In the order they were applied: one identifier at most for each attribute.
    pub(super) modifiers: Vec<Modifier>,
    /// The level of Soul Speed of the boots, read when they change.
    soul_speed: Option<i32>,
}

fn operation(operation: ModifierOperation) -> usize {
    match operation {
        ModifierOperation::AddValue => 0,
        ModifierOperation::AddMultipliedBase => 1,
        ModifierOperation::AddMultipliedTotal => 2,
    }
}

/// `ItemStack.isBroken`: it gives nothing any more.
fn broken(stack: &Stack) -> bool {
    stack
        .durability()
        .is_some_and(|(damage, max)| damage >= max)
}

/// An entry of the `attribute_modifiers` of a stack as `Entry.CODEC` reads it, if it applies in
/// `slot`; `Err` if vanilla would refuse the whole component.
fn written(entry: &Tag, slot: &str) -> Result<Option<Modifier>, ()> {
    let Tag::Compound(entry) = entry else {
        return Err(());
    };
    let attribute = entry.get("type").and_then(identifier).ok_or(())?;
    let attribute = Attribute::from_name(attribute.as_str()).ok_or(())?;
    let id = entry.get("id").and_then(identifier).ok_or(())?;
    let amount = entry.get("amount").and_then(number).ok_or(())?;
    let operation = match entry.get("operation") {
        Some(Tag::String(name)) => {
            let name = name.to_string_lossy();
            super::attributes::OPERATIONS
                .iter()
                .position(|op| name == *op)
        }
        _ => None,
    };
    let group = match entry.get("slot") {
        None => "any".to_owned(),
        Some(Tag::String(group)) => group.to_string_lossy(),
        Some(_) => return Err(()),
    };
    let modifier = Modifier {
        attribute,
        id,
        operation: operation.ok_or(())?,
        amount,
    };
    Ok(enchantment::in_group(&group, slot).then_some(modifier))
}

/// Those of the component of the stack, else of its item.
fn of_component(stack: &Stack, slot: &str) -> Vec<Modifier> {
    match stack.patch("attribute_modifiers") {
        Some(None) => return Vec::new(),
        // One that cannot be read leaves the item's, as `tool` does.
        Some(Some(Tag::List(list))) => {
            let read: Result<Vec<_>, ()> = list.iter().map(|e| written(e, slot)).collect();
            if let Ok(read) = read {
                return read.into_iter().flatten().collect();
            }
        }
        _ => {}
    }
    let defaults = stack.kind.item.defaults().attribute_modifiers.iter();
    defaults
        .filter(|one| enchantment::in_group(one.slot, slot))
        .filter_map(|one| {
            Some(Modifier {
                attribute: one.attribute,
                id: Identifier::parse(one.id).ok()?,
                operation: operation(one.operation),
                amount: one.amount,
            })
        })
        .collect()
}

/// A `minecraft:attribute` effect of an enchantment (`EnchantmentAttributeEffect.getModifier`).
fn enchanted(effect: &Compound, level: i32, slot: &str) -> Option<Modifier> {
    let attribute = effect.get("attribute").and_then(identifier)?;
    let id = effect.get("id").and_then(identifier)?;
    let Some(Tag::String(name)) = effect.get("operation") else {
        return None;
    };
    let name = name.to_string_lossy();
    Some(Modifier {
        attribute: Attribute::from_name(attribute.as_str())?,
        id: Identifier::parse(&format!("{}/{slot}", id.as_str())).ok()?,
        operation: super::attributes::OPERATIONS
            .iter()
            .position(|op| name == *op)?,
        amount: f64::from(enchantment::at_level(effect.get("amount")?, level)?),
    })
}

/// `ItemStack.forEachModifier`: the component, then the enchantments.
fn modifiers_of(stack: &Stack, slot: &str) -> Vec<Modifier> {
    let mut modifiers = of_component(stack, slot);
    for (name, level) in tool::enchantments(Some(stack)) {
        let Some(definition) = enchantment::definition(name) else {
            continue;
        };
        if !enchantment::works_in(&definition, slot) {
            continue;
        }
        let effects = enchantment::effects(&definition, "minecraft:attributes");
        modifiers.extend(effects.iter().filter_map(|effect| match effect {
            Tag::Compound(effect) => enchanted(effect, level, slot),
            _ => None,
        }));
    }
    modifiers
}

impl Equipped {
    /// Removes those of the identifiers of `gone`. A file may hold thousands of them.
    fn remove(&mut self, gone: &[Modifier]) {
        let gone: HashSet<_> = gone.iter().map(|m| (m.attribute, &m.id)).collect();
        self.modifiers
            .retain(|m| !gone.contains(&(m.attribute, &m.id)));
    }

    /// Takes the stacks now in [`EQUIPMENT`]: those of the slots which changed are removed, then
    /// those of what is there now are added. Whether a modifier went or came.
    fn update(&mut self, now: [&Slot; 6]) -> bool {
        let changed: [bool; 6] = std::array::from_fn(|i| self.was[i] != *now[i]);
        let mut touched = false;
        for (index, slot) in EQUIPMENT.into_iter().enumerate() {
            if let (true, Slot::Stack(stack)) = (changed[index], &self.was[index]) {
                let gone = modifiers_of(stack, slot);
                touched |= !gone.is_empty();
                self.remove(&gone);
            }
        }
        for (index, slot) in EQUIPMENT.into_iter().enumerate() {
            if !changed[index] {
                continue;
            }
            self.was[index] = now[index].clone();
            if index == FEET_SLOT {
                let stack = match now[index] {
                    Slot::Stack(stack) if stack.count > 0 && !broken(stack) => Some(stack),
                    _ => None,
                };
                let level = tool::enchantment(stack, "minecraft:soul_speed");
                self.soul_speed = (level > 0).then_some(level);
            }
            let Slot::Stack(stack) = now[index] else {
                continue;
            };
            if stack.count <= 0 || broken(stack) {
                continue;
            }
            // The last of an identifier counts.
            let mut new = modifiers_of(stack, slot);
            let mut seen = HashSet::new();
            new.reverse();
            new.retain(|m| seen.insert((m.attribute, m.id.clone())));
            new.reverse();
            touched |= !new.is_empty();
            self.remove(&new);
            self.modifiers.append(&mut new);
        }
        touched
    }
}

/// The identifier of what Soul Speed gives.
const SOUL_SPEED: &str = "minecraft:enchantment.soul_speed";

impl Player {
    /// The level of Soul Speed of the boots, as last taken into account, unless broken.
    pub(crate) fn soul_speed_level(&self) -> Option<i32> {
        self.equipped.soul_speed
    }

    /// Whether what Soul Speed gives applies.
    pub(crate) fn quickened(&self) -> bool {
        let mut modifiers = self.equipped.modifiers.iter();
        modifiers.any(|one| one.id.as_str() == SOUL_SPEED)
    }

    /// Takes what Soul Speed of `level` gives, or takes it off. Whether an attribute changed.
    pub(crate) fn set_soul_speed(&mut self, level: Option<i32>) -> bool {
        let Ok(id) = Identifier::parse(SOUL_SPEED) else {
            return false;
        };
        let quick = level.map(|level| 0.0405_f32 + 0.0105 * (level - 1) as f32);
        let wanted: Vec<Modifier> = quick
            .into_iter()
            .flat_map(|quick| {
                [
                    (Attribute::MOVEMENT_SPEED, f64::from(quick)),
                    (Attribute::MOVEMENT_EFFICIENCY, 1.0),
                ]
            })
            .map(|(attribute, amount)| Modifier {
                attribute,
                id: id.clone(),
                operation: 0,
                amount,
            })
            .collect();
        let has: Vec<&Modifier> = self
            .equipped
            .modifiers
            .iter()
            .filter(|m| m.id == id)
            .collect();
        if has.into_iter().eq(wanted.iter()) {
            return false;
        }
        self.equipped.modifiers.retain(|m| m.id != id);
        self.equipped.modifiers.extend(wanted);
        self.recompute_attributes();
        true
    }

    /// `stopLocationBasedEffects` of the stack which was in the `Inventory` slot `slot`: its
    /// modifiers go. Whether it was equipped.
    pub(crate) fn lose_modifiers(&mut self, slot: usize, stack: &Stack) -> bool {
        let Some(index) = (0..6).find(|&index| self.equipment_slot(index) == slot) else {
            return false;
        };
        self.equipped.remove(&modifiers_of(stack, EQUIPMENT[index]));
        self.recompute_attributes();
        true
    }

    /// `removeModifier` of one which equipment gave. What is computed from it follows
    /// with the next edit of the attributes.
    pub(crate) fn drop_worn_modifier(&mut self, name: &str, id: &Identifier) {
        let worn = &mut self.equipped.modifiers;
        worn.retain(|m| m.attribute.name() != name || m.id != *id);
    }

    /// The `Inventory` slot of the equipment slot `index` of [`EQUIPMENT`].
    pub(crate) fn equipment_slot(&self, index: usize) -> usize {
        match index {
            0 => usize::from(self.selected_slot),
            1 => OFFHAND,
            _ => 34 + index,
        }
    }

    /// Whether `item` is in the slot of [`EQUIPMENT`] `index`, as last taken into account.
    pub(crate) fn wears(&self, index: usize, item: Item) -> bool {
        matches!(&self.equipped.was[index], Slot::Stack(stack) if stack.kind.item == item)
    }

    /// Applies the modifiers of what is now held and worn. Whether an attribute may have changed.
    pub(crate) fn refresh_equipment(&mut self) -> bool {
        let read;
        let inventory = match &self.moved {
            Some(inventory) => &**inventory,
            None => {
                read = self.inventory();
                &read
            }
        };
        let mut equipped = std::mem::take(&mut self.equipped);
        let now = std::array::from_fn(|index| {
            let slot = inventory.slots.get(self.equipment_slot(index));
            slot.unwrap_or(&Slot::Empty)
        });
        let changed = equipped.update(now);
        self.equipped = equipped;
        if changed {
            self.recompute_attributes();
        }
        changed
    }
}
