//! `Mob.finalizeSpawn` for a creature of a structure, on what was saved of it, drawn from
//! the generator of the region (`level.getRandom()`), one creature after the other. The
//! difficulty is that of a new world on normal, where nothing is raised by it, and the
//! moon is full, as on its first day.
//!
//! Not done: the chicken one baby zombie villager in twenty may ride; what a zombie
//! villager draws from its own random, its `spawn_reinforcements` base and the bonus of
//! its knockback resistance.

use blazerod_data::synced;
use blazerod_nbt::{Compound, Tag};

use crate::feature::{self, Level};
use crate::random::{PositionalFactory, RandomSource};
use crate::region::Region;

const WARM: &str = "minecraft:spawns_warm_variant_farm_animals";
const COLD: &str = "minecraft:spawns_cold_variant_farm_animals";

/// What the templates hold under names vanilla no longer reads, so does not write back.
const DEAD: &[&str] = &[
    "ArmorItems",
    "CatType",
    "Dimension",
    "HandItems",
    "Leashed",
    "OwnerUUID",
    "Riches",
    "Willing",
    "food_level",
    "lastRestock",
];

pub(super) fn upgrade(saved: &mut Compound) {
    let mut kept = Compound::new();
    for (name, tag) in saved.iter() {
        if !DEAD.iter().any(|dead| name == *dead) {
            kept.insert(name.clone(), tag.clone());
        }
    }
    *saved = kept;
}

/// Whether the biome `id` is in the tag `tag`.
fn tagged(id: u16, tag: &str) -> bool {
    feature::tag("minecraft:worldgen/biome", tag).is_ok_and(|ids| ids.contains(&id))
}

/// `SheepColorSpawnRules`: the colour of a sheep made in the biome `biome`. The warm ones
/// are mostly brown, the cold ones black, the others white, one in five hundred of which is
/// pink.
pub fn sheep_color(biome: Option<u16>, random: &mut impl RandomSource) -> u8 {
    let fits = |tag| biome.is_some_and(|biome| tagged(biome, tag));
    // White 0, light gray 8, gray 7, black 15, brown 12, pink 6: each list in its order, the
    // last the common colour of the climate.
    let (rare, common): ([(u8, i32); 4], u8) = if fits(WARM) {
        ([(7, 5), (8, 5), (0, 5), (15, 3)], 12)
    } else if fits(COLD) {
        ([(8, 5), (7, 5), (0, 5), (12, 3)], 15)
    } else {
        ([(15, 5), (7, 5), (8, 5), (12, 3)], 0)
    };
    let mut drawn = random.next_int_bounded(100);
    for (color, weight) in rare {
        drawn -= weight;
        if drawn < 0 {
            return color;
        }
    }
    if random.next_int_bounded(500) < 499 {
        common
    } else {
        6
    }
}

/// `Hoglin.finalizeSpawn`, before that of every animal and creature: one in five is young.
pub fn hoglin_young(random: &mut impl RandomSource) -> bool {
    random.next_float() < 0.2
}

/// One of `names`, which is not empty, under its namespace.
fn drawn(names: &[&str], random: &mut impl RandomSource) -> Tag {
    let drawn = names[random.next_int_bounded(names.len() as i32) as usize];
    let namespace = if drawn.contains(':') {
        ""
    } else {
        "minecraft:"
    };
    Tag::String(format!("{namespace}{drawn}").as_str().into())
}

