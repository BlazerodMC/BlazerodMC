//! The hand swap then the save: nothing of the file is lost.

use blazerod_world::save::{GameType, Spawn};

use super::*;
use crate::player::{JoinRules, Player};

fn player(file: &Compound) -> Player {
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &Spawn::default(),
        random_yaw: 0.0,
    };
    Player::join(Some(file.clone()), &rules, |_, _| [0.0; 3]).unwrap()
}

/// What the saved file says about the items.
fn items(file: &Compound) -> [Option<Tag>; 2] {
    ["Inventory", "equipment"].map(|key| file.get(key).cloned())
}

fn bare(entry: &Compound) -> Compound {
    let mut bare = Compound::new();
    for (key, value) in entry.iter().filter(|(key, _)| key.as_bytes() != b"Slot") {
        bare.insert(key.clone(), value.clone());
    }
    bare
}

fn with(entry: Tag, key: &str, value: Tag) -> Tag {
    let Tag::Compound(mut data) = entry else {
        panic!("not an entry");
    };
    data.insert(key, value);
    Tag::Compound(data)
}

fn worn<const N: usize>(entries: [(&str, Tag); N]) -> (&'static str, Tag) {
    ("equipment", Tag::Compound(compound(entries)))
}

/// What neither this server nor vanilla would keep: unknown items and components, extra keys,
/// duplicates, slots out of range, entries that are not compounds, `body` and `saddle`.
fn difficult() -> Compound {
    let charm = compound([("mod:charm", Tag::Long(7))]);
    let sword = entry(Some(0), "minecraft:iron_sword", 1);
    let sword = with(sword, "components", Tag::Compound(charm));
    let sword = with(sword, "mod:note", Tag::String("kept".into()));
    let list = vec![
        entry(Some(3), "minecraft:dirt", 1),
        sword,
        entry(Some(1), "mod:thing", 5),
        entry(Some(3), "minecraft:sand", 2),
        entry(Some(100), "minecraft:stone", 1),
        entry(Some(3), "mod:hidden", 1),
    ];
    let shield = with(entry(None, "minecraft:shield", 1), "mod:owner", Tag::Int(3));
    compound([
        ("Inventory", Tag::List(list)),
        worn([
            ("offhand", shield),
            ("body", entry(None, "mod:barding", 1)),
            ("saddle", entry(None, "minecraft:saddle", 1)),
            ("mod:ring", Tag::Int(1)),
        ]),
        ("SelectedItemSlot", Tag::Int(0)),
    ])
}

#[test]
fn nothing_moved_nothing_rewritten() {
    let file = difficult();
    let mut player = player(&file);
    assert_eq!(items(&player.save(1)), items(&file));
    assert!(player.inventory_mut().swap_hands(0));
    assert!(player.inventory_mut().swap_hands(0));
    let saved = player.save(1);
    assert_eq!(items(&saved), items(&file));
    let bytes = |file: &Compound| {
        let mut bytes = Vec::new();
        for tag in items(file) {
            blazerod_nbt::write_network(tag.as_ref(), &mut bytes).unwrap();
        }
        bytes
    };
    assert_eq!(bytes(&saved), bytes(&file));
}

