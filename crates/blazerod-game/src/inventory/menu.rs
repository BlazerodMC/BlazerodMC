//! Clicks in the player inventory (`AbstractContainerMenu.doClick`, `InventoryMenu.quickMoveStack`,
//! `ArmorSlot`), replayed on the server's stacks: nothing the client says about the stacks is read.
//!
//! A click that drops hands the stacks back to the caller, who puts them in the world. The
//! crafting slots are in [`crafting`].
//!
//! Refused, without changing anything: gestures specific to bundles.

use crate::brewing;
use crate::furnace::{FUEL, FurnaceKind, INPUT, RESULT};
use crate::inventory::{ALL, item_tagged};
use blazerod_data::{Item, recipes};
use blazerod_protocol::play::serverbound::ContainerInput;

use super::{Inventory, MAIN_SLOTS, OFFHAND, SLOTS, Slot, Stack};

mod anvil;
mod cartography;
mod container;
mod crafting;
mod enchanting;
mod grindstone;
mod loom;
mod place;
mod property_sets;
mod smithing;
mod stonecutter;
mod trading;
pub(crate) use anvil::{Kept, hover_name};
pub(crate) use cartography::{Charts, MapFacts, PENDING, Post};
pub(crate) use crafting::BUILD_BUDGET;
use crafting::grid_of;
pub(super) use crafting::{GRIDS, Transmuted};
pub(crate) use enchanting::Offers;
pub(crate) use grindstone::{curse, levels};
#[cfg(test)]
pub(crate) use loom::NAMES_READ;
pub(crate) use place::Placed;
pub(crate) use property_sets::property_sets;
pub(super) use smithing::Smithed;
pub(crate) use stonecutter::{Bench, recipes_sent};
pub(crate) use trading::Trading;

/// Slots of `InventoryMenu`, and those of the armor and the off hand.
pub const MENU_SLOTS: usize = 46;
const CRAFTING: usize = 5;
/// Where the storage and the hotbar start in the menu of a crafting table.
const TABLE_STORAGE: usize = 10;
const TABLE_HOTBAR: usize = 37;
/// Outside the window.
const OUTSIDE: i16 = -999;
/// The `Inventory` slots of the armor, from feet to head, and the `slot` of `equippable`.
const ARMOR: [&str; 4] = ["feet", "legs", "chest", "head"];
const FEET: usize = 36;

/// What the player allows the menu to do.
#[derive(Debug, Clone, Copy)]
pub struct Clicker {
    pub selected: usize,
    /// In creative mode: the curse of binding does not hold.
    pub creative: bool,
    /// `hasInfiniteMaterials`: copy on middle click.
    pub infinite: bool,
}

/// The drag across several slots: a click to start it, one for each slot, one to end it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) enum Drag {
    #[default]
    Idle,
    UnderWay {
        share: Share,
        /// One bit per menu slot.
        slots: u128,
    },
}

/// What each slot of a drag receives.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Share {
    /// The cursor stack divided between them.
    Even,
    One,
    /// A full stack, for who has infinite materials.
    Stack,
}

impl Share {
    /// From the button of the click that starts the drag, whose bits 2 and 3 hold it.
    fn of(button: i8) -> Option<Self> {
        match button as u8 >> 2 & 3 {
            0 => Some(Self::Even),
            1 => Some(Self::One),
            2 => Some(Self::Stack),
            _ => None,
        }
    }
}

/// What a left or right click on a slot does.
enum Action {
    Nothing,
    /// So many items from the cursor into the slot.
    Place(i32),
    /// So many items from the slot onto the empty cursor.
    Take(i32),
    /// The two stacks change places.
    Swap,
    /// The slot's stack, of so many items, joins that of the cursor.
    Gather(i32),
}

/// What a stack which is taken counts as made.
fn made(stack: &Stack) -> (Item, i32) {
    (stack.kind.item, stack.count)
}

/// The slot of [`Inventory::slots`] shown by menu slot `menu`.
pub(crate) fn index(menu: usize) -> Option<usize> {
    match menu {
        0..CRAFTING => Some(SLOTS + menu),
        CRAFTING..9 => Some(39 - (menu - CRAFTING)),
        9..36 => Some(menu),
        36..45 => Some(menu - 36),
        45 => Some(OFFHAND),
        _ => None,
    }
}

/// The same for the menu of a crafting table (`CraftingMenu`): result, 3 × 3 grid, storage,
/// hotbar.
fn table_index(menu: usize) -> Option<usize> {
    match menu {
        0..TABLE_STORAGE => Some(GRIDS[1].result + menu),
        TABLE_STORAGE..TABLE_HOTBAR => Some(menu - TABLE_STORAGE + 9),
        TABLE_HOTBAR..MENU_SLOTS => Some(menu - TABLE_HOTBAR),
        _ => None,
    }
}

fn armor(slot: usize) -> Option<&'static str> {
    ARMOR.get(slot.checked_sub(FEET)?).copied()
}

/// A free slot, and the items of the stacks which are not full ([`Inventory::room`]).
#[derive(Debug)]
pub(crate) struct Room {
    free: bool,
    partial: Vec<Item>,
}

impl Room {
    /// Without it, nothing of a stack of `item` finds a place.
    pub(crate) fn may_take(&self, item: Item) -> bool {
        self.free || self.partial.contains(&item)
    }
}

impl Inventory {
    /// Replays a click on menu slot `slot`, already within its bounds. Returns what it drops.
    pub fn click(
        &mut self,
        slot: i16,
        button: i8,
        input: ContainerInput,
        who: Clicker,
    ) -> Vec<Stack> {
        let mut dropped = Vec::new();
        // The drag survives a cancelled click as it does a completed one.
        if !self.transaction(|inventory| inventory.apply(slot, button, input, who, &mut dropped)) {
            dropped.clear();
        }
        dropped
    }

