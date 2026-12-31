//! The recipe advancements of a player (`PlayerAdvancements`), of
//! `players/advancements/<uuid>.json`: the server has no other advancement yet, and keeps what
//! else the file holds as it was.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::SystemTime;

use blazerod_data::recipes::advancement;
use blazerod_world::save::DATA_VERSION;
use serde_json::{Map, Value, json};

/// The criterion which every recipe advancement has: that its recipe is known.
const CRITERION: &str = "has_the_recipe";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Advancements {
    /// The file as it was read, shared so that a copy of this does not copy it.
    file: Arc<Map<String, Value>>,
    /// Those earned since, by their recipe, with when.
    earned: BTreeMap<u16, SystemTime>,
    /// The file could not be read: it is left as it is.
    unreadable: bool,
}

impl Advancements {
    #[must_use]
    pub fn read(text: &str, player: u128) -> Self {
        match serde_json::from_str(text) {
            Ok(file) => Self {
                file: Arc::new(file),
                ..Self::default()
            },
            Err(error) => {
                log::error!("Failed to read the advancements of player {player:032x}: {error}");
                Self::unreadable()
            }
        }
    }

    /// Those of a player whose file cannot be read: nothing is written over it.
    #[must_use]
    pub fn unreadable() -> Self {
        Self {
            unreadable: true,
            ..Self::default()
        }
    }

    /// The file to write, `date` writing when each was earned; `None` if nothing was earned or the file is to be left.
    #[must_use]
    pub fn write(&self, date: impl Fn(SystemTime) -> String) -> Option<String> {
        if self.earned.is_empty() || self.unreadable {
            return None;
        }
        let mut file = Map::clone(&self.file);
        for (&recipe, &when) in &self.earned {
            let Some(name) = advancement(recipe) else {
                continue;
            };
            let entry = json!({"criteria": {CRITERION: date(when)}, "done": true});
            file.insert(name.to_owned(), entry);
        }
        let version = file.entry("DataVersion".to_owned());
        version.or_insert_with(|| DATA_VERSION.into());
        serde_json::to_string_pretty(&file).ok()
    }

    /// Whether the advancement of `recipe` is done: one criterion is enough for each.
    pub(crate) fn has(&self, recipe: u16) -> bool {
        let written = || {
            let entry = self.file.get(advancement(recipe)?)?;
            entry.get("criteria")?.as_object()
        };
        self.earned.contains_key(&recipe) || written().is_some_and(|met| !met.is_empty())
    }

    pub(crate) fn earn(&mut self, recipe: u16) {
        if advancement(recipe).is_some() {
            self.earned.insert(recipe, SystemTime::now());
        }
    }
}

#[cfg(test)]
mod tests;
