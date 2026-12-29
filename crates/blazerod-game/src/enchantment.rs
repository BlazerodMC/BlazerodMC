//! The effects of the enchantments, read from the definitions the client is sent
//! (`synced::ENCHANTMENT`): the slots they work in and their values which grow with the level.

use blazerod_data::Item;
use blazerod_data::synced::ENCHANTMENT;
use blazerod_nbt::{Compound, Tag, read_network};
use blazerod_worldgen::random::RandomSource;

use crate::game::wear::item_in;
use crate::player::number;

/// The definition of the enchantment `name`.
pub(crate) fn definition(name: &str) -> Option<Compound> {
    let id = ENCHANTMENT.registry.id(name)?;
    let entry = ENCHANTMENT.values.get(usize::from(id))?;
    match read_network(entry.nbt, u64::MAX) {
        Ok((Some(Tag::Compound(definition)), _)) => Some(definition),
        _ => None,
    }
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