    /// Applies `change`, and undoes it if it returns false.
    pub(super) fn transaction(&mut self, change: impl FnOnce(&mut Self) -> bool) -> bool {
        let before = (self.slots.clone(), self.cursor.clone());
        let trading = self.trades().then(|| self.trading.clone());
        let thrown = self.thrown.len();
        self.charts.left = false;
        let done = change(self);
        if !done {
            (self.slots, self.cursor) = before;
            if let Some(trading) = trading {
                self.trading = trading;
            }
            self.thrown.truncate(thrown);
        } else {
            for grid in &GRIDS {
                let left = self.charts.left && grid.result == GRIDS[crafting::CARTOGRAPHY].result;
                if !left && self.slots[grid.cells.clone()] != before.0[grid.cells.clone()] {
                    self.refresh_result(grid);
                }
            }
        }
        done
    }

    /// Empties the inventory and returns what is to be thrown, in the order of
    /// `Inventory.dropAll`; a stack with the curse of vanishing is destroyed.
    pub fn take_all(&mut self) -> Vec<Stack> {
        let mut taken = Vec::new();
        // The main slots, then the equipment: off hand, feet, legs, chest, head.
        for slot in (0..MAIN_SLOTS).chain([OFFHAND, 36, 37, 38, 39]) {
            let Some(stack) = self.movable(slot).cloned() else {
                continue;
            };
            let emptied = self.transaction(|inventory| {
                inventory.add_count(slot, -stack.count);
                true
            });
            if emptied && !stack.kind.vanishes {
                taken.push(stack);
            }
        }
        taken
    }

    /// The stack of the held slot, or one item of it, to be dropped
    /// (`Inventory.removeFromSelected`).
    pub fn take_held(&mut self, selected: usize, all: bool) -> Option<Stack> {
        let held = self.movable(selected)?;
        let count = if all { held.count } else { 1 };
        let taken = held.with_count(count);
        let done = self.transaction(|inventory| {
            inventory.add_count(selected, -count);
            true
        });
        done.then_some(taken)
    }

    /// The menu closes (`AbstractContainerMenu.removed`): the cursor stack goes back into storage,
    /// and what does not fit is returned, to be dropped.
    pub fn put_back(&mut self, selected: usize) -> Option<Stack> {
        let mut stack = self.cursor.take()?;
        (!self.place_back(&mut stack, selected)).then_some(stack)
    }

    /// For a save, which has no field for the cursor: puts its stack away, false if not all of it
    /// fits and the rest is on the cursor.
    ///
    /// Like [`Self::put_back`], then into the off hand or an armor slot that accepts it.
    pub(crate) fn stow(&mut self, selected: usize) -> bool {
        let Some(stack) = self.cursor.take() else {
            return true;
        };
        self.cursor = self.stash(stack, selected);
        self.cursor.is_none()
    }

    /// Into storage, else into the off hand or an armor slot that accepts it: what finds no room
    /// is returned.
    fn stash(&mut self, mut stack: Stack, selected: usize) -> Option<Stack> {
        if self.place_back(&mut stack, selected) {
            return None;
        }
        for slot in [OFFHAND, 39, 38, 37, FEET] {
            if self.slots[slot] == Slot::Empty
                && self.may_place(slot, &stack)
                && stack.count <= self.max_in(slot, &stack)
            {
                self.slots[slot] = Slot::Stack(stack);
                return None;
            }
        }
        Some(stack)
    }

    /// False for a click to be canceled.
    fn apply(
        &mut self,
        slot: i16,
        button: i8,
        input: ContainerInput,
        who: Clicker,
        dropped: &mut Vec<Stack>,
    ) -> bool {
        use ContainerInput as Input;
        if input == Input::QuickCraft {
            self.drag(slot, button, who);
            return true;
        }
        // Another click during a drag only abandons it.
        if self.drag != Drag::Idle {
            self.drag = Drag::Idle;
            return true;
        }
        let menu = usize::try_from(slot).ok();
        match (input, menu) {
            (Input::Pickup | Input::QuickMove, _) if !matches!(button, 0 | 1) => {}
            // Outside the window: the whole cursor stack, or one item of it.
            (Input::Pickup | Input::QuickMove, _) if slot == OUTSIDE => {
                if let Some(mut carried) = self.cursor.take() {
                    let count = if button == 0 { carried.count } else { 1 };
                    dropped.push(carried.with_count(count));
                    carried.count -= count;
                    self.cursor = (carried.count > 0).then_some(carried);
                }
            }
            // The drop key over the result: all of it, with its cost.
            (Input::Throw, Some(menu))
                if self.cursor.is_none() && self.slot_at(menu).and_then(grid_of).is_some() =>
            {
                if let Some(grid) = self.slot_at(menu).and_then(grid_of) {
                    self.throw_result(grid, button == 1, who, dropped);
                }
            }
            // The drop key over a slot: one item, or the stack.
            (Input::Throw, Some(menu)) if self.cursor.is_none() => {
                if let Some(slot) = self.slot_at(menu) {
                    let amount = if button == 0 { 1 } else { self.count(slot) };
                    dropped.extend(self.remove(slot, amount, i32::MAX, who));
                }
            }
            (Input::Pickup, Some(menu)) => {
                if let Some(slot) = self.slot_at(menu) {
                    self.touched(slot);
                    self.pickup(slot, button == 0, who);
                }
            }
            (Input::QuickMove, Some(menu)) => self.quick_move(menu, who),
            (Input::Swap, Some(menu)) if matches!(button, 0..9 | 40) => {
                if let Some(target) = self.slot_at(menu) {
                    self.swap(target, button as usize, who, dropped);
                }
            }
            (Input::Clone, Some(menu)) if who.infinite && self.cursor.is_none() => {
                if let Some(stack) = self.slot_at(menu).and_then(|slot| self.movable(slot)) {
                    let mut stack = stack.clone();
                    // `safeClone` of the result: a new map of its own, nothing used up.
                    let drawn = [crafting::CARTOGRAPHY, crafting::TABLE];
                    if drawn
                        .map(|grid| Some(GRIDS[grid].result))
                        .contains(&self.slot_at(menu))
                    {
                        stack = self.draw_up(stack);
                    }
                    self.cursor = Some(stack.with_count(stack.kind.max));
                }
            }
            (Input::PickupAll, Some(menu)) => self.pickup_all(menu, button, who),
            _ => {}
        }
        true
    }

