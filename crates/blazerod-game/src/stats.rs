//! The statistics of a player (`ServerStatsCounter`), of `players/stats/<uuid>.json`.
//!
//! Counting is one look-up in a table: some are counted at every tick of every player.

use std::collections::HashMap;

use blazerod_data::{Block, CustomStat, EntityType, Item, Registry, StatType};
use blazerod_world::save::DATA_VERSION;
use serde_json::{Map, Value, json};

/// One statistic: its `stat_type` and the entry of the registry which that type counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Stat {
    pub kind: u16,
    pub value: u16,
}

impl Stat {
    /// The count of the type `kind` for the entry `id` of the registry which it counts.
    #[must_use]
    pub fn of(kind: StatType, id: u16) -> Self {
        Self {
            kind: kind.id(),
            value: id,
        }
    }

    #[must_use]
    pub fn custom(stat: CustomStat) -> Self {
        Self {
            kind: StatType::CUSTOM.id(),
            value: stat.id(),
        }
    }
}

/// The registry whose entries the statistics of the type `kind` count.
fn counted(kind: StatType) -> &'static Registry {
    match kind {
        StatType::MINED => &Block::REGISTRY,
        StatType::KILLED | StatType::KILLED_BY => &EntityType::REGISTRY,
        StatType::CUSTOM => &CustomStat::REGISTRY,
        _ => &Item::REGISTRY,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Count {
    value: i32,
    /// Not sent to the client since it last changed.
    changed: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Statistics {
    counts: HashMap<Stat, Count>,
    /// Those which changed since they were last sent, each once: a request does not walk all.
    changed: Vec<Stat>,
    /// The file could not be read: it is left as it is.
    unreadable: bool,
}

impl Statistics {
    /// What the file of the player `player` holds. What it counts and the game does not know is
    /// left out, as vanilla does.
    #[must_use]
    pub fn read(text: &str, player: u128) -> Self {
        let file: Value = match serde_json::from_str(text) {
            Ok(file) => file,
            Err(error) => {
                log::error!("Failed to read the statistics of player {player:032x}: {error}");
                return Self::unreadable();
            }
        };
        let mut counts = HashMap::new();
        let types = file.get("stats").and_then(Value::as_object);
        for (name, values) in types.into_iter().flatten() {
            let kind = StatType::REGISTRY.id(name).and_then(StatType::from_id);
            let (Some(kind), Some(values)) = (kind, values.as_object()) else {
                continue;
            };
            for (name, value) in values {
                let entry = counted(kind).id(name);
                let (Some(entry), Some(value)) = (entry, value.as_i64()) else {
                    continue;
                };
                let value = value.clamp(i32::MIN.into(), i32::MAX.into()) as i32;
                let stat = Stat {
                    kind: kind.id(),
                    value: entry,
                };
                let changed = false;
                counts.insert(stat, Count { value, changed });
            }
        }
        Self {
            counts,
            changed: Vec::new(),
            unreadable: false,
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

    /// The file to write; `None` if nothing is counted or the file is to be left.
    #[must_use]
    pub fn write(&self) -> Option<String> {
        if self.counts.is_empty() || self.unreadable {
            return None;
        }
        let mut types = Map::new();
        for (stat, count) in &self.counts {
            let Some(kind) = StatType::from_id(stat.kind) else {
                continue;
            };
            let Some(&name) = counted(kind).entries.get(usize::from(stat.value)) else {
                continue;
            };
            let kind = StatType::REGISTRY.entries[usize::from(stat.kind)];
            let values = types.entry(kind).or_insert_with(|| json!({}));
            values[name] = count.value.into();
        }
        Some(json!({ "stats": types, "DataVersion": DATA_VERSION }).to_string())
    }

    #[must_use]
    pub fn get(&self, stat: Stat) -> i32 {
        self.counts.get(&stat).map_or(0, |count| count.value)
    }

    /// Counts `by` more, up to the highest number (`StatsCounter.increment`).
    pub fn add(&mut self, stat: Stat, by: i32) {
        let count = self.counts.entry(stat).or_default();
        count.value = count.value.saturating_add(by);
        if !std::mem::replace(&mut count.changed, true) {
            self.changed.push(stat);
        }
    }

    pub fn reset(&mut self, stat: Stat) {
        let count = self.counts.entry(stat).or_default();
        count.value = 0;
        if !std::mem::replace(&mut count.changed, true) {
            self.changed.push(stat);
        }
    }

    /// Has them all sent at the next request, as for who joins (`markAllDirty`).
    pub fn mark_all_changed(&mut self) {
        for count in self.counts.values_mut() {
            count.changed = true;
        }
        self.changed = self.counts.keys().copied().collect();
    }

    /// Those which changed since they were last taken, in order.
    pub fn take_changed(&mut self) -> Vec<(Stat, i32)> {
        let mut stats = std::mem::take(&mut self.changed);
        stats.sort_unstable_by_key(|stat| (stat.kind, stat.value));
        let sent = stats.into_iter().filter_map(|stat| {
            let count = self.counts.get_mut(&stat)?;
            count.changed = false;
            Some((stat, count.value))
        });
        sent.collect()
    }
}

#[cfg(test)]
mod tests;
