use std::sync::Arc;

use blazerod_data::{Block, BlockState, synced::WORLDGEN_BIOME};
use blazerod_world::{
    ChunkPos,
    chunk::Chunk,
    section::{Biomes, Blocks, Section},
};

use super::*;
use crate::region::ProtoChunk;

/// Nine chunks of air, all of the biome `name`.
fn air(name: &str) -> [ProtoChunk; 9] {
    let biome = WORLDGEN_BIOME.registry.id(name).unwrap();
    let count = WORLDGEN_BIOME.registry.entries.len() as u16;
    std::array::from_fn(|i| {
        let pos = ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        };
        let sections = (0..24).map(|_| {
            let air = Block::AIR.default_state().id();
            let blocks = Blocks::new(air, BlockState::COUNT);
            Arc::new(Section::from_parts(blocks, Biomes::new(biome, count)))
        });
        ProtoChunk::new(Chunk::new(pos, -64, sections.collect()))
    })
}

fn creature(kind: &str) -> Compound {
    let mut saved = Compound::new();
    let id = format!("minecraft:{kind}");
    saved.insert("id", Tag::String(id.as_str().into()));
    saved
}

/// `saved` finished in the biome `biome`, and what the region draws next.
fn finished(mut saved: Compound, biome: &str, seed: i64) -> (Compound, i64) {
    let mut protos = air(biome);
    let region = &mut Region::new(&mut protos);
    let factory = PositionalFactory::Legacy { seed };
    finalize(&mut saved, region, &factory, 0, [8.5, 64.0, 8.5]);
    (saved, region.random(&factory).next_long())
}

fn text(saved: &Compound, key: &str) -> String {
    match saved.get(key) {
        Some(Tag::String(text)) => text.to_string_lossy(),
        other => panic!("{key}: {other:?}"),
    }
}

fn attributes(saved: &Compound) -> Vec<&Compound> {
    let Some(Tag::List(list)) = saved.get("attributes") else {
        panic!("no attributes");
    };
    list.iter()
        .map(|tag| match tag {
            Tag::Compound(compound) => compound,
            other => panic!("{other:?}"),
        })
        .collect()
}

fn base(saved: &Compound, id: &str) -> f64 {
    let found = attributes(saved)
        .into_iter()
        .find(|a| text(a, "id") == format!("minecraft:{id}"));
    match found.and_then(|a| a.get("base")) {
        Some(&Tag::Double(base)) => base,
        other => panic!("{id}: {other:?}"),
    }
}

#[test]
fn names_vanilla_no_longer_reads_are_dropped() {
    let mut saved = creature("cat");
    for name in DEAD {
        saved.insert(*name, Tag::Int(1));
    }
    saved.insert("LastRestock", Tag::Long(3));
    upgrade(&mut saved);
    let mut kept = creature("cat");
    kept.insert("LastRestock", Tag::Long(3));
    assert_eq!(saved, kept);
}

#[test]
fn what_is_no_creature_of_a_village_is_left_and_draws_nothing() {
    let (_, untouched) = finished(Compound::new(), "minecraft:plains", 5);
    for kind in ["armor_stand", "piglin", "hoglin"] {
        let (saved, next) = finished(creature(kind), "minecraft:plains", 5);
        assert_eq!((saved, next), (creature(kind), untouched), "{kind}");
    }
}

#[test]
fn a_bonus_already_there_is_kept() {
    let (once, _) = finished(creature("iron_golem"), "minecraft:plains", 5);
    assert_eq!(base(&once, "follow_range"), 16.0);
    let (twice, _) = finished(once.clone(), "minecraft:plains", 6);
    assert_eq!(once.get("attributes"), twice.get("attributes"));
    // Without one, a bonus costs two doubles and the hand one float.
    let factory = PositionalFactory::Legacy { seed: 5 };
    let after = |doubles: u32| {
        let mut random = factory.at(0, 0, 0);
        for _ in 0..doubles {
            random.next_double();
        }
        random.next_float();
        random.next_long()
    };
    assert_eq!(finished(once, "minecraft:plains", 5).1, after(0));
    let fresh = finished(creature("iron_golem"), "minecraft:plains", 5);
    assert_eq!(fresh.1, after(2));
}

#[test]
fn farm_animals_are_of_the_climate_of_their_biome() {
    let biomes = [
        ("minecraft:plains", "minecraft:temperate"),
        ("minecraft:desert", "minecraft:warm"),
        ("minecraft:snowy_plains", "minecraft:cold"),
    ];
    for (biome, variant) in biomes {
        for (kind, voices) in [("pig", 3), ("cow", 2)] {
            let found: std::collections::BTreeSet<String> = (0..60)
                .map(|seed| {
                    let (saved, _) = finished(creature(kind), biome, seed);
                    assert_eq!(text(&saved, "variant"), variant, "{kind} {biome}");
                    text(&saved, "sound_variant")
                })
                .collect();
            assert_eq!(found.len(), voices, "{kind}: {found:?}");
        }
    }
}

#[test]
fn a_cat_is_any_of_the_cats_and_the_villagers_keep_their_type() {
    let found: std::collections::BTreeSet<String> = (0..300)
        .map(|seed| {
            let (saved, _) = finished(creature("cat"), "minecraft:plains", seed);
            text(&saved, "variant")
        })
        .collect();
    assert_eq!(found.len(), synced::CAT_VARIANT.registry.entries.len());
    let mut villager = creature("villager");
    villager.insert("VillagerData", Tag::Compound(Compound::new()));
    let (saved, _) = finished(villager, "minecraft:desert", 1);
    assert_eq!(
        saved.get("VillagerData"),
        Some(&Tag::Compound(Compound::new()))
    );
    assert_eq!(saved.get("VillagerDataFinalized"), Some(&Tag::Byte(1)));
    let (cat, _) = finished(creature("cat"), "minecraft:plains", 1);
    assert_eq!(cat.get("VillagerDataFinalized"), None);
}