    /// The slot of [`Self::slots`] shown by menu slot `menu` of the open window.
    pub(crate) fn slot_at(&self, menu: usize) -> Option<usize> {
        if self.container_len() > 0 {
            container::index(self.container_len(), menu)
        } else if let Some(Bench::Stonecutter(_)) = self.bench {
            stonecutter::index(menu)
        } else if let Some(Bench::Smithing { .. }) = self.bench {
            smithing::index(menu)
        } else if let Some(Bench::Loom(_)) = self.bench {
            loom::index(menu)
        } else if let Some(Bench::Grindstone { .. }) = self.bench {
            grindstone::index(menu)
        } else if let Some(Bench::Cartography) = self.bench {
            cartography::index(menu)
        } else if let Some(Bench::Anvil(_)) = self.bench {
            anvil::index(menu)
        } else if let Some(Bench::Enchanting(_)) = self.bench {
            enchanting::index(menu)
        } else if self.trades() {
            trading::index(menu)
        } else if self.bench.is_some() {
            table_index(menu)
        } else {
            index(menu)
        }
    }

    /// Uses up one item of the stack of `slot`. False, changing nothing, if it cannot move.
    pub(crate) fn take_one(&mut self, slot: usize) -> bool {
        self.transaction(|inventory| {
            if inventory.fixed(slot) {
                return false;
            }
            let Slot::Stack(stack) = &mut inventory.slots[slot] else {
                return false;
            };
            stack.count -= 1;
            if stack.count <= 0 {
                inventory.slots[slot] = Slot::Empty;
            }
            true
        })
    }

    /// Puts `stack` in place of the one of `slot`, unless it may not change.
    pub(crate) fn replace(&mut self, slot: usize, stack: Stack) -> bool {
        self.transaction(|inventory| {
            if inventory.fixed(slot) {
                return false;
            }
            inventory.set(slot, Some(stack));
            true
        })
    }

    /// Puts `stack` into the empty `slot`, which [`Self::take_one`] has just emptied.
    pub(crate) fn fill(&mut self, slot: usize, stack: Stack) {
        self.transaction(|inventory| {
            inventory.set(slot, Some(stack));
            true
        });
    }

    /// Whether what the slot holds may be changed.
    pub(crate) fn may_change(&self, slot: usize) -> bool {
        !self.fixed(slot)
    }

    /// An unreadable slot, or one from a field of another type, never moves.
    pub(super) fn fixed(&self, slot: usize) -> bool {
        let locked = self.locked.checked_shr(slot as u32).unwrap_or(0) & 1 != 0;
        locked || matches!(self.slots[slot], Slot::Unreadable(_))
    }

    /// The stack of the slot, if it can move.
    fn movable(&self, slot: usize) -> Option<&Stack> {
        match &self.slots[slot] {
            Slot::Stack(stack) if !self.fixed(slot) => Some(stack),
            _ => None,
        }
    }

    fn count(&self, slot: usize) -> i32 {
        match &self.slots[slot] {
            Slot::Stack(stack) => stack.count,
            _ => 0,
        }
    }

    /// Which slot of the open furnace `slot` is.
    fn furnace_slot(&self, slot: usize) -> Option<usize> {
        self.furnace?;
        slot.checked_sub(ALL)
    }

    /// Which slot of the open brewing stand `slot` is.
    fn brewing_slot(&self, slot: usize) -> Option<usize> {
        slot.checked_sub(ALL).filter(|_| self.brewing)
    }