/// Finishes the creature saved in `saved`, which stands at `pos`. An armor stand is none.
pub(super) fn finalize(
    saved: &mut Compound,
    region: &mut Region<'_>,
    factory: &PositionalFactory,
    zoom_seed: i64,
    pos: [f64; 3],
) {
    let kinds = [
        "allay",
        "camel",
        "cat",
        "cow",
        "hoglin",
        "horse",
        "iron_golem",
        "pig",
        "piglin",
        "piglin_brute",
        "sheep",
        "villager",
        "zombie_villager",
    ];
    let Some(Tag::String(id)) = saved.get("id") else {
        return;
    };
    let named = |kind: &&str| *id == *format!("minecraft:{kind}").as_str();
    let Some(kind) = kinds.into_iter().find(named) else {
        return;
    };
    // The follow range of its kind, the base of the bonus every creature is given.
    let follow_range = match kind {
        "zombie_villager" => 35.0,
        "piglin_brute" => 12.0,
        _ => 16.0,
    };
    let [x, y, z] = pos.map(|at| at.floor() as i32);
    let [x, y, z] = crate::biome::zoom(zoom_seed, x, y, z);
    let biome = region.biome([x, y, z].map(|quart| quart.wrapping_mul(4)));
    let random = region.random(factory);
    match kind {
        "pig" | "cow" => {
            let climate = if tagged(biome, WARM) {
                "warm"
            } else if tagged(biome, COLD) {
                "cold"
            } else {
                "temperate"
            };
            saved.insert("variant", drawn(&[climate], random));
            let sounds = if kind == "pig" {
                &synced::PIG_SOUND_VARIANT
            } else {
                &synced::COW_SOUND_VARIANT
            };
            saved.insert("sound_variant", drawn(sounds.registry.entries, random));
        }
        "sheep" => {
            let color = sheep_color(Some(biome), random);
            saved.insert("Color", Tag::Byte(color as i8));
        }
        "horse" => horse(saved, random),
        // A child hits for less (`ageBoundaryReached`).
        "hoglin" => {
            if hoglin_young(random) {
                saved.insert("Age", Tag::Int(-24_000));
                let weak = attribute(saved, "minecraft:attack_damage", 0.5);
                weak.insert("base", Tag::Double(0.5));
            }
        }
        "piglin" => piglin(saved, random),
        "piglin_brute" => brute(saved, pos),
        // What vanilla's saves and the template does not have: its full health, and for
        // a villager an empty stomach, no restock and no gossip decay yet.
        "camel" => absent(saved, "Health", Tag::Float(32.0)),
        "villager" => {
            absent(saved, "FoodLevel", Tag::Byte(0));
            absent(saved, "LastRestock", Tag::Long(0));
            absent(saved, "LastGossipDecay", Tag::Long(0));
            absent(saved, "RestocksToday", Tag::Int(0));
        }
        _ => {}
    }
    mob(saved, follow_range, random);
    match kind {
        "cat" => {
            let variants = synced::CAT_VARIANT.registry.entries;
            saved.insert("variant", drawn(variants, random));
            let sounds = synced::CAT_SOUND_VARIANT.registry.entries;
            saved.insert("sound_variant", drawn(sounds, random));
        }
        "zombie_villager" => zombie(saved, random),
        _ => {}
    }
    // Its type is that of the template: saved villager data counts as final.
    if saved.get("VillagerData").is_some() {
        saved.insert("VillagerDataFinalized", Tag::Byte(1));
    }
}

/// `Piglin.finalizeSpawn` of one of a structure: the time before its first hunt, then each
/// piece of golden armor one time in ten for a grown one, then whether what it holds or
/// wears is enchanted, which at this difficulty is never.
fn piglin(saved: &mut Compound, random: &mut impl RandomSource) {
    // `TimeUtil.rangeOfSeconds(30, 120)`.
    let first = 600 + random.next_int_bounded(1801);
    let mut hunted = Compound::new();
    hunted.insert("value", Tag::Byte(1));
    hunted.insert("ttl", Tag::Long(first.into()));
    remember(saved, "minecraft:hunted_recently", hunted);
    let grown = saved.get("IsBaby").and_then(Tag::as_int).unwrap_or(0) == 0;
    if grown {
        for (slot, piece) in [
            ("head", "minecraft:golden_helmet"),
            ("chest", "minecraft:golden_chestplate"),
            ("legs", "minecraft:golden_leggings"),
            ("feet", "minecraft:golden_boots"),
        ] {
            if random.next_float() < 0.1 {
                wear(saved, slot, piece);
            }
        }
    }
    let Some(Tag::Compound(worn)) = saved.get("equipment") else {
        return;
    };
    let drawn = ["mainhand", "feet", "legs", "chest", "head"];
    for _ in drawn.into_iter().filter(|slot| worn.get(slot).is_some()) {
        random.next_float();
    }
}

/// `PiglinBrute.finalizeSpawn`: where it stands is its home, and it holds a golden axe.
fn brute(saved: &mut Compound, pos: [f64; 3]) {
    let at = pos.map(|c| c.floor() as i32);
    let mut home = Compound::new();
    home.insert("dimension", Tag::String("minecraft:the_nether".into()));
    home.insert("pos", Tag::IntArray(at.to_vec()));
    let mut memory = Compound::new();
    memory.insert("value", Tag::Compound(home));
    remember(saved, "minecraft:home", memory);
    wear(saved, "mainhand", "minecraft:golden_axe");
}

fn compound(tag: Option<&Tag>) -> Compound {
    match tag {
        Some(Tag::Compound(data)) => data.clone(),
        _ => Compound::new(),
    }
}

/// Puts `memory` among those of its brain.
fn remember(saved: &mut Compound, name: &str, memory: Compound) {
    let mut brain = compound(saved.get("Brain"));
    let mut memories = compound(brain.get("memories"));
    memories.insert(name, Tag::Compound(memory));
    brain.insert("memories", Tag::Compound(memories));
    saved.insert("Brain", Tag::Compound(brain));
}

/// `setItemSlot` of one `item`.
fn wear(saved: &mut Compound, slot: &str, item: &str) {
    let mut stack = Compound::new();
    stack.insert("id", Tag::String(item.into()));
    stack.insert("count", Tag::Int(1));
    let mut worn = compound(saved.get("equipment"));
    worn.insert(slot, Tag::Compound(stack));
    saved.insert("equipment", Tag::Compound(worn));
}

