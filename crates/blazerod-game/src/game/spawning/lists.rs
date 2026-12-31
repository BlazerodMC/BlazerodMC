//! What each biome spawns: its `minecraft:gameplay/natural_mob_spawns` attribute.

use std::sync::LazyLock;

use blazerod_data::WORLDGEN;
use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_worldgen::random::RandomSource;
use serde_json::Value;

use crate::mob::Category;

/// One entry of the list of a category in a biome (`MobSpawnSettings.SpawnerData`).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Listed {
    /// The entity type, which the server may not have yet.
    pub(super) kind: String,
    pub(super) weight: i32,
    /// The fewest and the most of a pack.
    pub(super) count: [i32; 2],
}

impl Listed {
    /// `count.sample`: a constant draws nothing.
    pub(super) fn pack(&self, random: &mut impl RandomSource) -> i32 {
        let [fewest, most] = self.count;
        if fewest >= most {
            fewest
        } else {
            fewest + random.next_int_bounded(most - fewest + 1)
        }
    }
}

/// The lists of each biome, by its id then by the category.
static LISTS: LazyLock<Vec<[Vec<Listed>; Category::COUNT]>> = LazyLock::new(|| {
    let names = WORLDGEN_BIOME.registry.entries.iter();
    names
        .map(|name| {
            let json = json(name);
            Category::ALL.map(|category| {
                json.as_ref()
                    .map_or_else(Vec::new, |biome| read(biome, category))
            })
        })
        .collect()
});

/// `creature_world_gen_spawn_probability` of each biome, by its id.
static FIRST: LazyLock<Vec<f32>> = LazyLock::new(|| {
    let names = WORLDGEN_BIOME.registry.entries.iter();
    names
        .map(|name| {
            let attribute = json(name).and_then(|biome| {
                biome
                    .get("attributes")?
                    .get("minecraft:gameplay/creature_world_gen_spawn_probability")?
                    .as_f64()
            });
            // `DEFAULT_CREATURE_WORLD_GEN_SPAWN_PROBABILITY`.
            attribute.map_or(0.1, |found| found as f32)
        })
        .collect()
});

/// The chance of each further pack of a new chunk of the biome `biome`.
pub(super) fn first_probability(biome: u16) -> f32 {
    FIRST.get(usize::from(biome)).copied().unwrap_or(0.0)
}

/// What the data says of the biome `name`.
fn json(name: &str) -> Option<Value> {
    let short = |name: &'static str| name.strip_prefix("minecraft:").unwrap_or(name);
    let biomes = WORLDGEN
        .iter()
        .find(|(registry, _)| *registry == "worldgen/biome")?
        .1;
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    let found = biomes.iter().find(|biome| short(biome.0) == name)?;
    serde_json::from_str(found.1).ok()
}

/// The list of `category` in the biome written `biome`.
fn read(biome: &Value, category: Category) -> Vec<Listed> {
    let spawns = biome
        .get("attributes")
        .and_then(|all| all.get("minecraft:gameplay/natural_mob_spawns"))
        .and_then(|spawns| {
            spawns
                .get("argument")?
                .get("spawns_by_category")?
                .get(name(category))
        });
    entries(spawns)
}

/// The name of a category in the data.
pub(super) fn name(category: Category) -> &'static str {
    match category {
        Category::Creature => "creature",
        Category::Misc => "misc",
        Category::Monster => "monster",
    }
}

/// The entries of a list as the data writes it.
pub(super) fn entries(written: Option<&Value>) -> Vec<Listed> {
    let entries = written.and_then(Value::as_array);
    let number = |value: &Value| value.as_i64().and_then(|n| i32::try_from(n).ok());
    entries
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let count = entry.get("count")?;
            let one = number(count);
            let bound = |end| count.get(end).and_then(number);
            Some(Listed {
                kind: entry.get("type")?.as_str()?.to_owned(),
                weight: number(entry.get("weight")?)?,
                count: match one {
                    Some(one) => [one, one],
                    None => [bound("min_inclusive")?, bound("max_inclusive")?],
                },
            })
        })
        .collect()
}

/// The list of `category` in the biome `biome`.
pub(super) fn list(biome: u16, category: Category) -> &'static [Listed] {
    let lists = LISTS.get(usize::from(biome));
    lists.map_or(&[], |lists| &lists[category.index()])
}

/// `WeightedList.getRandom`: an entry with the chance of its weight. An empty list draws
/// nothing.
pub(super) fn pick<'a>(list: &'a [Listed], random: &mut impl RandomSource) -> Option<&'a Listed> {
    let total: i32 = list.iter().map(|entry| entry.weight).sum();
    if total <= 0 {
        return None;
    }
    let mut left = random.next_int_bounded(total);
    list.iter().find(|entry| {
        left -= entry.weight;
        left < 0
    })
}