    fn may_place(&self, slot: usize, stack: &Stack) -> bool {
        let fits = armor(slot).is_none_or(|name| stack.kind.equips.as_deref() == Some(name));
        // `FurnaceFuelSlot` and `FurnaceResultSlot`.
        let furnace = match self.furnace_slot(slot) {
            Some(FUEL) => FurnaceKind::is_fuel(stack) || stack.kind.item == Item::BUCKET,
            Some(RESULT) => false,
            _ => true,
        };
        let input = slot.checked_sub(GRIDS[crafting::SMITHY].cells.start);
        let smithed = match input {
            Some(place @ 0..smithing::RESULT) if slot < ALL => {
                smithing::takes(place, stack.kind.item)
            }
            _ => true,
        };
        let input = slot.checked_sub(GRIDS[crafting::LOOM].cells.start);
        let woven = match input {
            Some(place @ 0..loom::RESULT) if slot < ALL => loom::takes(place, stack),
            _ => true,
        };
        // `PotionSlot`, `IngredientsSlot` and `FuelSlot` of `BrewingStandMenu`.
        let brewed = match self.brewing_slot(slot) {
            Some(0..brewing::BOTTLES) => recipes::is_brewing_input(stack.kind.item),
            Some(brewing::INGREDIENT) => recipes::is_brewing_reagent(stack.kind.item),
            Some(brewing::FUEL) => brewing::is_fuel(stack),
            _ => true,
        };
        let ground = !GRIDS[crafting::GRIND].cells.contains(&slot) || grindstone::takes(stack);
        let lapis = slot != GRIDS[crafting::ENCHANT].cells.start + enchanting::LAPIS
            || stack.kind.item == blazerod_data::Item::LAPIS_LAZULI;
        let input = slot.checked_sub(GRIDS[crafting::CARTOGRAPHY].cells.start);
        let charted = match input {
            Some(cartography::MAP) => stack.kind.map.is_some(),
            Some(cartography::ADDITION) => cartography::is_addition(stack.kind.item),
            _ => true,
        };
        // `PaymentSlot` of `BeaconMenu`.
        let paid = !self.beacon
            || slot != ALL
            || item_tagged(stack.kind.item, "minecraft:beacon_payment_items");
        let special = charted && furnace && smithed && woven && ground && brewed && lapis && paid;
        // `ShulkerBoxSlot`.
        let nested = self.boxed
            && (ALL..ALL + crate::container::SLOTS).contains(&slot)
            && crate::container::is_shulker_box(stack.kind.item);
        // `CrafterSlot`: nothing goes into a slot turned off.
        let off = self.crafter.zip(slot.checked_sub(ALL));
        let off = off.is_some_and(|(disabled, at)| at < 9 && disabled & 1 << at != 0);
        !self.fixed(slot) && grid_of(slot).is_none() && fits && special && !nested && !off
    }

    fn may_pickup(&self, slot: usize, who: Clicker) -> bool {
        let bound = armor(slot).is_some()
            && !who.creative
            && self.movable(slot).is_some_and(|stack| stack.kind.bound);
        let unpaid = slot == GRIDS[crafting::ANVIL].result && !self.may_forge();
        !self.fixed(slot) && !bound && !unpaid
    }

    fn max_in(&self, slot: usize, stack: &Stack) -> i32 {
        let bucket = self.furnace_slot(slot) == Some(FUEL) && stack.kind.item == Item::BUCKET;
        let bottle = matches!(self.brewing_slot(slot), Some(0..brewing::BOTTLES));
        // One item is enchanted at a time.
        let enchanted = slot == GRIDS[crafting::ENCHANT].cells.start;
        let payment = self.beacon && slot == ALL;
        if armor(slot).is_some() || bucket || bottle || enchanted || payment {
            1
        } else {
            stack.kind.max
        }
    }

    fn set(&mut self, slot: usize, stack: Option<Stack>) {
        self.slots[slot] = match stack {
            Some(stack) if stack.count > 0 => Slot::Stack(stack),
            _ => Slot::Empty,
        };
    }

    fn add_count(&mut self, slot: usize, count: i32) {
        if let Slot::Stack(stack) = &mut self.slots[slot] {
            stack.count += count;
            if stack.count <= 0 {
                self.slots[slot] = Slot::Empty;
            }
        }
    }

    /// `Slot.safeInsert` from the cursor.
    fn insert(&mut self, slot: usize, amount: i32) {
        let Some(mut carried) = self.cursor.clone() else {
            return;
        };
        if !self.may_place(slot, &carried) {
            return;
        }
        let room = self.max_in(slot, &carried) - self.count(slot);
        let moved = amount.min(carried.count).min(room);
        if moved <= 0 {
            return;
        }
        match self.movable(slot) {
            None => self.set(slot, Some(carried.with_count(moved))),
            Some(there) if there.same(&carried) => self.add_count(slot, moved),
            Some(_) => return,
        }
        carried.count -= moved;
        self.cursor = (carried.count > 0).then_some(carried);
    }

    /// `Slot.tryRemove`.
    fn remove(&mut self, slot: usize, amount: i32, max: i32, who: Clicker) -> Option<Stack> {
        if !self.may_pickup(slot, who) {
            return None;
        }
        let stack = self.movable(slot)?;
        // `allowModification`: what cannot be put back there is taken whole.
        if !self.may_place(slot, stack) && max < stack.count {
            return None;
        }
        let moved = amount.min(max).min(stack.count);
        let taken = (moved > 0).then(|| stack.with_count(moved))?;
        self.add_count(slot, -moved);
        Some(taken)
    }

    /// Left (`primary`) or right click on a slot.
    fn pickup(&mut self, slot: usize, primary: bool, who: Clicker) {
        match self.click_action(slot, primary, who) {
            Action::Nothing => {}
            Action::Place(amount) => self.insert(slot, amount),
            Action::Take(amount) => {
                self.draw_up_result(slot);
                self.cursor = self.remove(slot, amount, i32::MAX, who);
                let taken = self.cursor.as_ref().map(made);
                self.after_take(slot, taken, who);
            }
            Action::Swap => {
                if let Some(there) = self.movable(slot).cloned() {
                    let held = self.cursor.replace(there);
                    self.set(slot, held);
                }
            }
            Action::Gather(amount) => {
                let Some(mut held) = self.cursor.clone() else {
                    return;
                };
                let room = held.kind.max - held.count;
                if let Some(taken) = self.remove(slot, amount, room, who) {
                    held.count += taken.count;
                    self.cursor = Some(held);
                    self.after_take(slot, Some(made(&taken)), who);
                }
            }
        }
    }

