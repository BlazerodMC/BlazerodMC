//! What changes the recipe book of a player, and what they are told of it (`ServerRecipeBook`,
//! `handleRecipeBookSeenRecipePacket`, `handleRecipeBookChangeSettingsPacket`).

use std::sync::Arc;

use blazerod_data::recipes::{
    BOOK, UNLOCKED_AT_ONCE, UNLOCKED_BY_ITEM, UNLOCKED_BY_SLOTS, displayed,
};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{PlaceGhostRecipe, RecipeBookAdd, RecipeBookRemove};
use blazerod_protocol::play::serverbound::RecipeBookType;
use blazerod_protocol::{List, Rest, VarInt};
use blazerod_world::save::GameType;

use super::Playing;
use crate::inventory::{Clicker, Placed, Slot};
use crate::loaded_chunks::LoadedChunks;

/// The slots of the inventory which `inventory_changed` looks at: the storage, the armor and the
/// off hand. The crafting grids are other containers.
pub(super) const CARRIED: usize = 41;

impl Playing {
    /// What vanilla's recipe advancements reward, as long as there are no advancements: here
    /// `inventory_changed`, for the items which came into a slot since the last look, and `tick`
    /// at the first one. An advancement is earned once, however its recipe was learned: one taken
    /// back does not come again ([`crate::advancements`]).
    pub(super) fn unlock_by_items(&mut self) {
        let first = self.looked.is_none();
        let read;
        let inventory = match self.player.changed_inventory() {
            Some(inventory) => inventory,
            None if first => {
                read = self.player.inventory();
                &read
            }
            None => return,
        };
        // Zero is air: no item.
        let now: [u16; CARRIED] = std::array::from_fn(|slot| match inventory.slots.get(slot) {
            Some(Slot::Stack(stack)) => stack.kind.item.id(),
            _ => 0,
        });
        let before = self.looked.as_deref().copied().unwrap_or([0; CARRIED]);
        if !first && before == now {
            return;
        }
        let mut earned = if first {
            UNLOCKED_AT_ONCE.to_vec()
        } else {
            Vec::new()
        };
        let mut came = false;
        for (&new, _) in now.iter().zip(before).filter(|&(&new, old)| new != old) {
            if new == 0 {
                continue;
            }
            came = true;
            if let Ok(row) = UNLOCKED_BY_ITEM.binary_search_by_key(&new, |row| row.0) {
                earned.extend_from_slice(UNLOCKED_BY_ITEM[row].1);
            }
        }
        // A condition on the number of full slots is only tried when a stack changes.
        if came {
            let occupied = now.iter().filter(|&&item| item != 0).count();
            let enough = UNLOCKED_BY_SLOTS
                .iter()
                .filter(|&&(least, _)| occupied >= usize::from(least));
            earned.extend(enough.map(|&(_, recipe)| recipe));
        }
        self.looked = Some(Box::new(now));
        if !earned.is_empty() {
            self.earn_recipes(earned);
        }
    }

    /// The recipes whose advancements just met a criterion: those not done before reward them.
    pub(super) fn earn_recipes(&mut self, mut recipes: Vec<u16>) {
        recipes.retain(|&recipe| !self.player.advancements.has(recipe));
        self.award_recipes(&recipes);
    }

    /// `awardRecipes`: indices in `recipes::BOOK`. Returns the number of displays added.
    pub(super) fn award_recipes(&mut self, recipes: &[u16]) -> i32 {
        // Nothing to learn: the book, which the copies of the player share, is left alone.
        if recipes.iter().all(|&recipe| self.player.book.knows(recipe)) {
            return 0;
        }
        // `recipe_unlocked`: what is learned earns its advancement.
        for &recipe in recipes {
            if !self.player.book.knows(recipe) && !self.player.advancements.has(recipe) {
                Arc::make_mut(&mut self.player.advancements).earn(recipe);
            }
        }
        let entries = Arc::make_mut(&mut self.player.book).add(recipes.iter().copied());
        let count = entries.count;
        self.send(&Clientbound::RecipeBookAdd(RecipeBookAdd {
            entries,
            replace: false,
        }));
        count
    }

    /// `resetRecipes`: the number of displays removed.
    pub(super) fn reset_recipes(&mut self, recipes: &[u16]) -> i32 {
        if !recipes.iter().any(|&recipe| self.player.book.knows(recipe)) {
            return 0;
        }
        let gone = Arc::make_mut(&mut self.player.book).remove(recipes.iter().copied());
        let count = i32::try_from(gone.len()).unwrap_or(i32::MAX);
        self.send(&Clientbound::RecipeBookRemove(RecipeBookRemove {
            recipes: List(gone),
        }));
        count
    }

    /// `handlePlaceRecipe`: a recipe known of, in the grid of the open window.
    pub(super) fn place_recipe(
        &mut self,
        chunks: &LoadedChunks,
        container: i32,
        display: i32,
        most: bool,
    ) {
        self.acted();
        if self.player.game_mode == GameType::Spectator
            || self.player.health <= 0.0
            || container != self.window_id()
            || !self.window_valid(chunks)
            // A lectern's menu has no recipe book, and no grid under it.
            || self.reading().is_some()
        {
            return;
        }
        let Some(index) = displayed(display).filter(|&index| self.player.book.knows(index)) else {
            return;
        };
        let recipe = &BOOK[usize::from(index)];
        let who = Clicker {
            selected: self.player.selected_slot.into(),
            creative: self.player.game_mode == GameType::Creative,
            infinite: self.player.abilities.instabuild,
        };
        let inventory = self.player.inventory_mut();
        let placed = inventory.place_recipe(recipe, most, who);
        let thrown = std::mem::take(&mut inventory.thrown);
        match placed {
            Placed::Nothing => return,
            Placed::Filled => {}
            Placed::Missing => {
                // The display clicked, without its group, category and requirements.
                let which = usize::try_from(display - i32::from(recipe.first_display)).ok();
                let shown = which.and_then(|which| {
                    let length = usize::from(*recipe.shown.get(which)?);
                    recipe.displays.get(which)?.get(..length)
                });
                if let Some(shown) = shown {
                    self.send(&Clientbound::PlaceGhostRecipe(PlaceGhostRecipe {
                        container_id: VarInt(container),
                        display: Rest(shown),
                    }));
                }
            }
        }
        self.body.equipment.touch();
        for stack in thrown {
            self.drop_item(stack, false);
        }
    }

    pub(super) fn recipe_seen(&mut self, display: i32) {
        Arc::make_mut(&mut self.player.book).seen(display);
    }

    pub(super) fn book_settings(&mut self, book: RecipeBookType, open: bool, filtering: bool) {
        Arc::make_mut(&mut self.player.book).set(book, open, filtering);
    }
}

#[cfg(test)]
mod tests;
