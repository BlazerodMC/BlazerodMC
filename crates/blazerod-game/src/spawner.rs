//! What a spawner keeps (`BaseSpawner`, `SpawnData`): read from its block entity, and written
//! back into it.

use std::ops::RangeInclusive;

use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Identifier;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::chunk_packet::{as_integer, as_short};
use crate::inventory::Stack;

/// The counters and the list of a spawner.
#[derive(Debug, Clone)]
pub(crate) struct Spawner {
    /// `Delay`: the ticks before the next attempt.
    pub(crate) delay: i32,
    pub(crate) min_delay: i32,
    pub(crate) max_delay: i32,
    pub(crate) count: i32,
    pub(crate) max_nearby: i32,
    pub(crate) player_range: i32,
    pub(crate) range: i32,
    /// `SpawnData`: what it shows and makes next.
    next: Option<Compound>,
    /// `SpawnPotentials`: what it picks the next from, with their weights. `None` without a
    /// list beside a `SpawnData`: that is then the only one, whatever is written in it.
    potentials: Option<Vec<(i32, Compound)>>,
}

/// The light a `custom_spawn_rules` allows.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Rules {
    pub(crate) block_light: RangeInclusive<i32>,
    pub(crate) sky_light: RangeInclusive<i32>,
}

fn compound<'a>(of: &'a Compound, key: &str) -> Option<&'a Compound> {
    match of.get(key) {
        Some(Tag::Compound(found)) => Some(found),
        _ => None,
    }
}

/// `SpawnData.CODEC`: nothing without an `entity`.
fn spawn_data(data: Option<&Compound>) -> Option<&Compound> {
    data.filter(|data| compound(data, "entity").is_some())
}

/// The `entity` of a `SpawnData`.
fn potential(entry: &Tag) -> Option<(i32, Compound)> {
    let Tag::Compound(entry) = entry else {
        return None;
    };
    let weight = entry.get("weight").and_then(as_integer)?;
    let data = spawn_data(compound(entry, "data"))?;
    (weight >= 0).then(|| (weight, data.clone()))
}

/// `InclusiveRange`: one number, two in a list, or the two under their names; within the
/// light levels, or all of them.
fn light_limit(of: &Compound, key: &str) -> Option<RangeInclusive<i32>> {
    let bounds = match of.get(key) {
        None => Some((0, 15)),
        Some(Tag::List(list)) => match list.as_slice() {
            [low, high] => as_integer(low).zip(as_integer(high)),
            _ => None,
        },
        Some(Tag::IntArray(list)) => match list.as_slice() {
            &[low, high] => Some((low, high)),
            _ => None,
        },
        Some(Tag::Compound(named)) => {
            let get = |key| named.get(key).and_then(as_integer);
            get("min_inclusive").zip(get("max_inclusive"))
        }
        Some(one) => as_integer(one).map(|one| (one, one)),
    };
    // A field which does not parse counts as absent (`lenientOptionalFieldOf`).
    let (low, high) = bounds.filter(|(low, high)| low <= high).unwrap_or((0, 15));
    (low >= 0 && high <= 15).then_some(low..=high)
}

impl Spawner {
    pub(crate) fn read(entity: &Compound) -> Self {
        let number = |key, default| entity.get(key).and_then(as_integer).unwrap_or(default);
        let next = spawn_data(compound(entity, "SpawnData")).cloned();
        let potentials = match entity.get("SpawnPotentials") {
            Some(Tag::List(list)) => list.iter().map(potential).collect::<Option<Vec<_>>>(),
            _ => None,
        };
        // A spawner just placed has neither: its list is empty.
        let potentials = potentials.or_else(|| next.is_none().then(Vec::new));
        Self {
            delay: entity.get("Delay").and_then(as_short).map_or(20, i32::from),
            min_delay: number("MinSpawnDelay", 200),
            max_delay: number("MaxSpawnDelay", 800),
            count: number("SpawnCount", 4),
            max_nearby: number("MaxNearbyEntities", 6),
            player_range: number("RequiredPlayerRange", 16),
            range: number("SpawnRange", 4),
            next,
            potentials,
        }
    }

    pub(crate) fn write(&self, entity: &mut Compound) {
        let fields = [
            ("Delay", self.delay),
            ("MinSpawnDelay", self.min_delay),
            ("MaxSpawnDelay", self.max_delay),
            ("SpawnCount", self.count),
            ("MaxNearbyEntities", self.max_nearby),
            ("RequiredPlayerRange", self.player_range),
            ("SpawnRange", self.range),
        ];
        for (key, value) in fields {
            // `(short)`: the low bits.
            entity.insert(key, Tag::Short(value as i16));
        }
        if let Some(next) = &self.next {
            entity.insert("SpawnData", Tag::Compound(next.clone()));
        }
        if let Some(potentials) = &self.potentials {
            let potentials = potentials.iter().map(|(weight, data)| {
                let mut entry = Compound::new();
                entry.insert("data", Tag::Compound(data.clone()));
                entry.insert("weight", Tag::Int(*weight));
                Tag::Compound(entry)
            });
            entity.insert("SpawnPotentials", Tag::List(potentials.collect()));
        }
    }

