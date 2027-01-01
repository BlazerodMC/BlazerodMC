//! The crafting grids, of the inventory and of the crafting table, and their results
//! (`ResultSlot`, `CraftingMenu.slotChangedCraftingGrid`,
//! `AbstractContainerMenu.clearContainer`).
//!
//! A result is a slot like the others, recomputed as soon as its grid changes. Nothing can be
//! put in it, and taking it, whole, uses up one item of each slot of the grid. The input and the
//! result of a stonecutter ([`super::stonecutter`]) are a grid of one cell.

use std::ops::Range;
use std::sync::{Arc, Weak};

use blazerod_data::Item;

use super::super::stack::Kind;
use super::{Bench, Clicker, Inventory, SLOTS, Slot, Stack};
use crate::crafting::craft_with;

/// How many results of transmutations are kept: all the colors of two boxes and more.
const KEPT: usize = 32;
/// What a player may have built in a tick before their next click waits for the following one, as
/// a weight of NBT ([`Kind::weight`]).
pub(crate) const BUILD_BUDGET: usize = 100_000;

/// The results of transmutations already built, each with the input it came from: copying a heavy
/// input costs milliseconds, and a client can change the grid 128 times in a tick.
#[derive(Debug, Clone, Default)]
pub(in crate::inventory) struct Transmuted(Vec<(Weak<Kind>, Arc<Kind>)>);

/// A cache does not count in the equality of two inventories.
impl PartialEq for Transmuted {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// A result slot and its grid, row by row.
#[derive(Debug)]
pub(in crate::inventory) struct Grid {
    pub result: usize,
    pub cells: Range<usize>,
    width: usize,
}

/// The 2 × 2 grid of `InventoryMenu`, the 3 × 3 one of `CraftingMenu`, then the inputs of
/// `StonecutterMenu`, `SmithingMenu`, `LoomMenu`, `GrindstoneMenu`, `AnvilMenu`,
/// `EnchantmentMenu` (which has no result: its place is kept empty), `CartographyTableMenu` and
/// `MerchantMenu`.
pub(in crate::inventory) const GRIDS: [Grid; 10] = [
    Grid {
        result: SLOTS,
        cells: SLOTS + 1..SLOTS + 5,
        width: 2,
    },
    Grid {
        result: SLOTS + 5,
        cells: SLOTS + 6..SLOTS + 15,
        width: 3,
    },
    Grid {
        result: SLOTS + 15,
        cells: SLOTS + 16..SLOTS + 17,
        width: 1,
    },
    Grid {
        result: SLOTS + 17,
        cells: SLOTS + 18..SLOTS + 21,
        width: 3,
    },
    Grid {
        result: SLOTS + 21,
        cells: SLOTS + 22..SLOTS + 25,
        width: 3,
    },
    Grid {
        result: SLOTS + 25,
        cells: SLOTS + 26..SLOTS + 28,
        width: 2,
    },
    Grid {
        result: SLOTS + 28,
        cells: SLOTS + 29..SLOTS + 31,
        width: 2,
    },
    Grid {
        result: SLOTS + 31,
        cells: SLOTS + 32..SLOTS + 34,
        width: 2,
    },
    Grid {
        result: SLOTS + 34,
        cells: SLOTS + 35..SLOTS + 37,
        width: 2,
    },
    Grid {
        result: SLOTS + 37,
        cells: SLOTS + 38..SLOTS + 40,
        width: 2,
    },
];
pub(super) const OWN: usize = 0;
pub(super) const TABLE: usize = 1;
pub(super) const CUTTER: usize = 2;
pub(super) const SMITHY: usize = 3;
pub(super) const LOOM: usize = 4;
pub(super) const GRIND: usize = 5;
pub(super) const ANVIL: usize = 6;
pub(super) const ENCHANT: usize = 7;
pub(super) const CARTOGRAPHY: usize = 8;
pub(super) const TRADE: usize = 9;

/// The grid whose result is shown by `slot`.
pub(super) fn grid_of(slot: usize) -> Option<&'static Grid> {
    GRIDS.iter().find(|grid| grid.result == slot)
}

