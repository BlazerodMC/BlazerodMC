//! The effects of the enchantments, read from the definitions the client is sent
//! (`synced::ENCHANTMENT`): the slots they work in and their values which grow with the level.

use blazerod_data::Item;
use std::sync::LazyLock;

use blazerod_data::synced::{ENCHANTMENT, TAGS};
use blazerod_nbt::{Compound, Tag, read_network};
use blazerod_worldgen::random::RandomSource;

use crate::game::wear::item_in;
use crate::player::{codec_int, number};

/// The definition of the enchantment `name`.
pub(crate) fn definition(name: &str) -> Option<Compound> {
    let id = ENCHANTMENT.registry.id(name)?;
    let entry = ENCHANTMENT.values.get(usize::from(id))?;
    match read_network(entry.nbt, u64::MAX) {
        Ok((Some(Tag::Compound(definition)), _)) => Some(definition),
        _ => None,
    }
}

/// What a menu reads of an enchantment, so that no click decodes a definition.
#[derive(Debug)]
pub(crate) struct Facts {
    pub max_level: i32,
    /// The price of each of its levels at an anvil.
    pub anvil_cost: i32,
    /// `supported_items`: a tag, a name or a list of names.
    supported: Tag,
    /// One bit for each enchantment, by ID, which may not be on an item with this one; its own
    /// among them.
    excludes: u64,
}

impl Facts {
    /// `Enchantment.canEnchant`.
    pub(crate) fn supports(&self, item: Item) -> bool {
        among(&self.supported, item)
    }

    /// Whether the enchantment of ID `other` may not go with this one (`areCompatible`).
    pub(crate) fn excludes(&self, other: usize) -> bool {
        self.excludes >> other & 1 != 0
    }
}

/// Whether the items of `set`, a tag, a name or a list of names, hold `item`.
pub(crate) fn among(set: &Tag, item: Item) -> bool {
    match set {
        Tag::List(all) => all.iter().any(|one| among(one, item)),
        Tag::String(set) => item_in(&set.to_string_lossy(), item),
        _ => false,
    }
}

/// Whether `set`, a tag, a name or a list of names of enchantments, holds `name`.
fn lists(set: &Tag, name: &str) -> bool {
    match set {
        Tag::List(all) => all.iter().any(|one| lists(one, name)),
        Tag::String(set) => {
            let set = set.to_string_lossy();
            let Some(tag) = set.strip_prefix('#') else {
                return set == name;
            };
            let of = TAGS
                .iter()
                .find(|t| t.registry == ENCHANTMENT.registry.name);
            let ids = of.and_then(|t| t.tags.iter().find(|t| t.0 == tag));
            let id = ENCHANTMENT.registry.id(name);
            ids.is_some_and(|t| id.is_some_and(|id| t.1.contains(&id)))
        }
        _ => false,
    }
}

/// The facts of every enchantment, by ID, read once.
static FACTS: LazyLock<Vec<Facts>> = LazyLock::new(|| {
    let names = ENCHANTMENT.registry.entries;
    assert!(names.len() <= 64, "one bit for each");
    let all: Vec<Compound> = names
        .iter()
        .map(|name| definition(name).unwrap_or_default())
        .collect();
    let shuns = |at: usize, other: usize| {
        let set = all[at].get("exclusive_set");
        set.is_some_and(|set| lists(set, names[other]))
    };
    let facts = names.iter().enumerate().map(|(at, _)| {
        let number = |key| all[at].get(key).and_then(codec_int).unwrap_or(0);
        let excluded =
            (0..names.len()).filter(|&other| other == at || shuns(at, other) || shuns(other, at));
        Facts {
            max_level: number("max_level"),
            anvil_cost: number("anvil_cost"),
            supported: all[at]
                .get("supported_items")
                .cloned()
                .unwrap_or(Tag::Int(0)),
            excludes: excluded.fold(0, |bits, other| bits | 1 << other),
        }
    });
    facts.collect()
});

/// The ID of the enchantment `name` and its facts.
pub(crate) fn facts(name: &str) -> Option<(usize, &'static Facts)> {
    let id = usize::from(ENCHANTMENT.registry.id(name)?);
    Some((id, FACTS.get(id)?))
}

/// What an enchantment needs to be drawn for an item, besides what a menu reads of any.
#[derive(Debug)]
pub(crate) struct Selectable {
    pub name: &'static str,
    /// Its ID in the registry.
    pub id: usize,
    pub facts: &'static Facts,
    weight: i32,
    /// The base and the step of the least and the largest cost.
    min_cost: (i32, i32),
    max_cost: (i32, i32),
    primary: Option<Tag>,
}

