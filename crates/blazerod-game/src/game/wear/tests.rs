use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::inventory::Inventory;

/// The stack which the file writes as `text`.
fn stack(text: &str) -> Option<Stack> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (Tag::Compound(mut entry), _) = snbt::parse_argument(&units, 0).ok()? else {
        return None;
    };
    entry.insert("Slot", Tag::Byte(0));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    match &Inventory::read(&file).slots[0] {
        Slot::Stack(stack) => Some(stack.clone()),
        _ => None,
    }
}

/// `vectors.txt` is vanilla 26.4.1 for a hit on random armor (`doHurtEquipment` then
/// `hurtAndBreak`, with its `Equippable`, `DamageResistant` and `RemoveBinomial`): four stacks from
/// the feet, the damage type, the damage, the seed of the draws, then what each stack becomes as
/// `damage:count`, `-` if untouched. A Java program outside the repository wrote it, without a
/// server. `BLAZEROD_WEAR_VECTORS` names a longer one.
#[test]
fn armor_wears_as_in_vanilla() {
    let long = std::env::var("BLAZEROD_WEAR_VECTORS").ok();
    let long = long.map(|path| std::fs::read_to_string(path).unwrap());
    let vectors = long.as_deref().unwrap_or(include_str!("vectors.txt"));
    let mut lines = 0;
    for line in vectors.lines() {
        lines += 1;
        let columns: Vec<&str> = line.split('\t').collect();
        let kind = DAMAGE_TYPE.registry.id(columns[4]).unwrap();
        let damage = f32::from_bits(u32::from_str_radix(columns[5], 16).unwrap());
        let mut random = LegacyRandom::new(columns[6].parse().unwrap());
        for (written, expected) in columns[..4].iter().zip(&columns[7..]) {
            let after = stack(written)
                .filter(|stack| damage > 0.0 && hurt_by(stack, kind))
                .and_then(|stack| worn(&stack, of_hit(damage), &mut random));
            let ours = after.map_or_else(
                || "-".to_owned(),
                |after| {
                    let (value, _) = after.durability().unwrap();
                    format!("{value}:{}", after.count)
                },
            );
            assert_eq!(ours, *expected, "{written}: {line}");
        }
    }
    assert!(lines >= 80);
}

/// A list of `damage_resistant` types longer than the types there are is read as that of the
/// item: netherite resists fire and not a fall, whatever such a list names.
#[test]
fn a_damage_resistant_with_too_many_types_is_that_of_the_item() {
    let hurt = |types: usize, kind: &str| {
        let types = vec!["\"minecraft:fall\""; types].join(",");
        let text = format!(
            "{{id:\"minecraft:netherite_leggings\",count:1,\
             components:{{\"minecraft:damage_resistant\":{{types:[{types}]}}}}}}"
        );
        hurt_by(
            &stack(&text).unwrap(),
            DAMAGE_TYPE.registry.id(kind).unwrap(),
        )
    };
    let most = DAMAGE_TYPE.registry.entries.len();
    assert!(!hurt(most, "minecraft:fall"));
    assert!(hurt(most, "minecraft:in_fire"));
    assert!(hurt(most + 1, "minecraft:fall"));
    assert!(!hurt(most + 1, "minecraft:in_fire"));
}