impl Inventory {
    pub(in crate::inventory) fn refresh_result(&mut self, grid: &Grid) {
        if grid.result == GRIDS[CUTTER].result {
            return self.refresh_cut();
        }
        if grid.result == GRIDS[SMITHY].result {
            return self.refresh_smithing();
        }
        if grid.result == GRIDS[LOOM].result {
            return self.refresh_loom();
        }
        if grid.result == GRIDS[GRIND].result {
            return self.refresh_grindstone();
        }
        if grid.result == GRIDS[ANVIL].result {
            return self.refresh_anvil();
        }
        if grid.result == GRIDS[ENCHANT].result {
            return self.refresh_offers();
        }
        if grid.result == GRIDS[CARTOGRAPHY].result {
            return self.refresh_cartography();
        }
        if grid.result == GRIDS[TRADE].result {
            return self.refresh_trade();
        }
        let recipe = craft_with(
            grid.width,
            &self.slots[grid.cells.clone()],
            &self.charts.maps,
        );
        self.built += recipe.as_ref().map_or(0, |recipe| recipe.weight());
        let mut result = recipe.map(|recipe| {
            let Some((source, item, count)) = recipe.transmuted() else {
                return recipe.result();
            };
            let cache = &mut self.made.0;
            let at = cache.iter().position(|(input, made)| {
                made.item == item && std::ptr::eq(input.as_ptr(), Arc::as_ptr(&source.kind))
            });
            let made = match at {
                Some(at) => cache.remove(at),
                None => {
                    self.built += source.kind.weight;
                    // What came from an input which is gone is of no more use.
                    cache.retain(|(input, _)| input.strong_count() > 0);
                    if cache.len() == KEPT {
                        cache.remove(0);
                    }
                    (Arc::downgrade(&source.kind), recipe.result().kind)
                }
            };
            let kind = made.1.clone();
            // The last used are kept the longest.
            cache.push(made);
            Stack { count, kind }
        });
        // Nothing merges with a stack that does not stack, and comparing it costs its size.
        if let Some(result) = &mut result
            && result.kind.max > 1
        {
            self.adopt(result);
        }
        self.set(grid.result, result);
    }

    /// `Slot.onTake`, once what was taken from `slot` is where it goes: only a result, then
    /// empty, costs anything.
    pub(super) fn after_take(&mut self, slot: usize, taken: Option<(Item, i32)>, who: Clicker) {
        if let Some(grid) = grid_of(slot)
            && self.slots[slot] == Slot::Empty
        {
            self.use_ingredients(grid, taken, who);
        }
    }

    /// `ResultSlot.onTake`: one item of each grid slot is used up, and what it leaves behind takes
    /// its place, otherwise goes into the inventory (`Inventory.add`, which consumes what finds no
    /// room with infinite materials), otherwise is thrown.
    pub(super) fn use_ingredients(
        &mut self,
        grid: &Grid,
        taken: Option<(Item, i32)>,
        who: Clicker,
    ) {
        // `ItemStack.onCraftedBy`, which the results of a loom, a grindstone, an anvil and a
        // cartography table do not call.
        let crafts = [OWN, TABLE, CUTTER, SMITHY, TRADE];
        if crafts.iter().any(|&one| GRIDS[one].result == grid.result) {
            self.crafted.extend(taken);
        }
        if grid.result == GRIDS[CUTTER].result {
            return self.cut();
        }
        if grid.result == GRIDS[SMITHY].result {
            return self.smith();
        }
        if grid.result == GRIDS[LOOM].result {
            return self.weave();
        }
        if grid.result == GRIDS[GRIND].result {
            return self.grind();
        }
        if grid.result == GRIDS[ANVIL].result {
            return self.forge();
        }
        if grid.result == GRIDS[CARTOGRAPHY].result {
            return self.chart();
        }
        if grid.result == GRIDS[TRADE].result {
            return self.trade();
        }
        let cells = &self.slots[grid.cells.clone()];
        let recipe = craft_with(grid.width, cells, &self.charts.maps);
        let left = recipe.map(|recipe| recipe.remainders());
        for (slot, remainder) in grid.cells.clone().zip(left.unwrap_or_default()) {
            self.add_count(slot, -1);
            let Some(mut remainder) = remainder else {
                continue;
            };
            self.adopt(&mut remainder);
            match &self.slots[slot] {
                Slot::Empty => self.set(slot, Some(remainder)),
                Slot::Stack(there) if there.same(&remainder) => {
                    self.add_count(slot, remainder.count)
                }
                _ => {
                    self.add(&mut remainder, who.selected, who.infinite);
                    if remainder.count > 0 {
                        self.thrown.push(remainder);
                    }
                }
            }
        }
        self.refresh_result(grid);
    }

