//! What changes the recipe book of a player, and what they are told of it (`ServerRecipeBook`,
//! `handleRecipeBookSeenRecipePacket`, `handleRecipeBookChangeSettingsPacket`).

use std::sync::Arc;

use blazerod_protocol::List;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{RecipeBookAdd, RecipeBookRemove};
use blazerod_protocol::play::serverbound::RecipeBookType;

use super::Playing;

impl Playing {
    /// `awardRecipes`: indices in `recipes::BOOK`. Returns the number of displays added.
    pub(super) fn award_recipes(&mut self, recipes: &[u16]) -> i32 {
        // Nothing to learn: the book, which the copies of the player share, is left alone.
        if recipes.iter().all(|&recipe| self.player.book.knows(recipe)) {
            return 0;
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

    pub(super) fn recipe_seen(&mut self, display: i32) {
        Arc::make_mut(&mut self.player.book).seen(display);
    }

    pub(super) fn book_settings(&mut self, book: RecipeBookType, open: bool, filtering: bool) {
        Arc::make_mut(&mut self.player.book).set(book, open, filtering);
    }
}
