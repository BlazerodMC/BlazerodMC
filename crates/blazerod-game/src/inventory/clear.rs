//! `Inventory.clearOrCountMatchingItems`: the slots of the player, the crafting grid of their
//! own menu and the stack on the mouse.

use blazerod_data::Item;

use super::menu::GRIDS;
use super::{Inventory, Slot};

/// The inventory and the equipment, then the grid after its result.
const CLEARED: [std::ops::Range<usize>; 2] = [0..41, 42..46];

impl Inventory {
    /// Takes away at most `most` of the items which `wanted` lets through, all of them below
    /// zero; only counts them for zero. Returns how many.
    pub(crate) fn clear_matching(&mut self, wanted: impl Fn(Item) -> bool, most: i32) -> i32 {
        let mut found: i32 = 0;
        let mut taken_from = |count: &mut i32| {
            let taken = match most {
                0 => *count,
                1.. => (*count).min((most - found).max(0)),
                _ => *count,
            };
            if most != 0 {
                *count -= taken;
            }
            found = found.saturating_add(taken);
        };
        for slot in CLEARED.into_iter().flatten() {
            if let Slot::Stack(stack) = &mut self.slots[slot]
                && wanted(stack.kind.item)
            {
                taken_from(&mut stack.count);
                if stack.count == 0 {
                    self.slots[slot] = Slot::Empty;
                }
            }
        }
        if let Some(stack) = &mut self.cursor
            && wanted(stack.kind.item)
        {
            taken_from(&mut stack.count);
            if stack.count == 0 {
                self.cursor = None;
            }
        }
        if most != 0 && found > 0 {
            self.refresh_result(&GRIDS[0]);
        }
        found
    }
}