#[test]
fn a_swap_moves_the_entries_and_nothing_else() {
    let file = difficult();
    let mut first = player(&file);
    assert!(first.inventory_mut().swap_hands(0));
    let saved = first.save(1);
    let Some(Tag::List(list)) = file.get("Inventory") else {
        unreachable!();
    };
    let mut expected = list.clone();
    // The shield takes the sword's place, with its unknown key and its slot.
    let shield = with(entry(None, "minecraft:shield", 1), "mod:owner", Tag::Int(3));
    expected[1] = with(shield, "Slot", Tag::Byte(0));
    assert_eq!(saved.get("Inventory"), Some(&Tag::List(expected)));
    let Some(Tag::Compound(equipment)) = saved.get("equipment") else {
        panic!("no equipment");
    };
    let Tag::Compound(mut sword) = list[1].clone() else {
        unreachable!();
    };
    sword = bare(&sword);
    assert_eq!(equipment.get("offhand"), Some(&Tag::Compound(sword)));
    for key in ["body", "saddle", "mod:ring"] {
        let Some(Tag::Compound(before)) = file.get("equipment") else {
            unreachable!();
        };
        assert_eq!(equipment.get(key), before.get(key), "{key}");
    }
    // Leave, come back: the same inventory, and a second swap puts it back in place.
    let mut back = player(&saved);
    // The stacks are the same; only the `Slot` key of the entries follows their position.
    assert_eq!(back.inventory().menu(), first.inventory().menu());
    assert!(back.inventory_mut().swap_hands(0));
    let again = player(&back.save(1)).inventory();
    let shown = |inventory: &Inventory| inventory.menu();
    assert_eq!(shown(&again), shown(&player(&file).inventory()));
}

#[test]
fn an_empty_hand_and_back_leaves_no_trace_of_emptiness() {
    let only = compound([("Inventory", Tag::List(vec![entry(Some(0), "stone", 4)]))]);
    let mut first = player(&only);
    assert!(first.inventory_mut().swap_hands(0));
    let saved = first.save(1);
    assert_eq!(saved.get("Inventory"), Some(&Tag::List(Vec::new())));
    let expected = worn([("offhand", entry(None, "stone", 4))]).1;
    assert_eq!(saved.get("equipment"), Some(&expected));
    let mut back = player(&saved);
    assert!(back.inventory_mut().swap_hands(0));
    let saved = back.save(1);
    // As in vanilla, an empty `equipment` is not written.
    assert_eq!(items(&saved), items(&only));
}

#[test]
fn a_swap_that_would_lose_something_is_refused() {
    let list = |entries: Vec<Tag>| ("Inventory", Tag::List(entries));
    let sword = || entry(Some(0), "iron_sword", 1);
    let refused = [
        compound([list(vec![entry(Some(0), "mod:thing", 1)])]),
        compound([
            list(vec![sword()]),
            worn([("offhand", entry(None, "mod:hat", 1))]),
        ]),
        compound([("Inventory", Tag::Int(1)), worn([("offhand", sword())])]),
        compound([list(vec![sword()]), ("equipment", Tag::Int(1))]),
    ];
    for file in refused {
        let mut player = player(&file);
        assert!(!player.inventory_mut().swap_hands(0), "{file:?}");
        assert_eq!(items(&player.save(1)), items(&file));
    }
}

#[test]
fn an_emptied_slot_lets_no_other_entry_of_the_file_reappear() {
    let list = vec![
        entry(Some(0), "dirt", 1),
        entry(Some(0), "iron_sword", 1),
        entry(Some(0), "mod:thing", 1),
    ];
    let mut player = player(&compound([("Inventory", Tag::List(list))]));
    assert!(player.inventory_mut().swap_hands(0));
    let saved = player.save(1);
    let kept = Tag::List(vec![entry(Some(0), "mod:thing", 1)]);
    assert_eq!(saved.get("Inventory"), Some(&kept));
}

#[test]
fn among_duplicates_the_entry_that_makes_the_slot_is_replaced() {
    let mut file = difficult();
    file.insert("SelectedItemSlot", Tag::Int(3));
    let mut first = player(&file);
    assert!(first.inventory_mut().swap_hands(3));
    let back = player(&first.save(1)).inventory();
    assert_eq!(back.menu(), first.inventory().menu());
    let Some(Tag::List(list)) = first.save(1).get("Inventory").cloned() else {
        panic!("no list");
    };
    let Some(Tag::List(before)) = file.get("Inventory") else {
        unreachable!();
    };
    // The unknown items remain; the sand gave up its place, and the dirt it hid is gone.
    for (place, was) in [(0, 1), (1, 2), (3, 4), (4, 5)] {
        assert_eq!(list[place], before[was], "{place}");
    }
}
