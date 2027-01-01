use std::sync::Arc;

use blazerod_data::{Block, BlockState, synced::WORLDGEN_BIOME};
use blazerod_world::{
    ChunkPos,
    chunk::Chunk,
    section::{Biomes, Blocks, Section},
};

use super::*;
use crate::random::LegacyRandom;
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
    let dead = [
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
    for name in dead {
        saved.insert(name, Tag::Int(1));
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
    for kind in ["armor_stand", "bat"] {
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
    let mut voices = std::collections::BTreeSet::new();
    let found: std::collections::BTreeSet<String> = (0..300)
        .map(|seed| {
            let (saved, _) = finished(creature("cat"), "minecraft:plains", seed);
            voices.insert(text(&saved, "sound_variant"));
            text(&saved, "variant")
        })
        .collect();
    assert_eq!(voices.len(), 2, "{voices:?}");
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
    let mut healths = std::collections::BTreeSet::new();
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
        healths.insert(most as i32);
        let speed = base(&saved, "movement_speed");
        assert!((0.1125..0.3376).contains(&speed), "{speed}");
        let jump = base(&saved, "jump_strength");
        assert!((0.4..1.0001).contains(&jump), "{jump}");
    }
    assert_eq!(coats.len(), 7 * 5);
    // 15, up to 7 and up to 8 more.
    assert_eq!((healths.first(), healths.last()), (Some(&15), Some(&30)));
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

#[test]
fn the_bonus_of_the_follow_range_spreads_as_far_as_vanillas() {
    let amounts: Vec<f64> = (0..2000)
        .map(|seed| {
            // Seeds far apart: the first draws of near ones are near too.
            let seed = i64::wrapping_mul(seed, 0x2545_F491_4F6C_DD1D);
            let (saved, _) = finished(creature("iron_golem"), "minecraft:plains", seed);
            let Some(Tag::List(modifiers)) = attributes(&saved)[0].get("modifiers") else {
                panic!("no modifier");
            };
            let Tag::Compound(bonus) = &modifiers[0] else {
                panic!("{modifiers:?}");
            };
            match bonus.get("amount") {
                Some(&Tag::Double(amount)) => amount,
                other => panic!("{other:?}"),
            }
        })
        .collect();
    let most = amounts.iter().fold(0.0_f64, |most, a| most.max(a.abs()));
    assert!((0.09..=0.114_850_000_000_000_01).contains(&most), "{most}");
}

/// `level.getBiome`: the biome of a block is that of the quart the zoom gives it, which near
/// a border is not always its own.
#[test]
fn a_creature_by_a_border_has_the_biome_the_zoom_gives() {
    let found: std::collections::BTreeSet<String> = (0..64)
        .map(|zoom_seed| {
            let mut protos = air("minecraft:plains");
            // The chunk to the west of the one decorated is warm.
            protos[3] = air("minecraft:desert")[3].clone();
            let region = &mut Region::new(&mut protos);
            let mut saved = creature("pig");
            let factory = PositionalFactory::Legacy { seed: 1 };
            finalize(&mut saved, region, &factory, zoom_seed, [0.5, 64.0, 8.5]);
            text(&saved, "variant")
        })
        .collect();
    assert_eq!(found.len(), 2, "{found:?}");
}

/// `getRandomSheepColor`: of the hundred, the weights of the climate, then a pink one in
/// five hundred of the common ones.
#[test]
fn sheep_are_coloured_by_the_weights_of_vanilla() {
    let mut random = LegacyRandom::new(1);
    let mut found = [0; 16];
    for _ in 0..100_000 {
        found[usize::from(sheep_color(None, &mut random))] += 1;
    }
    // White, pink, gray, light gray, brown, black.
    let [white, pink, gray, silver, brown, black] = [0, 6, 7, 8, 12, 15].map(|c| found[c]);
    assert!((81_000..83_000).contains(&white), "{white}");
    assert!((100..230).contains(&pink), "{pink}");
    assert!((4_600..5_400).contains(&gray), "{gray}");
    assert!((4_600..5_400).contains(&silver), "{silver}");
    assert!((2_700..3_300).contains(&brown), "{brown}");
    assert!((4_600..5_400).contains(&black), "{black}");
}

#[test]
fn a_camel_and_a_villager_have_what_vanilla_saves() {
    let of = |saved| finished(saved, "minecraft:plains", 1).0;
    assert_eq!(of(creature("camel")).get("Health"), Some(&Tag::Float(32.0)));
    let villager = of(creature("villager"));
    assert_eq!(villager.get("FoodLevel"), Some(&Tag::Byte(0)));
    assert_eq!(villager.get("LastRestock"), Some(&Tag::Long(0)));
    assert_eq!(villager.get("LastGossipDecay"), Some(&Tag::Long(0)));
    assert_eq!(villager.get("RestocksToday"), Some(&Tag::Int(0)));
    // What the template says stays.
    let mut hurt = creature("camel");
    hurt.insert("Health", Tag::Float(5.0));
    assert_eq!(of(hurt).get("Health"), Some(&Tag::Float(5.0)));
}

/// The hundred of `getRandomSheepColor` drawn one by one: five, five, five and three of
/// the colours of the climate, the rest its common one, pink but rarely.
#[test]
fn a_sheep_takes_the_colour_of_its_draw_in_each_climate() {
    let id = |name| WORLDGEN_BIOME.registry.id(name).unwrap();
    for (biome, rare, common) in [
        ("minecraft:plains", [15, 7, 8, 12], 0),
        ("minecraft:desert", [7, 8, 0, 15], 12),
        ("minecraft:snowy_plains", [8, 7, 0, 12], 15),
    ] {
        for seed in 0..2000_i64 {
            let seed = seed.wrapping_mul(0x2545_F491_4F6C_DD1D);
            let mut expected = LegacyRandom::new(seed);
            let colour = match expected.next_int_bounded(100) {
                0..5 => rare[0],
                5..10 => rare[1],
                10..15 => rare[2],
                15..18 => rare[3],
                _ if expected.next_int_bounded(500) < 499 => common,
                _ => 6,
            };
            let mut random = LegacyRandom::new(seed);
            let drawn = sheep_color(Some(id(biome)), &mut random);
            assert_eq!(drawn, colour, "{biome} {seed}");
        }
    }
}

fn memory<'a>(saved: &'a Compound, name: &str) -> Option<&'a Compound> {
    ["Brain", "memories", name]
        .into_iter()
        .try_fold(saved, |data, key| match data.get(key) {
            Some(Tag::Compound(next)) => Some(next),
            _ => None,
        })
}