    /// Chosen from what the slot and the cursor hold, changing nothing.
    fn click_action(&self, slot: usize, primary: bool, who: Clicker) -> Action {
        let whole_or_one = |held: &Stack| if primary { held.count } else { 1 };
        match (&self.slots[slot], &self.cursor) {
            // A bundle would swallow a stack or give one back, which is refused: the one on the
            // cursor by a left click on something or a right click on nothing, the one in the slot
            // by a left click with a stack or a right click without.
            (there, Some(held)) if held.kind.bundle && primary != (*there == Slot::Empty) => {
                Action::Nothing
            }
            (Slot::Stack(there), held) if there.kind.bundle && primary == held.is_some() => {
                Action::Nothing
            }
            (Slot::Empty, Some(held)) => Action::Place(whole_or_one(held)),
            (Slot::Empty, None) => Action::Nothing,
            // An unreadable stack among them.
            _ if !self.may_pickup(slot, who) => Action::Nothing,
            // Half, rounded up, but a crafted result comes whole.
            (Slot::Stack(there), None) if primary || grid_of(slot).is_some() => {
                Action::Take(there.count)
            }
            (Slot::Stack(there), None) => Action::Take((there.count + 1) / 2),
            (Slot::Stack(there), Some(held)) if self.may_place(slot, held) && there.same(held) => {
                Action::Place(whole_or_one(held))
            }
            (Slot::Stack(_), Some(held))
                if self.may_place(slot, held) && held.count <= self.max_in(slot, held) =>
            {
                Action::Swap
            }
            // The slot would not take it, or it would have been placed above.
            (Slot::Stack(there), Some(held)) if there.same(held) => Action::Gather(there.count),
            _ => Action::Nothing,
        }
    }

    /// Shift-click: as in vanilla, repeats as long as the slot keeps the same item.
    fn quick_move(&mut self, menu: usize, who: Clicker) {
        let Some(slot) = self.slot_at(menu) else {
            return;
        };
        if !self.may_pickup(slot, who) {
            return;
        }
        while let Some(item) = self.quick_move_once(menu, slot, who) {
            if self
                .movable(slot)
                .is_none_or(|stack| stack.kind.item != item)
            {
                break;
            }
        }
    }

