//! `CommandStorage`: the compounds which `data ... storage` keeps under an id, one saved data
//! (`data/<namespace>/command_storage.dat`) to a namespace.

use std::collections::BTreeMap;

use blazerod_nbt::{Compound, Tag};

use super::Game;

#[derive(Debug, Default)]
pub(super) struct CommandStorage {
    /// By namespace, then by path. A namespace once written stays, empty or not.
    namespaces: BTreeMap<String, BTreeMap<String, Compound>>,
    changed: bool,
}

impl CommandStorage {
    /// The compound of `id`, empty if nothing was ever put there.
    pub(super) fn get(&self, id: &str) -> Compound {
        let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
        let found = self.namespaces.get(namespace).and_then(|all| all.get(path));
        found.cloned().unwrap_or_default()
    }

    /// An empty compound takes the id away.
    pub(super) fn set(&mut self, id: &str, value: Compound) {
        let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
        let all = self.namespaces.entry(namespace.to_owned()).or_default();
        if value.is_empty() {
            all.remove(path);
        } else {
            all.insert(path.to_owned(), value);
        }
        self.changed = true;
    }

    /// Every id which holds something.
    pub(super) fn ids(&self) -> Vec<String> {
        let ids = self
            .namespaces
            .iter()
            .flat_map(|(namespace, all)| all.keys().map(move |path| format!("{namespace}:{path}")));
        ids.collect()
    }
}

impl Game {
    /// The `data` of the `command_storage.dat` of `namespace`; `false`, and nothing taken, if
    /// vanilla would not read it.
    pub fn load_command_storage(&mut self, namespace: &str, data: &Tag) -> bool {
        let Tag::Compound(data) = data else {
            return false;
        };
        let Some(Tag::Compound(contents)) = data.get("contents") else {
            return false;
        };
        let mut all = BTreeMap::new();
        for (path, value) in contents.iter() {
            let Tag::Compound(value) = value else {
                return false;
            };
            all.insert(path.to_string_lossy().to_owned(), value.clone());
        }
        self.command_storage
            .namespaces
            .insert(namespace.to_owned(), all);
        true
    }

    /// The `data` of each `command_storage.dat`, if anything was written since they were last
    /// taken.
    pub fn take_command_storage(&mut self) -> Vec<(String, Tag)> {
        if !std::mem::take(&mut self.command_storage.changed) {
            return Vec::new();
        }
        let namespaces = self.command_storage.namespaces.iter();
        namespaces
            .map(|(namespace, all)| {
                let mut contents = Compound::new();
                for (path, value) in all {
                    contents.insert(path.as_str(), Tag::Compound(value.clone()));
                }
                let mut data = Compound::new();
                data.insert("contents", Tag::Compound(contents));
                (namespace.clone(), Tag::Compound(data))
            })
            .collect()
    }
}
