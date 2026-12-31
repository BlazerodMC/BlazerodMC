//! What a trial spawner keeps (`TrialSpawner`, `TrialSpawnerStateData`): its two configs, in
//! the entry or in the datapack by name, and where it is in its fight. Only what is used is
//! read; what is written leaves the rest of the entry as it was.

use std::collections::HashMap;
use std::sync::LazyLock;

use blazerod_data::properties::{self, TrialSpawnerState};
use blazerod_data::{BlockState, TRIAL_SPAWNER_CONFIGS};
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

/// The configs of the datapack, by name. Their JSON reads as SNBT.
static CONFIGS: LazyLock<HashMap<&str, Compound>> = LazyLock::new(|| {
    let read = |&(name, json): &(&'static str, &str)| {
        let text: Vec<u16> = json.encode_utf16().collect();
        match parse_argument(&text, 0) {
            Ok((Tag::Compound(config), _)) => Some((name, config)),
            _ => None,
        }
    };
    TRIAL_SPAWNER_CONFIGS.iter().filter_map(read).collect()
});

fn named(name: &str) -> Option<&'static Compound> {
    CONFIGS.get(Identifier::parse(name).ok()?.as_str())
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
        _ => compound(entry, key),
    };
    let Some(Tag::List(list)) = config.and_then(|c| c.get("spawn_potentials")) else {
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

/// What a client is sent (`getUpdateTag`): the creature to turn in the cage and, while it
/// makes creatures, when the next comes, which sets how fast it turns.
pub(crate) fn update_tag(state: BlockState, entry: &Compound) -> Compound {
    let mut sent = Compound::new();
    if state.get(properties::TRIAL_SPAWNER_STATE) == Some(TrialSpawnerState::Active) {
        sent.insert("next_mob_spawns_at", Tag::Long(Data::read(entry).spawns_at));
    }
    if let Some(next) = compound(entry, "spawn_data") {
        sent.insert("spawn_data", Tag::Compound(next.clone()));
    }
    sent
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
