//! What a trial spawner keeps (`TrialSpawner`, `TrialSpawnerStateData`): its two configs, in
//! the entry or in the datapack by name, and where it is in its fight. Only what is used is
//! read; what is written leaves the rest of the entry as it was.

use blazerod_data::TRIAL_SPAWNER_CONFIGS;
use blazerod_nbt::snbt::parse_argument;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;

use crate::item_entity::nbt::{uuid, words};
use crate::player::number;

const PLAYER_RANGE: i32 = 14;

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Data {
    /// `registered_players`, sorted.
    pub(crate) players: Vec<u128>,
    /// `spawn_data`: what it makes and shows next.
    pub(crate) next: Option<Compound>,
    /// `next_mob_spawns_at`.
    pub(crate) spawns_at: i64,
}

fn compound<'a>(of: &'a Compound, key: &str) -> Option<&'a Compound> {
    match of.get(key) {
        Some(Tag::Compound(found)) => Some(found),
        _ => None,
    }
}

/// The config of the datapack called `name`: its JSON reads as SNBT.
fn named(name: &str) -> Option<Compound> {
    let name = Identifier::parse(name).ok()?;
    let found = TRIAL_SPAWNER_CONFIGS
        .iter()
        .find(|c| c.0 == name.as_str())?;
    let text: Vec<u16> = found.1.encode_utf16().collect();
    match parse_argument(&text, 0) {
        Ok((Tag::Compound(config), _)) => Some(config),
        _ => None,
    }
}

/// `required_player_range`, from 1 to 128.
pub(crate) fn player_range(entry: &Compound) -> i32 {
    let range = entry.get("required_player_range").and_then(number);
    let range = range.map(|range| range as i32);
    range
        .filter(|range| (1..=128).contains(range))
        .unwrap_or(PLAYER_RANGE)
}

/// The `spawn_potentials` of the config in force, each with its weight.
pub(crate) fn potentials(entry: &Compound, ominous: bool) -> Vec<(i32, Compound)> {
    let key = if ominous {
        "ominous_config"
    } else {
        "normal_config"
    };
    let config = match entry.get(key) {
        Some(Tag::String(name)) => named(&name.to_string_lossy()),
        _ => compound(entry, key).cloned(),
    };
    let Some(Tag::List(list)) = config.as_ref().and_then(|c| c.get("spawn_potentials")) else {
        return Vec::new();
    };
    let potential = |entry: &Tag| {
        let Tag::Compound(entry) = entry else {
            return None;
        };
        let weight = entry.get("weight").and_then(number)? as i32;
        let data = compound(entry, "data")?;
        (weight >= 0).then(|| (weight, data.clone()))
    };
    list.iter().filter_map(potential).collect()
}

/// The `id` of the creature of a `SpawnData`.
pub(crate) fn creature(data: &Compound) -> Option<Identifier> {
    Identifier::from_nbt(compound(data, "entity")?.get("id")?)
}

impl Data {
    pub(crate) fn read(entry: &Compound) -> Self {
        let players = match entry.get("registered_players") {
            Some(Tag::List(ids)) => ids.iter().filter_map(|id| uuid(Some(id))).collect(),
            _ => Vec::new(),
        };
        let mut data = Self {
            players,
            next: compound(entry, "spawn_data").cloned(),
            spawns_at: entry
                .get("next_mob_spawns_at")
                .and_then(number)
                .map_or(0, |t| t as i64),
        };
        data.players.sort_unstable();
        data
    }

    /// Writes these in `entry`, without what is as by default.
    pub(crate) fn write(&self, entry: &mut Compound) {
        let ours = ["registered_players", "spawn_data", "next_mob_spawns_at"];
        let mut written = Compound::new();
        for (key, value) in entry.iter() {
            if !ours.contains(&&*key.to_string_lossy()) {
                written.insert(key.clone(), value.clone());
            }
        }
        if !self.players.is_empty() {
            let ids = self.players.iter().map(|&id| words(id));
            written.insert("registered_players", Tag::List(ids.collect()));
        }
        if let Some(next) = &self.next {
            written.insert("spawn_data", Tag::Compound(next.clone()));
        }
        if self.spawns_at != 0 {
            written.insert("next_mob_spawns_at", Tag::Long(self.spawns_at));
        }
        *entry = written;
    }
}

#[cfg(test)]
mod tests;