    /// `InventoryMenu.quickMoveStack`: the moved item, if something was moved.
    fn quick_move_once(
        &mut self,
        menu: usize,
        slot: usize,
        who: Clicker,
    ) -> Option<blazerod_data::Item> {
        self.draw_up_result(slot);
        let mut moving = self.movable(slot)?.clone();
        let count = moving.count;
        let equips = moving.kind.equips.as_deref();
        let worn = ARMOR.iter().position(|&name| equips == Some(name));
        let table = self.bench == Some(Bench::Table);
        // The destinations, as menu slots.
        let grid = grid_of(slot);
        let container = self.container_len();
        let destination = match worn.map(|feet| FEET + feet) {
            // `AbstractFurnaceMenu.quickMoveStack`: what cooks, else what burns, else between
            // the storage and the hotbar.
            _ if let Some(kind) = self.furnace => match menu {
                0..3 => 3..39,
                _ if kind.recipe(&self.slots[slot]).is_some() => INPUT..INPUT + 1,
                _ if FurnaceKind::is_fuel(&moving) => FUEL..FUEL + 1,
                3..30 => 30..39,
                _ => 3..30,
            },
            // `BrewingStandMenu.quickMoveStack`: a fuel to its slot and, if nothing of it goes
            // there, to the ingredient's; an ingredient and a bottle to theirs and nowhere else.
            _ if self.brewing => match menu {
                0..brewing::SLOTS => brewing::SLOTS..self.menu_len(),
                _ if brewing::is_fuel(&moving) => {
                    self.move_to(&mut moving, brewing::FUEL..brewing::FUEL + 1, false);
                    if moving.count < count {
                        // Nothing is moved again after this one.
                        self.set(slot, Some(moving));
                        return None;
                    }
                    if !recipes::is_brewing_reagent(moving.kind.item) {
                        return None;
                    }
                    brewing::INGREDIENT..brewing::INGREDIENT + 1
                }
                _ if recipes::is_brewing_reagent(moving.kind.item) => {
                    brewing::INGREDIENT..brewing::INGREDIENT + 1
                }
                _ if recipes::is_brewing_input(moving.kind.item) => 0..brewing::BOTTLES,
                5..32 => 32..41,
                32..41 => 5..32,
                _ => 5..41,
            },
            // `BeaconMenu.quickMoveStack`: a single payment to its slot, else between the
            // storage and the hotbar.
            _ if self.beacon => match menu {
                0 => 1..self.menu_len(),
                _ if self.slots[ALL] == Slot::Empty
                    && count == 1
                    && item_tagged(moving.kind.item, "minecraft:beacon_payment_items") =>
                {
                    0..1
                }
                1..28 => 28..37,
                _ => 1..28,
            },
            // `ChestMenu.quickMoveStack`: between the container and the inventory, which fills
            // from the end of the hotbar.
            _ if container > 0 && menu < container => container..self.menu_len(),
            _ if container > 0 => 0..container,
            // `StonecutterMenu.quickMoveStack`: what it cuts goes to the input and nowhere else.
            _ if let Some(Bench::Stonecutter(_)) = self.bench => match menu {
                stonecutter::INPUT | stonecutter::RESULT => {
                    stonecutter::STORAGE..stonecutter::SLOTS
                }
                _ if stonecutter::accepts(moving.kind.item) => {
                    stonecutter::INPUT..stonecutter::INPUT + 1
                }
                stonecutter::STORAGE..stonecutter::HOTBAR => {
                    stonecutter::HOTBAR..stonecutter::SLOTS
                }
                _ => stonecutter::STORAGE..stonecutter::HOTBAR,
            },
            // `ItemCombinerMenu.quickMoveStack`: into the inputs if one which is empty takes it.
            _ if let Some(Bench::Smithing { .. }) = self.bench => match menu {
                0..smithing::STORAGE => smithing::STORAGE..smithing::SLOTS,
                _ if self.wants_input(moving.kind.item) => 0..smithing::RESULT,
                smithing::STORAGE..smithing::HOTBAR => smithing::HOTBAR..smithing::SLOTS,
                _ => smithing::STORAGE..smithing::HOTBAR,
            },
            // `LoomMenu.quickMoveStack`: each input has what it takes, and nothing else.
            _ if let Some(Bench::Loom(_)) = self.bench => match menu {
                0..loom::STORAGE => loom::STORAGE..loom::SLOTS,
                _ if let Some(place) = self.loom_input(&moving) => place..place + 1,
                loom::STORAGE..loom::HOTBAR => loom::HOTBAR..loom::SLOTS,
                _ => loom::STORAGE..loom::HOTBAR,
            },
            // `GrindstoneMenu.quickMoveStack`: into the inputs while one is empty.
            _ if let Some(Bench::Grindstone { .. }) = self.bench => match menu {
                0..grindstone::STORAGE => grindstone::STORAGE..grindstone::SLOTS,
                _ if !self.grinding() => 0..grindstone::INPUTS,
                grindstone::STORAGE..grindstone::HOTBAR => grindstone::HOTBAR..grindstone::SLOTS,
                _ => grindstone::STORAGE..grindstone::HOTBAR,
            },
            // `CartographyTableMenu.quickMoveStack`: a map to its slot, what is added to one
            // to the other, and nothing else into either.
            _ if let Some(Bench::Cartography) = self.bench => match menu {
                0..cartography::STORAGE => cartography::STORAGE..cartography::SLOTS,
                _ if moving.kind.map.is_some() => cartography::MAP..cartography::ADDITION,
                _ if cartography::is_addition(moving.kind.item) => {
                    cartography::ADDITION..cartography::RESULT
                }
                cartography::STORAGE..cartography::HOTBAR => {
                    cartography::HOTBAR..cartography::SLOTS
                }
                _ => cartography::STORAGE..cartography::HOTBAR,
            },
            // `EnchantmentMenu.quickMoveStack`: lapis lazuli to its slot, else one of the
            // item to the empty input, and nothing between the storage and the hotbar.
            _ if let Some(Bench::Enchanting(_)) = self.bench => match menu {
                0..enchanting::STORAGE => enchanting::STORAGE..enchanting::SLOTS,
                _ if moving.kind.item == blazerod_data::Item::LAPIS_LAZULI => {
                    enchanting::LAPIS..enchanting::STORAGE
                }
                _ => 0..enchanting::LAPIS,
            },
            // `ItemCombinerMenu.quickMoveStack`: both inputs take anything, so nothing goes
            // between the storage and the hotbar.
            // `MerchantMenu.quickMoveStack`: the result and the price go to the storage,
            // which only moves to the hotbar and back.
            _ if self.trades() => match menu {
                0..trading::STORAGE => trading::STORAGE..trading::SLOTS,
                trading::STORAGE..trading::HOTBAR => trading::HOTBAR..trading::SLOTS,
                _ => trading::STORAGE..trading::HOTBAR,
            },
            _ if let Some(Bench::Anvil(_)) = self.bench => match menu {
                0..anvil::STORAGE => anvil::STORAGE..anvil::SLOTS,
                _ => 0..anvil::INPUTS,
            },
            _ if table && menu >= TABLE_STORAGE => 1..TABLE_STORAGE,
            _ if table => TABLE_STORAGE..MENU_SLOTS,
            _ if menu < 9 => 9..45,
            Some(armor) if self.slots[armor] == Slot::Empty => {
                let menu = CRAFTING + 39 - armor;
                menu..menu + 1
            }
            _ if equips == Some("offhand") && self.slots[OFFHAND] == Slot::Empty => 45..46,
            _ if menu < 36 => 36..45,
            _ if menu < 45 => 9..36,
            _ => 9..45,
        };
        // The result fills from the end of the hotbar.
        let back = match self.furnace {
            Some(_) => menu == RESULT,
            // An enchanting table also fills from the end of what it moves to.
            None => {
                let table = matches!(self.bench, Some(Bench::Enchanting(_)));
                let lapis = moving.kind.item == blazerod_data::Item::LAPIS_LAZULI;
                grid.is_some() || menu < container || table && (menu < enchanting::STORAGE || lapis)
            }
        };
        self.move_to(&mut moving, destination, back);
        // What the grid of a table takes nothing of goes between the storage and the hotbar.
        if table && menu >= TABLE_STORAGE && moving.count == count {
            let other = if menu < TABLE_HOTBAR {
                TABLE_HOTBAR..MENU_SLOTS
            } else {
                TABLE_STORAGE..TABLE_HOTBAR
            };
            self.move_to(&mut moving, other, false);
        }
        if moving.count == count {
            self.charts.left = slot == GRIDS[crafting::CARTOGRAPHY].result;
            return None;
        }
        let item = moving.kind.item;
        if let Some(grid) = grid {
            // What did not fit of a crafted stack is thrown.
            self.set(slot, None);
            // What moved counts as made. A stonecutter and a smithing table count, as vanilla
            // does, what is left of the stack: nothing when all of it moved.
            let left = [crafting::CUTTER, crafting::SMITHY]
                .iter()
                .any(|&one| GRIDS[one].result == grid.result);
            let counted = if left {
                moving.count
            } else {
                count - moving.count
            };
            let taken = Some((item, counted)).filter(|_| counted > 0);
            self.use_ingredients(grid, taken, who);
            if moving.count > 0 {
                self.thrown.push(moving);
            }
        } else {
            self.set(slot, Some(moving));
        }
        Some(item)
    }