    /// Takes the result into `dropped` (`ContainerInput.THROW`); with `all`, for as long as the
    /// grid makes the same item.
    pub(super) fn throw_result(
        &mut self,
        grid: &Grid,
        all: bool,
        who: Clicker,
        dropped: &mut Vec<Stack>,
    ) {
        while matches!(self.slots[grid.result], Slot::Stack(_)) && self.may_pickup(grid.result, who)
        {
            self.draw_up_result(grid.result);
            let Slot::Stack(result) = &self.slots[grid.result] else {
                break;
            };
            let result = result.clone();
            let item = result.kind.item;
            self.set(grid.result, None);
            let taken = Some((item, result.count));
            dropped.push(result);
            self.use_ingredients(grid, taken, who);
            let again =
                matches!(&self.slots[grid.result], Slot::Stack(next) if next.kind.item == item);
            if !(all && again) {
                break;
            }
        }
    }

    /// `Inventory.placeItemBackInInventory`: what finds no room is thrown.
    fn give_back(&mut self, mut stack: Stack, selected: usize) {
        if !self.place_back(&mut stack, selected) {
            self.thrown.push(stack);
        }
    }

    /// Whether the cursor and the grids are empty.
    pub(crate) fn is_put_away(&self) -> bool {
        let empty = |grid: &Grid| {
            let cells = &self.slots[grid.cells.clone()];
            cells.iter().all(|slot| *slot == Slot::Empty)
        };
        self.cursor.is_none() && GRIDS.iter().all(empty)
    }

    /// The window is closed (`AbstractContainerMenu.removed`): the cursor, then its grid, go back
    /// into the inventory, and what does not fit is returned, to be dropped. The inventory's own
    /// window remains.
    pub(crate) fn put_away(&mut self, selected: usize) -> Vec<Stack> {
        self.return_cursor(selected);
        self.throw_payment();
        let grid = self.bench.map_or(OWN, Bench::grid);
        self.return_grid(&GRIDS[grid], selected);
        self.close_window();
        std::mem::take(&mut self.thrown)
    }

    /// For a save, which has no field for the grids: they go into the inventory, then into the off
    /// hand or an armor slot. What fits nowhere is returned. The cursor is not touched.
    pub(crate) fn stow_grids(&mut self, selected: usize) -> Vec<Stack> {
        for grid in &GRIDS {
            for slot in grid.cells.clone() {
                if let Slot::Stack(stack) = std::mem::replace(&mut self.slots[slot], Slot::Empty)
                    && let Some(left) = self.stash(stack, selected)
                {
                    self.thrown.push(left);
                }
            }
            self.refresh_result(grid);
        }
        self.close_window();
        std::mem::take(&mut self.thrown)
    }

    /// `ServerPlayer.openMenu` of a block which keeps no stack. Returns what does not fit of
    /// what the window already open gives back, to be dropped.
    pub(crate) fn open_bench(&mut self, selected: usize, bench: Bench) -> Vec<Stack> {
        let left = self.close_for_open(selected);
        self.bench = Some(bench);
        left
    }

    /// Before another window is opened: one already open is closed first. The cursor, which
    /// vanilla leaves in the menu being hidden, goes back into the inventory.
    pub(super) fn close_for_open(&mut self, selected: usize) -> Vec<Stack> {
        // `closeContainer` then: the cursor first, then the grid of the window being closed.
        self.return_cursor(selected);
        self.throw_payment();
        if let Some(bench) = self.bench {
            self.return_grid(&GRIDS[bench.grid()], selected);
        }
        self.close_window();
        std::mem::take(&mut self.thrown)
    }

    fn return_cursor(&mut self, selected: usize) {
        self.drag = Default::default();
        if let Some(cursor) = self.put_back(selected) {
            self.thrown.push(cursor);
        }
    }

    /// For a player who leaves (`clearContainer` for one who has disconnected): the cursor, then
    /// the grids, to be dropped.
    pub(crate) fn take_window(&mut self) -> Vec<Stack> {
        self.drag = Default::default();
        let mut taken: Vec<Stack> = self.cursor.take().into_iter().collect();
        for grid in &GRIDS {
            for slot in grid.cells.clone() {
                if let Slot::Stack(stack) = std::mem::replace(&mut self.slots[slot], Slot::Empty) {
                    taken.push(stack);
                }
            }
            self.refresh_result(grid);
        }
        self.throw_payment();
        self.close_window();
        taken.append(&mut self.thrown);
        taken
    }

    fn return_grid(&mut self, grid: &Grid, selected: usize) {
        for slot in grid.cells.clone() {
            if let Slot::Stack(stack) = std::mem::replace(&mut self.slots[slot], Slot::Empty) {
                self.give_back(stack, selected);
            }
        }
        self.refresh_result(grid);
    }
}