#[test]
fn one_in_twenty_is_left_handed() {
    let left = (0..4000)
        .filter(|&seed| {
            let (saved, _) = finished(creature("camel"), "minecraft:plains", seed);
            saved.get("LeftHanded") == Some(&Tag::Byte(1))
        })
        .count();
    assert!((150..250).contains(&left), "{left}");
}

#[test]
fn a_horse_is_drawn_and_its_health_taken_down_to_its_new_most() {
    let mut coats = std::collections::BTreeSet::new();
    for seed in 0..300 {
        let mut horse = creature("horse");
        horse.insert("Health", Tag::Float(23.0));
        let (saved, _) = finished(horse, "minecraft:plains", seed);
        let Some(&Tag::Int(variant)) = saved.get("Variant") else {
            panic!("no variant");
        };
        coats.insert((variant & 255, variant >> 8));
        let most = base(&saved, "max_health");
        assert!((15.0..=30.0).contains(&most) && most.fract() == 0.0);
        let health = Tag::Float(23.0_f32.min(most as f32));
        assert_eq!(saved.get("Health"), Some(&health));
        let speed = base(&saved, "movement_speed");
        assert!((0.1125..0.3376).contains(&speed), "{speed}");
        let jump = base(&saved, "jump_strength");
        assert!((0.4..1.0001).contains(&jump), "{jump}");
    }
    assert_eq!(coats.len(), 7 * 5);
}

#[test]
fn a_zombie_villager_may_be_a_baby_or_hold_something() {
    let (mut babies, mut held) = (0, std::collections::BTreeSet::new());
    for seed in 0..6000 {
        let saved = creature("zombie_villager");
        let (saved, _) = finished(saved, "minecraft:plains", seed);
        assert_eq!(base(&saved, "follow_range"), 35.0);
        assert_eq!(saved.get("CanPickUpLoot"), Some(&Tag::Byte(0)));
        assert_eq!(saved.get("CanBreakDoors"), Some(&Tag::Byte(0)));
        babies += u32::from(saved.get("IsBaby") == Some(&Tag::Byte(1)));
        if let Some(Tag::Compound(equipment)) = saved.get("equipment") {
            let Some(Tag::Compound(stack)) = equipment.get("mainhand") else {
                panic!("{equipment:?}");
            };
            assert_eq!(stack.get("count"), Some(&Tag::Int(1)));
            held.insert(text(stack, "id"));
        }
    }
    assert!((220..380).contains(&babies), "{babies}");
    let all = ["iron_shovel", "iron_spear", "iron_sword"];
    assert!(
        held.iter()
            .eq(all.map(|name| format!("minecraft:{name}")).iter())
    );
}

#[test]
fn a_sheep_is_coloured_for_its_climate() {
    let commonest = |biome| {
        let mut counts = std::collections::BTreeMap::new();
        for seed in 0..600 {
            let (saved, _) = finished(creature("sheep"), biome, seed);
            let Some(&Tag::Byte(color)) = saved.get("Color") else {
                panic!("no colour");
            };
            *counts.entry(color).or_insert(0) += 1;
        }
        assert_eq!(counts.keys().filter(|&&c| c != 6).count(), 5, "{counts:?}");
        counts.into_iter().max_by_key(|c| c.1).unwrap().0
    };
    assert_eq!(commonest("minecraft:plains"), 0);
    assert_eq!(commonest("minecraft:desert"), 12);
    assert_eq!(commonest("minecraft:snowy_plains"), 15);
}

/// The generator which [`finished`] gives to the region of a seed, before any draw.
fn region_of(seed: i64) -> crate::random::Random {
    PositionalFactory::Legacy { seed }.at(0, 0, 0)
}

/// `AbstractHorse` and `Horse`: coat, markings, two draws of health, three of speed, three of
/// jump, then the two of the bonus and the one of the hand.
#[test]
fn a_horse_takes_the_draws_of_vanilla() {
    for seed in 0..20 {
        let mut random = region_of(seed);
        for bound in [7, 5, 8, 9] {
            random.next_int_bounded(bound);
        }
        for _ in 0..8 {
            random.next_double();
        }
        random.next_float();
        let (_, next) = finished(creature("horse"), "minecraft:plains", seed);
        assert_eq!(next, random.next_long(), "{seed}");
    }
}

/// `Zombie.finalizeSpawn` after `Mob`: loot, baby, a chicken for a baby (and another draw if
/// none is close by), doors, the armour of any monster, the weapon, then which one and
/// whether it is enchanted.
#[test]
fn a_zombie_villager_takes_the_draws_of_vanilla() {
    let (mut babies, mut new_chickens, mut armed) = (0, 0, 0);
    for seed in 0..6000 {
        let mut random = region_of(seed);
        random.next_double();
        random.next_double();
        // The hand, then the loot.
        random.next_float();
        random.next_float();
        if random.next_float() < 0.05 {
            babies += 1;
            if random.next_float() >= 0.05 {
                new_chickens += 1;
                random.next_float();
            }
        }
        random.next_float();
        random.next_float();
        if random.next_float() < 0.01 {
            armed += 1;
            random.next_int_bounded(6);
            random.next_float();
        }
        let (_, next) = finished(creature("zombie_villager"), "minecraft:plains", seed);
        assert_eq!(next, random.next_long(), "{seed}");
    }
    assert!(babies > new_chickens && new_chickens > 0 && armed > 0);
}