    /// `moveItemStackTo`: first onto equal stacks, then into a single empty slot.
    fn move_to(&mut self, moving: &mut Stack, destination: std::ops::Range<usize>, back: bool) {
        let mut slots: Vec<usize> = destination.filter_map(|menu| self.slot_at(menu)).collect();
        if back {
            slots.reverse();
        }
        if moving.kind.stackable {
            for &slot in &slots {
                let Some(there) = self.movable(slot).filter(|there| there.same(moving)) else {
                    continue;
                };
                let room = self.max_in(slot, there) - there.count;
                let moved = moving.count.min(room);
                if moved > 0 {
                    self.add_count(slot, moved);
                    moving.count -= moved;
                }
            }
        }
        if moving.count == 0 {
            return;
        }
        let free = slots
            .into_iter()
            .find(|&slot| self.slots[slot] == Slot::Empty && self.may_place(slot, moving));
        if let Some(slot) = free {
            let moved = moving.count.min(self.max_in(slot, moving));
            self.set(slot, Some(moving.with_count(moved)));
            moving.count -= moved;
        }
    }

    /// `Inventory.add`: onto equal stacks (the held slot, the off hand, then the others), then into
    /// the first free slots; a damaged item only takes a free slot. Takes from `stack` what finds a
    /// place and returns the slots that changed, `None` if nothing was added. With `infinite`, what
    /// does not fit is consumed.
    pub fn add(
        &mut self,
        stack: &mut Stack,
        selected: usize,
        infinite: bool,
    ) -> Option<Vec<usize>> {
        let before = stack.count;
        let mut changed = Vec::new();
        if stack.kind.stackable {
            for slot in [selected, OFFHAND].into_iter().chain(0..FEET) {
                if stack.count == 0 {
                    break;
                }
                let Some(there) = self.movable(slot) else {
                    continue;
                };
                if !there.kind.stackable || !there.same(stack) {
                    continue;
                }
                let moved = stack.count.min(there.kind.max - there.count);
                if moved > 0 {
                    self.add_count(slot, moved);
                    stack.count -= moved;
                    changed.push(slot);
                }
            }
        }
        for slot in 0..FEET {
            if stack.count == 0 {
                break;
            }
            if self.slots[slot] == Slot::Empty && !self.fixed(slot) {
                let moved = stack.count.min(stack.kind.max);
                self.set(slot, Some(stack.with_count(moved)));
                stack.count -= moved;
                changed.push(slot);
            }
        }
        if infinite {
            stack.count = 0;
        }
        (stack.count < before).then_some(changed)
    }

    /// What [`Self::add`] could take something of, cheap to ask for many stacks.
    pub(crate) fn room(&self) -> Room {
        let free = (0..FEET).any(|slot| self.slots[slot] == Slot::Empty && !self.fixed(slot));
        let partial = (0..FEET)
            .chain([OFFHAND])
            .filter_map(|slot| self.movable(slot))
            .filter(|stack| stack.kind.stackable && stack.count < stack.kind.max)
            .map(|stack| stack.kind.item)
            .collect();
        Room { free, partial }
    }

    /// [`Self::add`] for the clicks: false if something remains.
    fn place_back(&mut self, stack: &mut Stack, selected: usize) -> bool {
        self.add(stack, selected, false);
        stack.count == 0
    }

    /// Keys 1 to 9 and F on slot `target`; `source` is the slot of the key.
    fn swap(&mut self, target: usize, source: usize, who: Clicker, dropped: &mut Vec<Stack>) {
        if target == source || self.fixed(source) || self.fixed(target) {
            return;
        }
        match (self.movable(source).cloned(), self.movable(target).cloned()) {
            (None, Some(_)) if self.may_pickup(target, who) => {
                self.draw_up_result(target);
                self.slots.swap(source, target);
                let taken = self.movable(source).map(made);
                self.after_take(target, taken, who);
            }
            (Some(from), there) if self.may_place(target, &from) => {
                if there.is_some() && !self.may_pickup(target, who) {
                    return;
                }
                let max = self.max_in(target, &from);
                if from.count <= max {
                    self.slots.swap(source, target);
                    return;
                }
                self.add_count(source, -max);
                self.set(target, Some(from.with_count(max)));
                // What the slot held goes back into the inventory, or drops.
                if let Some(mut there) = there {
                    self.add(&mut there, who.selected, who.infinite);
                    dropped.extend((there.count > 0).then_some(there));
                }
            }
            _ => {}
        }
    }

