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
const COOLDOWN: i32 = 36000;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Data {
    /// `registered_players`, sorted.
    pub(crate) players: Vec<u128>,
    /// `spawn_data`: what it makes and shows next.
    pub(crate) next: Option<Compound>,
    /// `next_mob_spawns_at`.
    pub(crate) spawns_at: i64,
    /// `current_mobs`, sorted.
    pub(crate) mobs: Vec<u128>,
    /// `total_mobs_spawned`.
    pub(crate) total: i32,
    /// `cooldown_ends_at`.
    pub(crate) cooldown_ends_at: i64,
    /// `ejecting_loot_table`: the table whose rewards are being thrown out.
    pub(crate) ejecting: Option<String>,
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

/// `target_cooldown_length`.
pub(crate) fn cooldown_length(entry: &Compound) -> i32 {
    let length = entry.get("target_cooldown_length").and_then(number);
    let length = length.map(|length| length as i32);
    length.filter(|&length| length >= 0).unwrap_or(COOLDOWN)
}

/// The config in force: written in the entry, or named.
fn config(entry: &Compound, ominous: bool) -> Option<&Compound> {
    let key = if ominous {
        "ominous_config"
    } else {
        "normal_config"
    };
    match entry.get(key) {
        Some(Tag::String(name)) => named(&name.to_string_lossy()),
        _ => compound(entry, key),
    }
}

/// What a config says of its waves (`TrialSpawnerConfig`), each field with its default.
pub(crate) struct Waves {
    /// How far from the spawner creatures are made.
    pub(crate) spawn_range: i32,
    /// The creatures of a fight, and how many more for each player after the first.
    total: (f32, f32),
    /// The same of those alive at a time.
    at_once: (f32, f32),
    /// The ticks between two of them.
    pub(crate) between: i32,
}

impl Waves {
    pub(crate) fn read(entry: &Compound, ominous: bool) -> Self {
        let config = config(entry, ominous);
        let given = |key: &str| config.and_then(|c| c.get(key)).and_then(number);
        let count = |key, default| {
            let count = given(key).map(|count| count as f32);
            count.filter(|&count| count >= 0.0).unwrap_or(default)
        };
        let whole = |key, low, high, default| {
            let whole = given(key).map(|whole| whole as i32);
            whole
                .filter(|whole| (low..=high).contains(whole))
                .unwrap_or(default)
        };
        Self {
            spawn_range: whole("spawn_range", 1, 128, 4),
            total: (
                count("total_mobs", 6.0),
                count("total_mobs_added_per_player", 2.0),
            ),
            at_once: (
                count("simultaneous_mobs", 2.0),
                count("simultaneous_mobs_added_per_player", 1.0),
            ),
            between: whole("ticks_between_spawn", 0, i32::MAX, 40),
        }
    }

    /// `calculateTargetTotalMobs`, `additional` being the players after the first.
    pub(crate) fn total(&self, additional: usize) -> i32 {
        (self.total.0 + self.total.1 * additional as f32).floor() as i32
    }

    /// `calculateTargetSimultaneousMobs`.
    pub(crate) fn at_once(&self, additional: usize) -> usize {
        let at_once = self.at_once.0 + self.at_once.1 * additional as f32;
        at_once.floor() as usize
    }
}

/// The `loot_tables_to_eject` of the config in force, each with its weight: the consumables
/// and the key of a trial chamber unless said.
pub(crate) fn rewards(entry: &Compound, ominous: bool) -> Vec<(i32, String)> {
    let config = config(entry, ominous);
    let Some(Tag::List(list)) = config.and_then(|c| c.get("loot_tables_to_eject")) else {
        let table = |of| (1, format!("minecraft:spawners/trial_chamber/{of}"));
        return vec![table("consumables"), table("key")];
    };
    let reward = |entry: &Tag| {
        let Tag::Compound(entry) = entry else {
            return None;
        };
        let weight = entry.get("weight").and_then(number)? as i32;
        let Some(Tag::String(table)) = entry.get("data") else {
            return None;
        };
        let table = Identifier::parse(&table.to_string_lossy()).ok()?;
        (weight >= 0).then(|| (weight, table.as_str().to_owned()))
    };
    list.iter().filter_map(reward).collect()
}

/// The `items_to_drop_when_ominous` of the ominous config.
pub(crate) fn item_drops(entry: &Compound) -> String {
    let table = config(entry, true).and_then(|c| c.get("items_to_drop_when_ominous"));
    let named = match table {
        Some(Tag::String(name)) => Identifier::parse(&name.to_string_lossy()).ok(),
        _ => None,
    };
    match named {
        Some(named) => named.as_str().to_owned(),
        None => "minecraft:spawners/trial_chamber/items_to_drop_when_ominous".to_owned(),
    }
}

/// The `spawn_potentials` of the config in force, each with its weight.
pub(crate) fn potentials(entry: &Compound, ominous: bool) -> Vec<(i32, Compound)> {
    let config = config(entry, ominous);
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

/// `overrideEntityToSpawn`, as a spawn egg does: both configs, written in the entry, make only
/// `entity`, and nothing of a fight is left.
pub(crate) fn override_entity(entry: &mut Compound, entity: Compound) {
    let mut data = Compound::new();
    data.insert("entity", Tag::Compound(entity));
    let mut potential = Compound::new();
    potential.insert("data", Tag::Compound(data));
    potential.insert("weight", Tag::Int(1));
    for (key, ominous) in [("normal_config", false), ("ominous_config", true)] {
        let mut written = Compound::new();
        for (field, value) in config(entry, ominous).into_iter().flat_map(Compound::iter) {
            // The counts of a named config read as doubles: they are floats.
            let value = match value {
                Tag::Double(count) => Tag::Float(*count as f32),
                value => value.clone(),
            };
            written.insert(field.clone(), value);
        }
        let potentials = vec![Tag::Compound(potential.clone())];
        written.insert("spawn_potentials", Tag::List(potentials));
        entry.insert(key, Tag::Compound(written));
    }
    // `reset` leaves the table being thrown out.
    let ejecting = Data::read(entry).ejecting;
    let data = Data {
        ejecting,
        ..Data::default()
    };
    data.write(entry);
}

fn time(entry: &Compound, key: &str) -> i64 {
    entry.get(key).and_then(number).map_or(0, |t| t as i64)
}

/// `cooldown_ends_at` alone, for one which only waits for it.
pub(crate) fn cooldown_ends_at(entry: &Compound) -> i64 {
    time(entry, "cooldown_ends_at")
}

impl Data {
    pub(crate) fn read(entry: &Compound) -> Self {
        let ids = |key| {
            let mut ids: Vec<u128> = match entry.get(key) {
                Some(Tag::List(ids)) => ids.iter().filter_map(|id| uuid(Some(id))).collect(),
                _ => Vec::new(),
            };
            ids.sort_unstable();
            ids
        };
        let total = entry.get("total_mobs_spawned").and_then(number);
        Self {
            players: ids("registered_players"),
            next: compound(entry, "spawn_data").cloned(),
            spawns_at: time(entry, "next_mob_spawns_at"),
            mobs: ids("current_mobs"),
            total: total.map_or(0, |total| (total as i32).max(0)),
            cooldown_ends_at: cooldown_ends_at(entry),
            ejecting: match entry.get("ejecting_loot_table") {
                Some(Tag::String(name)) => Some(name.to_string_lossy()),
                _ => None,
            },
        }
    }

    /// Writes these in `entry`, without what is as by default.
    pub(crate) fn write(&self, entry: &mut Compound) {
        let ours = [
            "registered_players",
            "current_mobs",
            "cooldown_ends_at",
            "next_mob_spawns_at",
            "total_mobs_spawned",
            "spawn_data",
            "ejecting_loot_table",
        ];
        let mut written = Compound::new();
        for (key, value) in entry.iter() {
            if !ours.contains(&&*key.to_string_lossy()) {
                written.insert(key.clone(), value.clone());
            }
        }
        for (key, ids) in [
            ("registered_players", &self.players),
            ("current_mobs", &self.mobs),
        ] {
            if !ids.is_empty() {
                let ids = ids.iter().map(|&id| words(id));
                written.insert(key, Tag::List(ids.collect()));
            }
        }
        if self.total != 0 {
            written.insert("total_mobs_spawned", Tag::Int(self.total));
        }
        if self.cooldown_ends_at != 0 {
            written.insert("cooldown_ends_at", Tag::Long(self.cooldown_ends_at));
        }
        if let Some(table) = &self.ejecting {
            written.insert("ejecting_loot_table", Tag::String(table.as_str().into()));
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
