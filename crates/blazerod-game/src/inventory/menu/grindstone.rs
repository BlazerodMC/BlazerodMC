//! The window of a grindstone (`GrindstoneMenu`): two inputs, the result, the storage and the
//! hotbar. Two stacks of an item are repaired into one, and what is put in alone or repaired
//! loses every enchantment but its curses.

use std::sync::Arc;

use blazerod_data::Item;
use blazerod_data::synced::{ENCHANTMENT, TAGS};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;

use super::anvil::worn_to;
use super::crafting::{GRIDS, GRIND};
use super::{Bench, Inventory, MENU_SLOTS, Slot, Stack};
use crate::enchantment::definition;
use crate::player::codec_int;

/// Its slots: the two inputs, the result, then the storage and the hotbar.
pub(super) const INPUTS: usize = 2;
pub(super) const RESULT: usize = 2;
pub(super) const STORAGE: usize = 3;
pub(super) const HOTBAR: usize = 30;
pub(super) const SLOTS: usize = 39;
const _: () = assert!(SLOTS < MENU_SLOTS);

/// The slot of [`Inventory::slots`] shown by menu slot `menu`.
pub(super) fn index(menu: usize) -> Option<usize> {
    match menu {
        0..INPUTS => Some(GRIDS[GRIND].cells.start + menu),
        RESULT => Some(GRIDS[GRIND].result),
        STORAGE..HOTBAR => Some(menu - STORAGE + 9),
        HOTBAR..SLOTS => Some(menu - HOTBAR),
        _ => None,
    }
}

/// Each enchantment of the component `name` of a stack, by name, with its level.
pub(crate) fn levels(stack: &Stack, name: &str) -> Vec<(String, i32)> {
    let Some(Tag::Compound(all)) = stack.component(name) else {
        return Vec::new();
    };
    let entries = all.iter().filter_map(|(key, value)| {
        let name = Identifier::parse(&key.to_string_lossy()).ok()?;
        let level = codec_int(value).filter(|level| (1..=255).contains(level))?;
        Some((name.as_str().to_owned(), level))
    });
    entries.collect()
}

/// The component `getEnchantmentsForCrafting` reads and writes.
pub(super) fn crafting_component(stack: &Stack) -> &'static str {
    if stack.kind.item.name() == "minecraft:enchanted_book" {
        "stored_enchantments"
    } else {
        "enchantments"
    }
}

fn enchanted(stack: &Stack) -> bool {
    !levels(stack, "enchantments").is_empty() || !levels(stack, "stored_enchantments").is_empty()
}

/// The inputs take what wears out or what is enchanted.
pub(super) fn takes(stack: &Stack) -> bool {
    stack.durability().is_some() || enchanted(stack)
}

pub(crate) fn curse(name: &str) -> bool {
    let tags = TAGS
        .iter()
        .find(|t| t.registry == ENCHANTMENT.registry.name);
    let curses = tags.and_then(|t| t.tags.iter().find(|t| t.0 == "minecraft:curse"));
    let id = ENCHANTMENT.registry.id(name);
    curses.is_some_and(|t| id.is_some_and(|id| t.1.contains(&id)))
}

/// `Enchantment.getMinCost`: `base` plus `per_level_above_first` for each level after the first.
fn min_cost(name: &str, level: i32) -> i32 {
    let Some(definition) = definition(name) else {
        return 0;
    };
    let Some(Tag::Compound(cost)) = definition.get("min_cost") else {
        return 0;
    };
    let number = |key| cost.get(key).and_then(codec_int).unwrap_or(0);
    let above = number("per_level_above_first").saturating_mul(level - 1);
    number("base").saturating_add(above)
}

/// What the experience of a taking is drawn from: the least cost of every enchantment of the
/// inputs which is no curse.
fn worth(stack: &Stack) -> i32 {
    let all = levels(stack, crafting_component(stack)).into_iter();
    let kept = all.filter(|(name, _)| !curse(name));
    kept.map(|(name, level)| min_cost(&name, level))
        .fold(0, i32::saturating_add)
}

/// `stack` with these enchantments, none being the default.
pub(super) fn with_levels(stack: &Stack, levels: &[(String, i32)]) -> Stack {
    let mut all = Compound::new();
    for (name, level) in levels {
        all.insert(name.as_str(), Tag::Int(*level));
    }
    let all = (!levels.is_empty()).then_some(Tag::Compound(all));
    stack.with_component(crafting_component(stack), all)
}

/// `transmuteCopy`: the same components on another item.
pub(super) fn transmuted(stack: &Stack, item: Item) -> Stack {
    let mut raw = stack.kind.raw.clone();
    raw.insert("id", Tag::String(item.name().into()));
    Stack::new(item, stack.count, raw)
}