    /// `WeightedList.getRandom`: no draw without a weight.
    fn pick(&self, random: &mut LegacyRandom) -> Option<Compound> {
        let Some(potentials) = &self.potentials else {
            // The list of one: drawn all the same.
            random.next_int_bounded(1);
            return self.next.clone();
        };
        let weights = potentials.iter().map(|&(weight, _)| weight);
        let total = weights.fold(0, i32::saturating_add);
        if total <= 0 {
            return None;
        }
        let mut drawn = random.next_int_bounded(total);
        let found = potentials.iter().find(|&&(weight, _)| {
            drawn -= weight;
            drawn < 0
        });
        found.map(|(_, data)| data.clone())
    }

    /// `delay`: the wait until the next attempt, and what comes then. Whether that was
    /// picked anew, which the players are to see.
    pub(crate) fn wait(&mut self, random: &mut LegacyRandom) -> bool {
        let spread = self.max_delay.saturating_sub(self.min_delay);
        self.delay = if spread <= 0 {
            self.min_delay
        } else {
            self.min_delay + random.next_int_bounded(spread)
        };
        let picked = self.pick(random);
        let anew = picked.is_some();
        if anew {
            self.next = picked;
        }
        anew
    }

    /// `getOrCreateNextSpawnData`.
    pub(crate) fn next(&mut self, random: &mut LegacyRandom) -> &Compound {
        if self.next.is_none() {
            self.next = Some(self.pick(random).unwrap_or_else(empty_data));
        }
        self.next.get_or_insert_with(empty_data)
    }
}

pub(crate) fn empty_data() -> Compound {
    let mut data = Compound::new();
    data.insert("entity", Tag::Compound(Compound::new()));
    data
}

/// The creature of a `SpawnData`, with what is said of it.
pub(crate) fn entity_of(data: &Compound) -> Option<&Compound> {
    compound(data, "entity")
}

/// `custom_spawn_rules`: `None` without them, or if a limit is out of the light levels.
pub(crate) fn rules_of(data: &Compound) -> Option<Rules> {
    let rules = compound(data, "custom_spawn_rules")?;
    Some(Rules {
        block_light: light_limit(rules, "block_light_limit")?,
        sky_light: light_limit(rules, "sky_light_limit")?,
    })
}

/// The slots of what a creature wears, by the names its file gives them.
const SLOTS: [&str; 8] = [
    "mainhand", "offhand", "feet", "legs", "chest", "head", "body", "saddle",
];

/// The `equipment` of a spawn data: the loot table to dress the creature from, and the chance
/// of each slot to be dropped, one number standing for all of them.
pub(crate) fn equipment_of(data: &Compound) -> Option<(String, Vec<(&'static str, f32)>)> {
    let Some(Tag::Compound(equipment)) = data.get("equipment") else {
        return None;
    };
    let Some(Tag::String(table)) = equipment.get("loot_table") else {
        return None;
    };
    let table = Identifier::parse(&table.to_string_lossy()).ok()?;
    let chances = match equipment.get("slot_drop_chances") {
        Some(Tag::Compound(each)) => SLOTS
            .into_iter()
            .filter_map(|slot| Some((slot, each.get(slot).and_then(Tag::as_float)?)))
            .collect(),
        Some(all) => all.as_float().map_or_else(Vec::new, |all| {
            SLOTS.into_iter().map(|slot| (slot, all)).collect()
        }),
        None => Vec::new(),
    };
    Some((table.as_str().to_owned(), chances))
}

/// `EquipmentUser.resolveSlot` and `EquipmentSlot.limit`: which slot each of `stacks` goes to,
/// in their order. The first of a slot keeps it, and what is not worn is held.
pub(crate) fn worn(stacks: Vec<Stack>) -> Vec<(&'static str, Stack)> {
    let mut worn: Vec<(&'static str, Stack)> = Vec::new();
    for stack in stacks {
        let equips = stack.kind.equips.as_deref().unwrap_or("mainhand");
        let slot = SLOTS.into_iter().find(|&slot| slot == equips);
        let Some(slot) = slot.filter(|slot| worn.iter().all(|(taken, _)| taken != slot)) else {
            continue;
        };
        let armor = matches!(slot, "feet" | "legs" | "chest" | "head");
        let stack = if armor { stack.with_count(1) } else { stack };
        worn.push((slot, stack));
    }
    worn
}

#[cfg(test)]
mod tests;
