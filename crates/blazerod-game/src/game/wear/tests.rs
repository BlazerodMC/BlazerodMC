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