/// A wearing hit on a heavy chestplate and the tick after it.
/// `cargo test --release -p blazerod-game --lib heavy_wear -- --ignored --nocapture`
#[test]
#[ignore = "a measurement"]
fn heavy_wear_bench() {
    use std::time::Instant;

    use blazerod_world::save::GameType;

    use crate::game::movement::tests::world;

    let strings = |prefix: &str| {
        let all = (0..200_000).map(|i| Tag::String(format!("{prefix}{i}").as_str().into()));
        Tag::List(all.collect())
    };
    let compound = |key: &str, value: Tag| {
        let mut data = Compound::new();
        data.insert(key, value);
        Tag::Compound(data)
    };
    let mut levels = Compound::new();
    for i in 0..400_000 {
        levels.insert(format!("x:e{i}").as_str(), Tag::Int(1));
    }
    let mut three = Compound::new();
    for name in [
        "minecraft:protection",
        "minecraft:aqua_affinity",
        "minecraft:mending",
    ] {
        three.insert(name, Tag::Int(1));
    }
    for (name, component) in [
        ("none", None),
        (
            "three enchantments",
            Some(("minecraft:enchantments", Tag::Compound(three))),
        ),
        (
            "damage_resistant",
            Some((
                "minecraft:damage_resistant",
                compound("types", strings("x:t")),
            )),
        ),
        (
            "custom_data",
            Some(("minecraft:custom_data", compound("all", strings("s")))),
        ),
        (
            "enchantments",
            Some(("minecraft:enchantments", Tag::Compound(levels))),
        ),
    ] {
        let mut raw = Compound::new();
        raw.insert("id", Tag::String("minecraft:diamond_chestplate".into()));
        if let Some((key, value)) = component {
            raw.insert("components", compound(key, value));
        }
        // What the reading of a stack costs, and a wear alone.
        let rounds = if name == "none" || name == "three enchantments" {
            100_000
        } else {
            20
        };
        let start = Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(Stack::new(Item::DIAMOND_CHESTPLATE, 1, raw.clone()));
        }
        let built = start.elapsed() / rounds;
        let chestplate = Stack::new(Item::DIAMOND_CHESTPLATE, 1, raw);
        let start = Instant::now();
        for _ in 0..rounds {
            std::hint::black_box(chestplate.damaged(3));
        }
        let alone = start.elapsed() / rounds;
        let (mut game, id) = world(GameType::Survival, &[]);
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.inventory_mut().slots[38] = Slot::Stack(chestplate);
        game.tick();
        let kind = DAMAGE_TYPE.registry.id("minecraft:generic").unwrap();
        let start = Instant::now();
        for _ in 0..10 {
            game.wear_armor(id, kind, 4.0, &ARMOR);
            game.tick();
        }
        let each = start.elapsed() / 10;
        let playing = game.players.get_mut(&id).unwrap();
        let Slot::Stack(worn) = &playing.player.inventory_mut().slots[38] else {
            panic!("broken");
        };
        assert_eq!(worn.durability().unwrap().0, 10);
        println!("{name}: hit and tick {each:?}, stack built {built:?}, worn {alone:?}");
    }
}

/// A heavy component is held in common by a stack and the worn one, a light one copied; what
/// they hold, their equality and what is written of them are as if it were copied.
#[test]
fn a_wear_copies_no_heavy_component() {
    let written = |strings: usize, damage: i32| {
        let all = vec!["\"a long enough string\""; strings].join(",");
        format!(
            "{{id:\"minecraft:diamond_chestplate\",count:1,\
             components:{{\"minecraft:custom_data\":{{all:[{all}]}},\
             \"minecraft:damage\":{damage}}}}}"
        )
    };
    let data = |stack: &Stack| match stack.component("custom_data") {
        Some(Tag::Compound(data)) => data.clone(),
        other => panic!("{other:?}"),
    };
    for (strings, shared) in [(1, false), (100, true)] {
        let first = stack(&written(strings, 1)).unwrap();
        let entry = first.entry();
        let worn = first.damaged(2);
        assert_eq!(data(&worn).shares_with(&data(&first)), shared);
        // By value, whether held in common or not.
        let apart = stack(&written(strings, 2)).unwrap();
        assert!(!data(&apart).shares_with(&data(&worn)));
        assert_eq!(worn, apart);
        assert_eq!(worn.kind.weight, apart.kind.weight);
        assert_ne!(worn, first);
        assert_eq!(worn.damaged(1), first);
        assert_eq!(first.entry(), entry);
        let bytes = |stack: &Stack| {
            let mut file = Vec::new();
            blazerod_nbt::write_named(&stack.entry(), &mut file);
            let mut wire = Vec::new();
            let sent = crate::inventory::wire_stack(stack);
            blazerod_protocol::Encode::encode(&sent, &mut wire).unwrap();
            (file, wire)
        };
        assert_eq!(bytes(&worn), bytes(&apart));
        // A change of the heavy component itself stays in the stack which has it.
        let mut other = data(&worn);
        other.insert("more", Tag::Int(1));
        let changed = worn.with_component("custom_data", Some(Tag::Compound(other)));
        assert_ne!(changed, worn);
        assert_eq!((data(&worn).len(), data(&first).len()), (1, 1));
    }
}