/// `removeNonCursesFrom`: the curses stay, an enchanted book without any becomes a book, and
/// the repair cost is that of as many anvil uses as there are curses.
fn disenchanted(stack: &Stack) -> Stack {
    let mut curses = levels(stack, crafting_component(stack));
    curses.retain(|(name, _)| curse(name));
    let mut stack = with_levels(stack, &curses);
    if curses.is_empty() && stack.kind.item.name() == "minecraft:enchanted_book" {
        let book = Item::from_name("minecraft:book");
        if let Some(book) = book {
            stack = transmuted(&stack, book);
        }
    }
    let cost = curses
        .iter()
        .fold(0i32, |cost, _| cost.saturating_mul(2).saturating_add(1));
    stack.with_component("repair_cost", (cost != 0).then_some(Tag::Int(cost)))
}

/// `getDamageValue` and `getMaxDamage`, whether or not the stack is unbreakable.
pub(super) fn wear(stack: &Stack) -> (i32, i32) {
    let breakable = stack.with_component("unbreakable", None);
    breakable.durability().unwrap_or((0, 0))
}

/// `mergeItems`: `None` if the two make nothing.
fn merged(input: &Stack, additional: &Stack) -> Option<Stack> {
    if input.kind.item != additional.kind.item {
        return None;
    }
    let (damage, max) = wear(input);
    let (other_damage, other_max) = wear(additional);
    let durability = max.max(other_max);
    let bonus = durability.saturating_mul(5) / 100;
    let remaining = (max - damage)
        .saturating_add(other_max - other_damage)
        .saturating_add(bonus);
    let mut new = input.with_count(1);
    if input.durability().is_some() {
        let default = i32::from(input.kind.item.defaults().max_damage);
        let max = (durability != default).then_some(Tag::Int(durability));
        let damage = durability.saturating_sub(remaining).max(0);
        new = worn_to(&new.with_component("max_damage", max), damage).with_count(1);
    } else {
        // `ItemStack.matches`: two of one stack.
        if input.kind.max < 2 {
            return None;
        }
        if input.kind.raw.get("components") != additional.kind.raw.get("components") {
            return None;
        }
        new.count = 2;
    }
    let count = new.count;
    let mut all = levels(&new, crafting_component(&new));
    // Of the second input only the curses which the first lacks matter: the rest goes anyway.
    for (name, level) in levels(additional, crafting_component(additional)) {
        if curse(&name) && all.iter().all(|(other, _)| *other != name) {
            all.push((name, level));
        }
    }
    Some(disenchanted(&with_levels(&new, &all).with_count(count)))
}

/// `computeResult`.
fn computed(input: Option<&Stack>, additional: Option<&Stack>) -> Option<Stack> {
    if input
        .into_iter()
        .chain(additional)
        .any(|stack| stack.count > 1)
    {
        return None;
    }
    match (input, additional) {
        (Some(input), Some(additional)) => merged(input, additional),
        (Some(alone), None) | (None, Some(alone)) => {
            enchanted(alone).then(|| disenchanted(alone).with_count(alone.count))
        }
        (None, None) => None,
    }
}

impl Inventory {
    fn ground_input(&self, place: usize) -> Option<&Stack> {
        match &self.slots[GRIDS[GRIND].cells.start + place] {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        }
    }

    /// Whether both inputs hold something.
    pub(super) fn grinding(&self) -> bool {
        (0..INPUTS).all(|place| self.ground_input(place).is_some())
    }

    /// `createResult`.
    pub(super) fn refresh_grindstone(&mut self) {
        let open = matches!(self.bench, Some(Bench::Grindstone { .. }));
        let [input, additional] = [0, 1].map(|place| self.ground_input(place));
        let mut result = computed(input, additional).filter(|_| open);
        if let Some(result) = &mut result {
            let inputs = input.into_iter().chain(additional);
            self.built += inputs.map(|stack| stack.kind.weight).sum::<usize>();
            let source = self.ground_input(0).or(self.ground_input(1));
            if let Some(source) = source.map(|stack| Arc::clone(&stack.kind)) {
                result.kind.charge_as(&source);
            }
            if result.kind.max > 1 {
                self.adopt(result);
            }
        }
        self.set(GRIDS[GRIND].result, result);
    }

    /// `onTake` of the result: both inputs are used up, and their enchantments are worth
    /// experience.
    pub(super) fn grind(&mut self) {
        let inputs = [0, 1].map(|place| self.ground_input(place));
        let amount = inputs.into_iter().flatten().map(worth);
        let amount = amount.fold(0, i32::saturating_add);
        for slot in GRIDS[GRIND].cells.clone() {
            self.set(slot, None);
        }
        if let Some(Bench::Grindstone { taken }) = &mut self.bench {
            *taken = Some(amount);
        }
        self.refresh_grindstone();
    }

    /// What the enchantments of the result taken since the last call were worth, `None` if
    /// none was taken.
    pub(crate) fn take_ground(&mut self) -> Option<i32> {
        match &mut self.bench {
            Some(Bench::Grindstone { taken }) => taken.take(),
            _ => None,
        }
    }
}
