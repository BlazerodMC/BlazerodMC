//! What a trial vault keeps in its block entity (`VaultConfig`, `VaultServerData`,
//! `VaultSharedData`).

use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;

use crate::inventory::{Slot, Stack, read_slot};
use crate::item_entity::nbt::{uuid, words};
use crate::player::number;

const REWARD: &str = "minecraft:chests/trial_chambers/reward";
const ACTIVATION: f64 = 4.0;
const DEACTIVATION: f64 = 4.5;
/// The rewarded players kept: past it the oldest is forgotten.
const MOST_REWARDED: usize = 128;

#[derive(Debug, PartialEq)]
pub(crate) struct Config {
    pub(crate) table: String,
    pub(crate) activation: f64,
    pub(crate) deactivation: f64,
    /// `None` opens nothing.
    pub(crate) key: Option<Stack>,
    /// What is shown is drawn from, when not from `table`.
    pub(crate) display: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            table: REWARD.to_owned(),
            activation: ACTIVATION,
            deactivation: DEACTIVATION,
            key: Some(Stack::plain(Item::TRIAL_KEY, 1)),
            display: None,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Data {
    pub(crate) shown: Option<Stack>,
    /// Sorted, to be compared with those found again.
    pub(crate) connected: Vec<u128>,
    particles: Option<f64>,
    /// Oldest first.
    rewarded: Vec<u128>,
    /// The game time before which the state stays.
    pub(crate) resumes_at: i64,
    /// The next one out is the last.
    pub(crate) eject: Vec<Stack>,
    pub(crate) ejections: i32,
}

fn compound<'a>(of: &'a Compound, key: &str) -> Option<&'a Compound> {
    match of.get(key) {
        Some(Tag::Compound(found)) => Some(found),
        _ => None,
    }
}

fn list<'a>(of: &'a Compound, key: &str) -> &'a [Tag] {
    match of.get(key) {
        Some(Tag::List(found)) => found,
        _ => &[],
    }
}

fn stack(tag: &Tag) -> Option<Stack> {
    match read_slot(tag) {
        Slot::Stack(stack) => Some(stack),
        _ => None,
    }
}

fn table(of: &Compound, key: &str) -> Option<String> {
    let Some(Tag::String(name)) = of.get(key) else {
        return None;
    };
    let name = Identifier::parse(&name.to_string_lossy()).ok()?;
    Some(name.as_str().to_owned())
}

/// The game time the state of this vault stays until, without reading the rest.
pub(crate) fn resumes_at(entry: &Compound) -> i64 {
    let resumes =
        compound(entry, "server_data").and_then(|data| data.get("state_updating_resumes_at"));
    resumes.and_then(number).map_or(0, |time| time as i64)
}

impl Config {
    pub(crate) fn read(entry: &Compound) -> Self {
        let Some(config) = compound(entry, "config") else {
            return Self::default();
        };
        let range = |key, default| config.get(key).and_then(number).unwrap_or(default);
        let read = Self {
            table: table(config, "loot_table").unwrap_or_else(|| REWARD.to_owned()),
            activation: range("activation_range", ACTIVATION),
            deactivation: range("deactivation_range", DEACTIVATION),
            // Without one here there is none, unlike without a `config`.
            key: config.get("key_item").and_then(stack),
            display: table(config, "override_loot_table_to_display"),
        };
        // One which is not valid is not read at all.
        if read.activation > read.deactivation {
            return Self::default();
        }
        read
    }
}

impl Data {
    pub(crate) fn read(entry: &Compound) -> Self {
        let mut data = Self::default();
        if let Some(shared) = compound(entry, "shared_data") {
            data.shown = shared.get("display_item").and_then(stack);
            data.connected = list(shared, "connected_players")
                .iter()
                .filter_map(|id| uuid(Some(id)))
                .collect();
            data.connected.sort_unstable();
            data.particles = shared.get("connected_particles_range").and_then(number);
        }
        if let Some(server) = compound(entry, "server_data") {
            data.rewarded = list(server, "rewarded_players")
                .iter()
                .filter_map(|id| uuid(Some(id)))
                .collect();
            data.resumes_at = resumes_at(entry);
            data.eject = list(server, "items_to_eject")
                .iter()
                .filter_map(stack)
                .collect();
            let total = server.get("total_ejections_needed").and_then(number);
            data.ejections = total.map_or(0, |total| total as i32);
        }
        data
    }

    /// Puts `shared_data` and `server_data` in `entry`, without what is as by default.
    pub(crate) fn write(&self, entry: &mut Compound) {
        let ids = |ids: &[u128]| Tag::List(ids.iter().map(|&id| words(id)).collect());
        let mut shared = Compound::new();
        if let Some(shown) = &self.shown {
            shared.insert("display_item", Tag::Compound(shown.entry()));
        }
        if !self.connected.is_empty() {
            shared.insert("connected_players", ids(&self.connected));
        }
        if let Some(range) = self.particles.filter(|&range| range != DEACTIVATION) {
            shared.insert("connected_particles_range", Tag::Double(range));
        }
        entry.insert("shared_data", Tag::Compound(shared));
        let mut server = Compound::new();
        if !self.rewarded.is_empty() {
            server.insert("rewarded_players", ids(&self.rewarded));
        }
        if self.resumes_at != 0 {
            server.insert("state_updating_resumes_at", Tag::Long(self.resumes_at));
        }
        if !self.eject.is_empty() {
            let items = self.eject.iter().map(|stack| Tag::Compound(stack.entry()));
            server.insert("items_to_eject", Tag::List(items.collect()));
        }
        if self.ejections != 0 {
            server.insert("total_ejections_needed", Tag::Int(self.ejections));
        }
        entry.insert("server_data", Tag::Compound(server));
    }

    pub(crate) fn has_rewarded(&self, player: u128) -> bool {
        self.rewarded.contains(&player)
    }

    pub(crate) fn reward(&mut self, player: u128) {
        if !self.has_rewarded(player) {
            self.rewarded.push(player);
        }
        if self.rewarded.len() > MOST_REWARDED {
            self.rewarded.remove(0);
        }
    }

    /// What is left to come out, from 0 for the first of several to 1 for the last: the pitch
    /// of its sound rises with it.
    pub(crate) fn progress(&self) -> f32 {
        if self.ejections == 1 {
            return 1.0;
        }
        let left = self.eject.len() as f32;
        1.0 - (left - 1.0) / (self.ejections as f32 - 1.0)
    }
}

#[cfg(test)]
mod tests;