    /// Double-click: brings equal stacks back to the cursor, incomplete ones first.
    fn pickup_all(&mut self, menu: usize, button: i8, who: Clicker) {
        let Some(mut carried) = self.cursor.clone() else {
            return;
        };
        // `MerchantMenu.canTakeItemForPickAll`: a double click gathers from no slot.
        if self.trades() {
            return;
        }
        if self
            .slot_at(menu)
            .is_some_and(|slot| self.slots[slot] != Slot::Empty && self.may_pickup(slot, who))
        {
            return;
        }
        for pass in 0..2 {
            for step in 0..self.menu_len() {
                let menu = if button == 0 {
                    step
                } else {
                    self.menu_len() - 1 - step
                };
                let Some(slot) = self.slot_at(menu) else {
                    continue;
                };
                let max = carried.kind.max;
                let Some(there) = self.movable(slot) else {
                    continue;
                };
                // The results of a crafting grid, a stonecutter and a smithing table are not
                // gathered (`canTakeItemForPickAll`); the others are, as a taking.
                let gathers = [crafting::GRIND, crafting::ANVIL, crafting::LOOM]
                    .iter()
                    .any(|&grid| slot == GRIDS[grid].result);
                if grid_of(slot).is_some() && !gathers
                    || carried.count >= max
                    || !there.same(&carried)
                    || there.count > max
                    || (pass == 0 && there.count == max)
                {
                    continue;
                }
                let count = there.count;
                if let Some(taken) = self.remove(slot, count, max - carried.count, who) {
                    carried.count += taken.count;
                    self.after_take(slot, Some(made(&taken)), who);
                    // `Container.setChanged`: the next slot of the walk may be the result,
                    // which must not be that of inputs which have gone.
                    if let Some(grid) = GRIDS.iter().find(|grid| grid.cells.contains(&slot)) {
                        self.refresh_result(grid);
                    }
                }
            }
        }
        self.cursor = Some(carried);
    }

    /// A click of a drag: `button` carries the step (0 start, 1 slot, 2 end) and, at the start,
    /// the [`Share`]. A step that does not follow, or with nothing on the cursor, abandons it.
    fn drag(&mut self, slot: i16, button: i8, who: Clicker) {
        let drag = std::mem::take(&mut self.drag);
        if self.cursor.is_none() {
            return;
        }
        match (drag, button as u8 & 3) {
            (Drag::Idle, 0) => {
                if let Some(share) = Share::of(button)
                    && (share != Share::Stack || who.infinite)
                {
                    self.drag = Drag::UnderWay { share, slots: 0 };
                }
            }
            (Drag::UnderWay { share, mut slots }, 1) => {
                // A slot out of the window abandons the drag.
                let menu = usize::try_from(slot)
                    .ok()
                    .filter(|&menu| menu < self.menu_len());
                if let Some((menu, slot)) = menu.and_then(|menu| Some((menu, self.slot_at(menu)?)))
                {
                    if self.drag_takes(slot, share, slots.count_ones()) {
                        slots |= 1 << menu;
                    }
                    self.drag = Drag::UnderWay { share, slots };
                }
            }
            (Drag::UnderWay { share, slots }, 2) => self.drop_drag(share, slots, who),
            _ => {}
        }
    }

    /// `canItemQuickReplace` and `mayPlace`, for a drag that already has `chosen` slots.
    fn drag_takes(&mut self, slot: usize, share: Share, chosen: u32) -> bool {
        self.adopt_carried(slot);
        let Some(carried) = &self.cursor else {
            return false;
        };
        let replaces = self.slots[slot] == Slot::Empty
            || self
                .movable(slot)
                .is_some_and(|there| there.same(carried) && there.count <= carried.kind.max);
        replaces
            && self.may_place(slot, carried)
            && (share == Share::Stack || i64::from(carried.count) > i64::from(chosen))
    }

    /// Gives an equal stack of `slot` the [`Kind`] of the cursor, so that adding it again does not
    /// read them in full. Only a crafted result which does not stack has one of its own. Clicks
    /// can part the two again, so reading them costs as much as building one.
    fn adopt_carried(&mut self, slot: usize) {
        if let (Slot::Stack(there), Some(carried)) = (&mut self.slots[slot], &self.cursor)
            && carried.kind.max == 1
            && !there.same(carried)
            && there.kind == carried.kind
        {
            self.built += there.kind.weight;
            carried.kind.charge_as(&there.kind);
            there.kind = carried.kind.clone();
        }
    }

    /// The end of a drag over the menu slots of `slots`.
    fn drop_drag(&mut self, share: Share, slots: u128, who: Clicker) {
        let chosen: Vec<usize> = (0..self.menu_len())
            .filter(|menu| slots & (1 << menu) != 0)
            .filter_map(|menu| self.slot_at(menu))
            .collect();
        match *chosen.as_slice() {
            [] => {}
            // A single slot: an ordinary click, left or right, and none for a full stack.
            [slot] => {
                if share != Share::Stack {
                    self.pickup(slot, share == Share::Even, who);
                }
            }
            _ => self.share_out(&chosen, share),
        }
    }

    /// Gives its share of the cursor stack to each of `chosen` that still takes it.
    fn share_out(&mut self, chosen: &[usize], share: Share) {
        let Some(held) = self.cursor.clone() else {
            return;
        };
        let number = chosen.len() as u32;
        let portion = match share {
            Share::Even => held.count / number as i32,
            Share::One => 1,
            Share::Stack => held.kind.max,
        };
        // Each slot with its count before and after. There must still be enough on the cursor
        // for all of them.
        let counts: Vec<(usize, i32, i32)> = chosen
            .iter()
            .filter_map(|&slot| {
                if !self.drag_takes(slot, share, number - 1) {
                    return None;
                }
                let before = self.count(slot);
                let after = (before + portion).min(self.max_in(slot, &held));
                Some((slot, before, after))
            })
            .collect();
        let given: i32 = counts.iter().map(|(_, before, after)| after - before).sum();
        for (slot, _, after) in counts {
            self.set(slot, Some(held.with_count(after)));
        }
        let left = held.count - given;
        self.cursor = (left > 0).then(|| held.with_count(left));
    }
}

#[cfg(test)]
mod tests;
