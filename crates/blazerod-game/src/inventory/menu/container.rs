//! The window of a chest or a barrel (`ChestMenu`): the slots of the container, then the storage
//! and the hotbar. The click code works on them as on the others; [`Inventory::show_container`]
//! brings in what the container holds before it does.

use std::sync::Arc;

use super::super::stack::Kind;
use super::{
    Bench, Inventory, Slot, Stack, anvil, cartography, enchanting, grindstone, loom, smithing,
    stonecutter, trading,
};
use crate::inventory::ALL;

/// Menu slot `menu` of a window over a container of `len` slots, in [`Inventory::slots`].
pub(super) fn index(len: usize, menu: usize) -> Option<usize> {
    match menu.checked_sub(len) {
        None => Some(ALL + menu),
        Some(menu @ 0..27) => Some(9 + menu),
        Some(menu @ 27..36) => Some(menu - 27),
        Some(_) => None,
    }
}

impl Inventory {
    /// The slots of the open container, 0 without one.
    #[must_use]
    pub fn container_len(&self) -> usize {
        self.slots.len() - ALL
    }

    /// The slots of the open window.
    #[must_use]
    pub fn menu_len(&self) -> usize {
        match (self.bench, self.container_len()) {
            (Some(Bench::Stonecutter(_)), _) => stonecutter::SLOTS,
            (Some(Bench::Smithing { .. }), _) => smithing::SLOTS,
            (Some(Bench::Loom(_)), _) => loom::SLOTS,
            (Some(Bench::Grindstone { .. }), _) => grindstone::SLOTS,
            (Some(Bench::Anvil(_)), _) => anvil::SLOTS,
            (Some(Bench::Enchanting(_)), _) => enchanting::SLOTS,
            (Some(Bench::Cartography), _) => cartography::SLOTS,
            (Some(Bench::Trading), _) => trading::SLOTS,
            (_, 0) => super::MENU_SLOTS,
            (_, slots) => slots + 36,
        }
    }

    /// Whether a window other than the inventory's is open.
    pub(crate) fn window_open(&self) -> bool {
        self.bench.is_some() || self.container_len() > 0
    }

    pub(super) fn close_window(&mut self) {
        self.bench = None;
        self.trading = Default::default();
        self.furnace = None;
        self.typed_name = None;
        self.kept = None;
        self.brewing = false;
        self.boxed = false;
        self.crafter = None;
        self.slots.truncate(ALL);
    }

    /// What the open container holds now is `held`. Stacks equal to some of the player's come to
    /// share their [`Kind`], in `held` too, so that clicks combine them and the next call finds
    /// them shared.
    pub fn show_container(&mut self, held: &mut [Slot]) {
        let kept = (self.furnace, self.brewing, self.boxed, self.crafter);
        self.close_window();
        (self.furnace, self.brewing, self.boxed, self.crafter) = kept;
        // Those already compared: a container of equal heavy stacks reads them once.
        let mut known: Vec<(Arc<Kind>, Arc<Kind>)> = Vec::new();
        for slot in held {
            if let Slot::Stack(stack) = slot {
                match known.iter().find(|(was, _)| Arc::ptr_eq(was, &stack.kind)) {
                    Some((_, shared)) => stack.kind = shared.clone(),
                    None => {
                        let was = stack.kind.clone();
                        self.adopt(stack);
                        known.push((was, stack.kind.clone()));
                    }
                }
            }
            self.slots.push(slot.clone());
        }
    }

    /// What the open container holds after a click.
    #[must_use]
    pub fn container_slots(&self) -> &[Slot] {
        &self.slots[ALL..]
    }

    /// `ServerPlayer.openMenu` of a chest or a barrel holding `held`: as for a crafting table
    /// ([`Inventory::open_bench`]), the cursor goes back first. Returns what does not fit.
    pub(crate) fn open_container(&mut self, selected: usize, held: &mut [Slot]) -> Vec<Stack> {
        let left = self.close_for_open(selected);
        self.show_container(held);
        left
    }
}