/// Every enchantment, by ID, read once.
static SELECTABLE: LazyLock<Vec<Selectable>> = LazyLock::new(|| {
    let names = ENCHANTMENT.registry.entries.iter().copied();
    let read = names.enumerate().filter_map(|(id, name)| {
        let (facts, definition) = (FACTS.get(id)?, definition(name)?);
        let number = |of: Option<&Tag>| of.and_then(codec_int).unwrap_or(0);
        let cost = |field| match definition.get(field) {
            Some(Tag::Compound(cost)) => (
                number(cost.get("base")),
                number(cost.get("per_level_above_first")),
            ),
            _ => (0, 0),
        };
        Some(Selectable {
            name,
            id,
            facts,
            weight: number(definition.get("weight")),
            min_cost: cost("min_cost"),
            max_cost: cost("max_cost"),
            primary: definition.get("primary_items").cloned(),
        })
    });
    read.collect()
});

/// What is drawn of the enchantment of ID `id`.
pub(crate) fn selectable(id: u16) -> Option<&'static Selectable> {
    SELECTABLE.iter().find(|one| one.id == usize::from(id))
}

/// One of `among` with its level, by weight (`WeightedRandom`).
fn weighted(
    random: &mut dyn RandomSource,
    among: &[(&'static Selectable, i32)],
) -> Option<(&'static Selectable, i32)> {
    let total: i32 = among.iter().map(|one| one.0.weight).sum();
    if total <= 0 {
        return None;
    }
    let mut left = random.next_int_bounded(total);
    among.iter().copied().find(|one| {
        left -= one.0.weight;
        left < 0
    })
}

/// `EnchantmentHelper.selectEnchantment`: what `cost` levels draw from `from`, in its order,
/// for an item of this enchantability. The draws are vanilla's, in number and order.
pub(crate) fn select(
    random: &mut dyn RandomSource,
    item: Item,
    enchantability: i32,
    cost: i32,
    from: &[&'static Selectable],
) -> Vec<(&'static Selectable, i32)> {
    let spread = enchantability / 4 + 1;
    // Java's `int` wraps round: a pack may ask for any number of levels.
    let power = cost
        .wrapping_add(1)
        .wrapping_add(random.next_int_bounded(spread))
        .wrapping_add(random.next_int_bounded(spread));
    // Then up to 15% more or less, rounded half up as Java does.
    let span = (random.next_float() + random.next_float() - 1.0) * 0.15;
    let whole = power as f32;
    let mut power = (((whole + whole * span) + 0.5).floor() as i32).max(1);
    let mut available: Vec<(&'static Selectable, i32)> = Vec::new();
    for &one in from {
        let primary = one.primary.as_ref().is_none_or(|set| among(set, item));
        if item != Item::BOOK && !(one.facts.supports(item) && primary) {
            continue;
        }
        let cost = |(base, step): (i32, i32), level: i32| base + step * (level - 1);
        let level = (1..=one.facts.max_level).rev().find(|&level| {
            power >= cost(one.min_cost, level) && power <= cost(one.max_cost, level)
        });
        available.extend(level.map(|level| (one, level)));
    }
    let mut drawn: Vec<(&'static Selectable, i32)> = Vec::new();
    if !available.is_empty() {
        drawn.extend(weighted(random, &available));
        while random.next_int_bounded(50) <= power {
            if let Some(&(last, _)) = drawn.last() {
                available.retain(|&(other, _)| !last.facts.excludes(other.id));
            }
            if available.is_empty() {
                break;
            }
            drawn.extend(weighted(random, &available));
            power /= 2;
        }
    }
    drawn
}

/// `EquipmentSlotGroup.test` for a slot of a player, named as `EquipmentSlot` names it.
pub(crate) fn in_group(group: &str, slot: &str) -> bool {
    let hand = matches!(slot, "mainhand" | "offhand");
    let armor = matches!(slot, "feet" | "legs" | "chest" | "head");
    group == slot || group == "any" || (group == "hand" && hand) || (group == "armor" && armor)
}

/// `Enchantment.matchingSlot`.
pub(crate) fn works_in(definition: &Compound, slot: &str) -> bool {
    let Some(Tag::List(groups)) = definition.get("slots") else {
        return false;
    };
    let matches = |group: &Tag| match group {
        Tag::String(group) => in_group(&group.to_string_lossy(), slot),
        _ => false,
    };
    groups.iter().any(matches)
}

/// The list of effects of the component `name` (`minecraft:attributes`, ...).
pub(crate) fn effects<'a>(definition: &'a Compound, name: &str) -> &'a [Tag] {
    let Some(Tag::Compound(effects)) = definition.get("effects") else {
        return &[];
    };
    match effects.get(name) {
        Some(Tag::List(list)) => list,
        _ => &[],
    }
}

/// Whether an `item_damage` requirement holds for `item`: `match_tool` on items, maybe `inverted`,
/// the only shapes in vanilla.
fn holds(requirements: &Compound, item: Item) -> Option<bool> {
    let Some(Tag::String(kind)) = requirements.get("type") else {
        return None;
    };
    match kind.to_string_lossy().as_str() {
        "minecraft:inverted" => match requirements.get("term") {
            Some(Tag::Compound(term)) => holds(term, item).map(|held| !held),
            _ => None,
        },
        "minecraft:match_tool" => {
            let Some(Tag::Compound(predicate)) = requirements.get("predicate") else {
                return None;
            };
            match predicate.get("items") {
                Some(Tag::String(set)) => Some(item_in(&set.to_string_lossy(), item)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// `RemoveBinomial.process`: what is left of `n` points, each taken away with the chance `p`;
/// drawn at once beyond 128 of them.
pub(crate) fn remove_binomial(n: f32, p: f32, random: &mut dyn RandomSource) -> f32 {
    let mut drop = 0_i32;
    if n > 128.0 && n * p >= 20.0 && n * (1.0 - p) >= 20.0 {
        let mean = f64::from(n * p).floor();
        let sigma = f64::from(n * p * (1.0 - p)).sqrt();
        // `Math.round`.
        drop = (mean + random.next_gaussian() * sigma + 0.5).floor() as i32;
        drop = drop.clamp(0, n as i32);
    } else {
        // Vanilla's definition keeps `n` under some thousands here.
        let mut point = 0_i32;
        while (point as f32) < n && point < 1 << 16 {
            drop += i32::from(random.next_float() < p);
            point += 1;
        }
    }
    n - drop as f32
}

/// `Enchantment.modifyDurabilityChange`.
pub(crate) fn durability_change(
    name: &str,
    level: i32,
    item: Item,
    mut amount: f32,
    random: &mut dyn RandomSource,
) -> f32 {
    let Some(definition) = definition(name) else {
        return amount;
    };
    for entry in effects(&definition, "minecraft:item_damage") {
        let Tag::Compound(entry) = entry else {
            continue;
        };
        let applies = match entry.get("requirements") {
            None => true,
            Some(Tag::Compound(requirements)) => holds(requirements, item) == Some(true),
            Some(_) => false,
        };
        let Some(Tag::Compound(effect)) = entry.get("effect") else {
            continue;
        };
        let kind = effect.get("type");
        let binomial = matches!(kind, Some(Tag::String(k))
            if k.to_string_lossy() == "minecraft:remove_binomial");
        let chance = effect.get("chance").and_then(|c| at_level(c, level));
        if let (true, true, Some(chance)) = (applies, binomial, chance) {
            amount = remove_binomial(amount, chance, random);
        }
    }
    amount
}

/// `LevelBasedValue.calculate`, in the shapes which the enchantments read here use: a constant,
/// `linear`, `levels_squared` and `fraction`.
pub(crate) fn at_level(value: &Tag, level: i32) -> Option<f32> {
    let Tag::Compound(value) = value else {
        return number(value).map(|constant| constant as f32);
    };
    let float = |key| value.get(key).and_then(number).map(|v| v as f32);
    let Some(Tag::String(kind)) = value.get("type") else {
        return None;
    };
    match kind.to_string_lossy().as_str() {
        "minecraft:linear" => {
            Some(float("base")? + float("per_level_above_first")? * (level - 1) as f32)
        }
        "minecraft:levels_squared" => Some(level.saturating_mul(level) as f32 + float("added")?),
        "minecraft:fraction" => {
            let denominator = at_level(value.get("denominator")?, level)?;
            let numerator = at_level(value.get("numerator")?, level)?;
            Some(match denominator == 0.0 {
                true => 0.0,
                false => numerator / denominator,
            })
        }
        _ => None,
    }
}
