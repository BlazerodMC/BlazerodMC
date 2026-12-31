//! The special recipes against what vanilla makes of the same grids (`special.txt`, written by
//! `xtask/java/SpecialRecipes.java`).

use blazerod_data::Item;
use blazerod_nbt::{Tag, snbt};

use super::super::{craft_with, stack};
use crate::inventory::{MapFacts, Slot, Stack};

const VECTORS: &str = include_str!("../special.txt");

/// The maps the vectors know, by their id.
fn maps() -> Vec<MapFacts> {
    let scales = [0, 3, 4, 2];
    let facts = |(id, scale)| MapFacts {
        id,
        scale,
        locked: false,
    };
    (0..).zip(scales).map(facts).collect()
}

fn read(line: &str) -> Stack {
    let text: Vec<u16> = line.encode_utf16().collect();
    let Ok((Tag::Compound(entry), _)) = snbt::parse_argument(&text, 0) else {
        panic!("{line}");
    };
    let Some(Tag::String(id)) = entry.get("id") else {
        panic!("{line}");
    };
    let item = Item::from_name(&id.to_string_lossy()).unwrap();
    let count = entry.get("count").and_then(Tag::as_int).unwrap_or(1);
    stack(item, count, entry.get("components"))
}

#[test]
fn each_grid_makes_what_vanilla_makes_and_leaves_what_it_leaves() {
    let maps = maps();
    let mut stacks = Vec::new();
    let mut grids = 0;
    let mut wrong = Vec::new();
    for line in VECTORS.lines() {
        if let Some(stack) = line.strip_prefix("s ") {
            stacks.push(read(stack));
        }
        let Some(grid) = line.strip_prefix("g ") else {
            continue;
        };
        grids += 1;
        let fields: Vec<&str> = grid.split(' ').collect();
        let [width, cells, name, result, left] = fields[..] else {
            panic!("{line}");
        };
        let listed = |at: &str| (at != "-").then(|| stacks[at.parse::<usize>().unwrap()].clone());
        let slots: Vec<Slot> = cells
            .split(',')
            .map(|at| listed(at).map_or(Slot::Empty, Slot::Stack))
            .collect();
        let made = craft_with(width.parse().unwrap(), &slots, &maps);
        let expected = listed(result);
        let got = made.as_ref().map(|made| made.result());
        // Which vanilla does not save (`map_post_processing` has no codec), so not listed.
        let pending = got
            .as_ref()
            .is_some_and(|got| got.component("map_post_processing").is_some());
        assert_eq!(pending, name == "map_extending", "{line}");
        let got = got.map(|got| got.with_component("map_post_processing", None));
        let left: Vec<Option<Stack>> = left.split(',').map(listed).collect();
        let kept = made.as_ref().map(|made| made.remainders());
        let kept: Vec<Option<Stack>> = kept.unwrap_or_default()[..left.len()].to_vec();
        // A recipe which gives nothing leaves nothing: the result cannot be taken.
        if got != expected || got.is_some() && kept != left {
            wrong.push(format!("{line}: {name} got {got:?} and {kept:?}"));
        }
    }
    assert!(grids > 2700, "{grids}");
    assert!(
        wrong.is_empty(),
        "{}: {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(5)]
    );
}

/// A tool which does not wear out of itself, given a `max_damage`: repaired whole, its
/// `damage` of 0 is written.
#[test]
fn a_repair_writes_the_damage_of_an_item_which_has_none_of_its_own() {
    let worn = read(
        "{id:'minecraft:stick',count:1,components:{'minecraft:max_damage':10,'minecraft:damage':1}}",
    );
    let slots = [Slot::Stack(worn.clone()), Slot::Stack(worn)];
    let made = craft_with(2, &slots, &[]).unwrap().result();
    assert_eq!(made.component("damage"), Some(&Tag::Int(0)));
    assert_eq!(made.component("max_damage"), Some(&Tag::Int(10)));
}
