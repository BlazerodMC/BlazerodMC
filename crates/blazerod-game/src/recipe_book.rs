//! The recipe book of a player (`ServerRecipeBook`): the recipes they know, those which the book
//! still shows as new, and whether each kind of book is open and filtered. Saved as `recipeBook`
//! in the player file.

use std::collections::BTreeSet;

use blazerod_data::recipes::{BOOK, book_index, displayed};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::clientbound::{BookSettings, RecipeBookSettings, RecipeEntries};
use blazerod_protocol::play::serverbound::RecipeBookType;

use crate::player::get_bool;

/// The names in the file of each kind of book, in the order of [`RecipeBookType`].
const SETTINGS: [[&str; 2]; 4] = [
    ["isGuiOpen", "isFilteringCraftable"],
    ["isFurnaceGuiOpen", "isFurnaceFilteringCraftable"],
    [
        "isBlastingFurnaceGuiOpen",
        "isBlastingFurnaceFilteringCraftable",
    ],
    ["isSmokerGuiOpen", "isSmokerFilteringCraftable"],
];
const KNOWN: &str = "recipes";
const NEW: &str = "toBeDisplayed";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RecipeBook {
    /// Open, then filtering, for each kind of book.
    settings: [[bool; 2]; 4],
    /// Indices in [`BOOK`], so in the order of the names.
    known: BTreeSet<u16>,
    new: BTreeSet<u16>,
    /// The names of both lists which are not in [`BOOK`], as the file has them: a data pack,
    /// none of which we read, may give them a recipe, so they are written back.
    kept: [Vec<Tag>; 2],
}

impl RecipeBook {
    /// The book of a player file. As in vanilla, without both lists nothing is read. A name
    /// which no recipe of ours has is not sent, only kept.
    pub(crate) fn read(saved: Option<&Tag>) -> Self {
        let mut book = Self::default();
        let Some(Tag::Compound(saved)) = saved else {
            return book;
        };
        let (Some(Tag::List(known)), Some(Tag::List(new))) = (saved.get(KNOWN), saved.get(NEW))
        else {
            return book;
        };
        for (kind, names) in book.settings.iter_mut().zip(SETTINGS) {
            *kind = names.map(|name| saved.get(name).and_then(get_bool).unwrap_or(false));
        }
        let [known_kept, new_kept] = &mut book.kept;
        for (set, kept, list) in [
            (&mut book.known, known_kept, known),
            (&mut book.new, new_kept, new),
        ] {
            for tag in list {
                match recipe_named(tag) {
                    Some(recipe) => {
                        set.insert(recipe);
                    }
                    None if matches!(tag, Tag::String(_)) => kept.push(tag.clone()),
                    None => {}
                }
            }
        }
        book
    }

    pub(crate) fn write(&self) -> Tag {
        let mut saved = Compound::new();
        for (kind, names) in self.settings.iter().zip(SETTINGS) {
            // `optionalFieldOf` with `false`: only what is on is written.
            for (_, name) in kind.iter().zip(names).filter(|(on, _)| **on) {
                saved.insert(name, Tag::Byte(1));
            }
        }
        let sets = [(KNOWN, &self.known), (NEW, &self.new)];
        for ((name, set), kept) in sets.into_iter().zip(&self.kept) {
            let names = set.iter().map(|&recipe| BOOK[usize::from(recipe)].name);
            let list = names.map(|name| Tag::String(name.into()));
            saved.insert(name, Tag::List(list.chain(kept.iter().cloned()).collect()));
        }
        Tag::Compound(saved)
    }

    #[must_use]
    pub fn knows(&self, recipe: u16) -> bool {
        self.known.contains(&recipe)
    }

    /// `addRecipes`: learns those of `recipes` (indices in [`BOOK`]) which are not known, and
    /// returns what to tell the client.
    pub(crate) fn add(&mut self, recipes: impl IntoIterator<Item = u16>) -> RecipeEntries {
        let mut entries = RecipeEntries::default();
        for recipe in recipes {
            if self.known.insert(recipe) {
                self.new.insert(recipe);
                let toast = match BOOK[usize::from(recipe)].notification {
                    true => RecipeEntries::NOTIFICATION,
                    false => 0,
                };
                push(&mut entries, recipe, toast | RecipeEntries::HIGHLIGHT);
            }
        }
        entries
    }

    /// `removeRecipes`: forgets those of `recipes` which are known, and returns the displays
    /// which leave the book.
    pub(crate) fn remove(&mut self, recipes: impl IntoIterator<Item = u16>) -> Vec<VarInt> {
        let mut gone = Vec::new();
        for recipe in recipes {
            if self.known.remove(&recipe) {
                self.new.remove(&recipe);
                let entry = &BOOK[usize::from(recipe)];
                let ids = (entry.first_display..).take(entry.displays.len());
                gone.extend(ids.map(|id| VarInt(id.into())));
            }
        }
        gone
    }

    /// `sendInitialRecipeBook`: the settings, then every known recipe.
    pub(crate) fn initial(&self) -> (RecipeBookSettings, RecipeEntries) {
        let [crafting, furnace, blast_furnace, smoker] = self
            .settings
            .map(|[open, filtering]| BookSettings { open, filtering });
        let settings = RecipeBookSettings {
            crafting,
            furnace,
            blast_furnace,
            smoker,
        };
        let mut entries = RecipeEntries::default();
        for &recipe in &self.known {
            let new = self.new.contains(&recipe);
            let flags = if new { RecipeEntries::HIGHLIGHT } else { 0 };
            push(&mut entries, recipe, flags);
        }
        (settings, entries)
    }

    /// The client has looked at the display `id`: its recipe is not new any more.
    pub(crate) fn seen(&mut self, id: i32) {
        if let Some(recipe) = displayed(id) {
            self.new.remove(&recipe);
        }
    }

    pub(crate) fn set(&mut self, book: RecipeBookType, open: bool, filtering: bool) {
        self.settings[book as usize] = [open, filtering];
    }
}

fn push(entries: &mut RecipeEntries, recipe: u16, flags: u8) {
    let entry = &BOOK[usize::from(recipe)];
    for (id, body) in (entry.first_display..).zip(entry.displays) {
        entries.push(id, body, flags);
    }
}

/// `Recipe.KEY_CODEC`: an identifier, `minecraft:` unless said.
fn recipe_named(tag: &Tag) -> Option<u16> {
    let Tag::String(name) = tag else {
        return None;
    };
    let name = name.to_string_lossy();
    match name.split_once(':') {
        Some(_) => book_index(&name),
        None => book_index(&format!("minecraft:{name}")),
    }
}

#[cfg(test)]
mod tests;