fn worn(saved: &Compound) -> Vec<String> {
    let Some(Tag::Compound(worn)) = saved.get("equipment") else {
        return Vec::new();
    };
    let mut names: Vec<_> = worn
        .iter()
        .map(|(slot, _)| slot.to_string_lossy())
        .collect();
    names.sort();
    names
}

/// The draws of each creature of a bastion, in vanilla's order, from the same generator.
#[test]
fn the_creatures_of_a_bastion_are_finished_with_vanillas_draws() {
    let (mut armoured, mut children) = (0, 0);
    for i in 0..200_i64 {
        // Neighbouring seeds of the legacy generator draw alike.
        let seed = i.wrapping_mul(0x5851_F42D_4C95_7F2D);
        let factory = PositionalFactory::Legacy { seed };
        let mut protos = air("minecraft:crimson_forest");
        let random = Region::new(&mut protos).random(&factory).clone();

        // A grown piglin with a crossbow of its template.
        let mut template = creature("piglin");
        wear(&mut template, "mainhand", "minecraft:crossbow");
        let (saved, after) = finished(template, "minecraft:crimson_forest", seed);
        let mut draws = random.clone();
        let first = 600 + draws.next_int_bounded(1801);
        let hunted = memory(&saved, "minecraft:hunted_recently").unwrap();
        assert_eq!(hunted.get("value"), Some(&Tag::Byte(1)));
        assert_eq!(hunted.get("ttl"), Some(&Tag::Long(first.into())));
        let pieces = (0..4).filter(|_| draws.next_float() < 0.1).count();
        assert_eq!(worn(&saved).len(), pieces + 1, "{seed}");
        armoured += pieces;
        // Whether each is enchanted, then those of every creature.
        for _ in 0..=pieces {
            draws.next_float();
        }
        draws.triangle(0.0, 0.114_850_000_000_000_01);
        draws.next_float();
        assert_eq!(draws.next_long(), after, "{seed}");

        // A brute draws nothing of its own.
        let (saved, after) = finished(creature("piglin_brute"), "minecraft:crimson_forest", seed);
        let mut draws = random.clone();
        draws.triangle(0.0, 0.114_850_000_000_000_01);
        draws.next_float();
        assert_eq!(draws.next_long(), after);
        assert_eq!(worn(&saved), ["mainhand"]);
        let home = memory(&saved, "minecraft:home").unwrap();
        let Some(Tag::Compound(value)) = home.get("value") else {
            panic!("no home");
        };
        assert_eq!(value.get("pos"), Some(&Tag::IntArray(vec![8, 64, 8])));
        let nether = Tag::String("minecraft:the_nether".into());
        assert_eq!(value.get("dimension"), Some(&nether));

        // A hoglin is a child one time in five.
        let (saved, after) = finished(creature("hoglin"), "minecraft:crimson_forest", seed);
        let mut draws = random.clone();
        let child = draws.next_float() < 0.2;
        assert_eq!(saved.get("Age").is_some(), child);
        let hits = format!("{:?}", saved.get("attributes"));
        assert_eq!(hits.contains("Double(0.5)"), child, "{hits}");
        children += u32::from(child);
        draws.triangle(0.0, 0.114_850_000_000_000_01);
        draws.next_float();
        assert_eq!(draws.next_long(), after);
    }
    assert!(armoured > 40 && children > 20, "{armoured} {children}");
    // A child piglin wears nothing of its own.
    let mut young = creature("piglin");
    young.insert("IsBaby", Tag::Byte(1));
    for seed in 0..50 {
        let (saved, _) = finished(young.clone(), "minecraft:crimson_forest", seed);
        assert_eq!(worn(&saved), Vec::<String>::new());
    }
}
