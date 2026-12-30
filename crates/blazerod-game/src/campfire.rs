//! What a campfire does in a tick (`CampfireBlockEntity`), over its four places and the two
//! times of each.

use blazerod_data::{
    Block,
    recipes::{self, CookingRecipe},
};
use blazerod_nbt::{Compound, Tag};

use crate::inventory::{Slot, Stack};

pub const SLOTS: usize = 4;

/// The ticks which a place loses in a tick of an unlit campfire (`BURN_COOL_SPEED`).
const COOLING: i32 = 2;

#[must_use]
pub fn is_campfire(block: Block) -> bool {
    matches!(block, Block::CAMPFIRE | Block::SOUL_CAMPFIRE)
}

/// The recipe which takes what `input` holds.
#[must_use]
pub fn recipe(input: &Slot) -> Option<&'static CookingRecipe> {
    let Slot::Stack(stack) = input else {
        return None;
    };
    let item = stack.kind.item;
    recipes::CAMPFIRE_COOKING
        .iter()
        .find(|recipe| recipe.ingredient.binary_search(&item).is_ok())
}

/// `CookingTimes`, how long each place has cooked, and `CookingTotalTimes`, how long it takes.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Campfire {
    pub(crate) progress: [i32; SLOTS],
    pub(crate) total: [i32; SLOTS],
}

impl Campfire {
    /// What the entry says: zero for what it does not.
    pub(crate) fn read(entity: &Compound) -> Self {
        let times = |key| {
            let mut times = [0; SLOTS];
            if let Some(Tag::IntArray(kept)) = entity.get(key) {
                for (time, &kept) in times.iter_mut().zip(kept) {
                    *time = kept;
                }
            }
            times
        };
        Self {
            progress: times("CookingTimes"),
            total: times("CookingTotalTimes"),
        }
    }

    pub(crate) fn write(&self, entity: &mut Compound) {
        entity.insert("CookingTimes", Tag::IntArray(self.progress.to_vec()));
        entity.insert("CookingTotalTimes", Tag::IntArray(self.total.to_vec()));
    }

    /// `placeFood`: one of `stack` in the first empty place. False if there is none, or if the
    /// campfire does not cook it.
    pub(crate) fn place(&mut self, slots: &mut [Slot], stack: &Stack) -> bool {
        let Some(free) = slots.iter().position(|slot| *slot == Slot::Empty) else {
            return false;
        };
        let one = Slot::Stack(stack.with_count(1));
        let Some(recipe) = recipe(&one) else {
            return false;
        };
        self.progress[free] = 0;
        self.total[free] = recipe.time;
        slots[free] = one;
        true
    }

    /// `cookTick`, of a lit one. Returns whether something counted, and what is done, which has
    /// left its place.
    pub(crate) fn cook(&mut self, slots: &mut [Slot]) -> (bool, Vec<Stack>) {
        let mut counted = false;
        let mut done = Vec::new();
        let times = self.progress.iter_mut().zip(&self.total);
        for (slot, (progress, &total)) in slots.iter_mut().zip(times) {
            let Slot::Stack(stack) = slot else {
                continue;
            };
            counted = true;
            *progress = progress.wrapping_add(1);
            if *progress < total {
                continue;
            }
            let item = stack.clone();
            done.push(recipe(slot).map_or(item, |recipe| Stack::plain(recipe.result, 1)));
            *slot = Slot::Empty;
        }
        (counted, done)
    }

    /// `cooldownTick`, of an unlit one. Returns whether something counted.
    pub(crate) fn cool(&mut self) -> bool {
        let mut counted = false;
        for (progress, &total) in self.progress.iter_mut().zip(&self.total) {
            if *progress > 0 {
                counted = true;
                *progress = progress.wrapping_sub(COOLING).clamp(0, total.max(0));
            }
        }
        counted
    }
}

#[cfg(test)]
mod tests;
