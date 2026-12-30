use blazerod_data::Item;

use super::*;
use crate::inventory::{Stack, wire_stack};

fn compound(key: &str, value: Tag) -> Tag {
    let mut data = Compound::new();
    data.insert(key, value);
    Tag::Compound(data)
}

fn strings(of: &str, count: usize) -> Tag {
    Tag::List(vec![Tag::String(of.into()); count])
}

/// A stick whose file sets the component `name`.
fn stick(name: &str, value: Tag) -> Stack {
    let mut raw = Compound::new();
    raw.insert("id", Tag::String("minecraft:stick".into()));
    raw.insert("components", compound(name, value));
    Stack::new(Item::from_name("minecraft:stick").unwrap(), 1, raw)
}

/// A component, its value with as many entries as asked, and the most which are read.
type Case<'a> = (&'a str, &'a dyn Fn(usize) -> Tag, usize);

/// For each bounded component, the longest value which is read and the shortest which is not:
/// that one is neither read nor sent, and stays in the entry which is written.
#[test]
fn a_list_past_its_bound_is_not_read_and_stays_in_the_file() {
    let rules = |count| compound("rules", Tag::List(vec![compound("x", Tag::Byte(0)); count]));
    let listed = |count| {
        let blocks = strings("minecraft:stone", count);
        compound("rules", Tag::List(vec![compound("blocks", blocks)]))
    };
    let predicates = |count| compound("blocks", strings("minecraft:stone", count));
    let types = |count| compound("types", strings("minecraft:fall", count));
    let levels = |count: usize| {
        let mut levels = Compound::new();
        for i in 0..count {
            levels.insert(format!("minecraft:{i}").as_str(), Tag::Int(1));
        }
        Tag::Compound(levels)
    };
    let bypassed = |count| compound("bypassed_by", strings("minecraft:fall", count));
    let reduced = |count| {
        let one = compound("type", strings("minecraft:fall", count));
        compound("damage_reductions", Tag::List(vec![one]))
    };
    let damage_types = DAMAGE_TYPE.registry.entries.len();
    let enchantments = ENCHANTMENT.registry.entries.len();
    let cases: [Case; 9] = [
        ("tool", &rules, MOST_ENTRIES),
        ("tool", &listed, MOST_ENTRIES - 1),
        ("can_break", &predicates, MOST_ENTRIES - 1),
        ("damage_resistant", &types, damage_types),
        ("enchantments", &levels, enchantments),
        ("stored_enchantments", &levels, enchantments),
        ("blocks_attacks", &bypassed, MOST_BLOCKING),
        ("blocks_attacks", &reduced, MOST_BLOCKING - 1),
        ("minecraft:tool", &rules, MOST_ENTRIES),
    ];
    for (name, value, most) in cases {
        let key = format!("minecraft:{}", name.trim_start_matches("minecraft:"));
        let read = stick(&key, value(most));
        assert!(
            read.kind.components().unwrap().get(&key).is_some(),
            "{name}"
        );
        let long = stick(&key, value(most + 1));
        assert!(
            long.kind.components().unwrap().get(&key).is_none(),
            "{name}"
        );
        assert!(wire_stack(&long).added.is_empty(), "{name}");
        let written = Tag::Compound(long.entry());
        let Tag::Compound(written) = written else {
            unreachable!()
        };
        assert_eq!(
            written.get("components"),
            Some(&compound(&key, value(most + 1)))
        );
    }
}

/// The other components of a stack with a long list are still read.
#[test]
fn the_other_components_are_still_read() {
    let mut components = Compound::new();
    components.insert("minecraft:damage", Tag::Int(3));
    let types = strings("minecraft:fall", 1000);
    components.insert("minecraft:damage_resistant", compound("types", types));
    let mut raw = Compound::new();
    raw.insert("id", Tag::String("minecraft:iron_pickaxe".into()));
    raw.insert("components", Tag::Compound(components));
    let item = Item::from_name("minecraft:iron_pickaxe").unwrap();
    let worn = Stack::new(item, 1, raw).damaged(4);
    assert_eq!(worn.durability().unwrap().0, 4);
    assert!(worn.patch("damage_resistant").is_none());
    let entry = worn.entry();
    let Some(Tag::Compound(written)) = entry.get("components") else {
        panic!("no components")
    };
    assert!(written.get("minecraft:damage_resistant").is_some());
}

#[test]
fn a_list_of_what_repairs_longer_than_any_is_not_read() {
    for (count, read) in [(MOST_ENTRIES, true), (MOST_ENTRIES + 1, false)] {
        let items = compound("items", strings("minecraft:stick", count));
        assert_eq!(too_long("minecraft:repairable", &items), !read, "{count}");
    }
}