fn absent(saved: &mut Compound, key: &str, value: Tag) {
    if saved.get(key).is_none() {
        saved.insert(key, value);
    }
}

/// `Mob.finalizeSpawn`: a follow range a little off, if it has none yet, and one in twenty
/// is left-handed.
fn mob(saved: &mut Compound, follow_range: f64, random: &mut impl RandomSource) {
    const BONUS: &str = "minecraft:random_spawn_bonus";
    let attribute = attribute(saved, "minecraft:follow_range", follow_range);
    let mut modifiers = match attribute.get("modifiers") {
        Some(Tag::List(modifiers)) => modifiers.clone(),
        _ => Vec::new(),
    };
    let is_bonus = |modifier: &Tag| match modifier {
        Tag::Compound(m) => m.get("id") == Some(&Tag::String(BONUS.into())),
        _ => false,
    };
    if !modifiers.iter().any(is_bonus) {
        let mut bonus = Compound::new();
        bonus.insert("id", Tag::String(BONUS.into()));
        let amount = random.triangle(0.0, 0.114_850_000_000_000_01);
        bonus.insert("amount", Tag::Double(amount));
        bonus.insert("operation", Tag::String("add_multiplied_base".into()));
        modifiers.push(Tag::Compound(bonus));
    }
    attribute.insert("modifiers", Tag::List(modifiers));
    let left = random.next_float() < 0.05;
    saved.insert("LeftHanded", Tag::Byte(i8::from(left)));
}

/// The attribute `id` of those saved, added with `base` if it is not there.
fn attribute<'a>(saved: &'a mut Compound, id: &str, base: f64) -> &'a mut Compound {
    if !matches!(saved.get("attributes"), Some(Tag::List(_))) {
        saved.insert("attributes", Tag::List(Vec::new()));
    }
    let Some(Tag::List(list)) = saved.get_mut("attributes") else {
        unreachable!("a list was just made sure of");
    };
    let name = Tag::String(id.into());
    let is_it = |tag: &Tag| matches!(tag, Tag::Compound(a) if a.get("id") == Some(&name));
    let at = list.iter().position(is_it).unwrap_or_else(|| {
        let mut attribute = Compound::new();
        attribute.insert("id", name.clone());
        attribute.insert("base", Tag::Double(base));
        list.push(Tag::Compound(attribute));
        list.len() - 1
    });
    let Tag::Compound(attribute) = &mut list[at] else {
        unreachable!("found or made as a compound");
    };
    attribute
}

/// `Horse.finalizeSpawn`: coat and markings, then health, speed and jump.
fn horse(saved: &mut Compound, random: &mut impl RandomSource) {
    let coat = random.next_int_bounded(7);
    let markings = random.next_int_bounded(5);
    saved.insert("Variant", Tag::Int(coat | markings << 8));
    let health =
        15.0 + f64::from(random.next_int_bounded(8)) + f64::from(random.next_int_bounded(9));
    let mut three =
        |start: f64, step: f64| (0..3).fold(start, |sum, _| sum + random.next_double() * step);
    let speed = three(f64::from(0.45_f32), 0.3) * 0.25;
    let jump = three(f64::from(0.4_f32), 0.2);
    for (name, value) in [
        ("minecraft:max_health", health),
        ("minecraft:movement_speed", speed),
        ("minecraft:jump_strength", jump),
    ] {
        attribute(saved, name, value).insert("base", Tag::Double(value));
    }
    // More than its new most is taken down to it.
    if let Some(&Tag::Float(now)) = saved.get("Health") {
        saved.insert("Health", Tag::Float(now.min(health as f32)));
    }
}

/// What `Zombie.finalizeSpawn` draws from the region after its `Mob` part.
fn zombie(saved: &mut Compound, random: &mut impl RandomSource) {
    // Whether it picks up loot: never at this difficulty.
    random.next_float();
    saved.insert("CanPickUpLoot", Tag::Byte(0));
    if random.next_float() < 0.05 {
        saved.insert("IsBaby", Tag::Byte(1));
        // A chicken to ride: one close by, else a new one.
        if random.next_float() >= 0.05 {
            random.next_float();
        }
    }
    // Whether it breaks doors, then the armour of any monster: never at this difficulty.
    random.next_float();
    saved.insert("CanBreakDoors", Tag::Byte(0));
    random.next_float();
    if random.next_float() < 0.01 {
        let held = match random.next_int_bounded(6) {
            0 => "minecraft:iron_sword",
            1 => "minecraft:iron_spear",
            _ => "minecraft:iron_shovel",
        };
        let mut stack = Compound::new();
        stack.insert("id", Tag::String(held.into()));
        stack.insert("count", Tag::Int(1));
        let mut equipment = Compound::new();
        equipment.insert("mainhand", Tag::Compound(stack));
        saved.insert("equipment", Tag::Compound(equipment));
        // Whether it is enchanted.
        random.next_float();
    }
}

#[cfg(test)]
mod tests;
