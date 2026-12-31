//! The window of a grindstone. In its menu: the inputs 0 and 1, the result 2, the storage from 3
//! and the hotbar from 30.

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput::{
    self, Pickup, PickupAll, QuickMove, Throw,
};
use blazerod_world::save::GameType;

use super::tests::{use_block, window};
use crate::experience_orb::ExperienceOrb;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::{Game, Input};
use crate::inventory::{Inventory, Slot, Stack};

const STONE: [i32; 3] = [2, FLOOR as i32, 0];
const RESULT: i16 = 2;
const STORAGE: i16 = 3;
const HOTBAR: i16 = 30;

/// A stack written as `item count damage name=level,...`, the last two optional.
pub(super) fn entry(slot: i8, text: &str) -> Compound {
    let mut words = text.split(' ');
    let item = words.next().unwrap();
    let count: i32 = words.next().unwrap().parse().unwrap();
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(slot));
    let id = format!("minecraft:{item}");
    entry.insert("id", Tag::String(id.as_str().into()));
    entry.insert("count", Tag::Int(count));
    let mut components = Compound::new();
    for word in words {
        if let Some(cost) = word.strip_prefix("cost:") {
            components.insert("minecraft:repair_cost", Tag::Int(cost.parse().unwrap()));
            continue;
        }
        if let Some(max) = word.strip_prefix("max:") {
            components.insert("minecraft:max_damage", Tag::Int(max.parse().unwrap()));
            continue;
        }
        if let Some(name) = word.strip_prefix("name:") {
            components.insert("minecraft:custom_name", Tag::String(name.into()));
            continue;
        }
        match word.split_once('=') {
            None => {
                let damage = Tag::Int(word.parse().unwrap());
                components.insert("minecraft:damage", damage);
            }
            Some(_) => {
                let mut levels = Compound::new();
                for enchantment in word.split(',') {
                    let (name, level) = enchantment.split_once('=').unwrap();
                    let name = format!("minecraft:{name}");
                    levels.insert(name.as_str(), Tag::Int(level.parse().unwrap()));
                }
                let component = if item == "enchanted_book" {
                    "minecraft:stored_enchantments"
                } else {
                    "minecraft:enchantments"
                };
                components.insert(component, Tag::Compound(levels));
            }
        }
    }
    if !components.is_empty() {
        entry.insert("components", Tag::Compound(components));
    }
    entry
}

/// The same text for a stack, followed by `cost=` with its repair cost if it has one.
pub(super) fn written(stack: &Stack) -> String {
    let name = stack.kind.item.name().strip_prefix("minecraft:").unwrap();
    let mut text = format!("{name} {}", stack.count);
    if let Some((damage, _)) = stack.durability()
        && damage > 0
    {
        text += &format!(" {damage}");
    }
    for component in ["enchantments", "stored_enchantments"] {
        if let Some(Tag::Compound(levels)) = stack.component(component) {
            let mut all: Vec<String> = levels
                .iter()
                .map(|(key, value)| {
                    let key = key.to_string_lossy();
                    let key = key.strip_prefix("minecraft:").unwrap_or(&key).to_owned();
                    let Tag::Int(level) = value else {
                        panic!("{value:?}")
                    };
                    format!("{key}={level}")
                })
                .collect();
            all.sort_unstable();
            text += &format!(" {}", all.join(","));
        }
    }
    if let Some(Tag::Int(max)) = stack.component("max_damage") {
        text += &format!(" max:{max}");
    }
    if let Some(Tag::Int(cost)) = stack.component("repair_cost") {
        text += &format!(" cost={cost}");
    }
    if let Some(Tag::String(name)) = stack.component("custom_name") {
        text += &format!(" name:{}", name.to_string_lossy());
    }
    text
}

/// A player with these stacks in their storage from the first slot, the grindstone open.
fn open(stacks: &[&str]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[(STONE, Block::GRINDSTONE)]);
    let list = (9..).zip(stacks);
    let list = list.map(|(slot, text)| Tag::Compound(entry(slot, text)));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(list.collect()));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = Inventory::read(&file);
    packets(&mut game, id);
    use_block(&mut game, id, STONE, false);
    (game, id)
}

/// The same with the first stacks of the storage shift-clicked into the inputs.
fn loaded(stacks: &[&str]) -> (Game, i32) {
    let (mut game, id) = open(stacks);
    for slot in (STORAGE..).take(stacks.len()) {
        shift(&mut game, id, slot);
    }
    (game, id)
}

fn click(game: &mut Game, id: i32, slot: i16, button: i8, input: ContainerInput) {
    let container = window(game, id);
    let input = Input::Click {
        container,
        slot,
        button,
        input,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

fn left(game: &mut Game, id: i32, slot: i16) {
    click(game, id, slot, 0, Pickup);
}

fn shift(game: &mut Game, id: i32, slot: i16) {
    click(game, id, slot, 0, QuickMove);
}

fn at(game: &Game, id: i32, menu: i16) -> Option<String> {
    let inventory = game.players[&id].player.inventory();
    let slot = inventory.slot_at(menu as usize).unwrap();
    match &inventory.slots[slot] {
        Slot::Stack(stack) => Some(written(stack)),
        _ => None,
    }
}

/// The experience of the orbs, and the sounds of a grindstone used.
fn given(game: &mut Game, id: i32) -> (i32, usize) {
    let orbs = game.entities.store.of::<ExperienceOrb>();
    let points = orbs.iter().map(|orb| orb.value * orb.count).sum();
    let used =
        |packet: &Clientbound| matches!(packet, Clientbound::LevelEvent(e) if e.event == 1042);
    (points, packets(game, id).iter().filter(|p| used(p)).count())
}

#[test]
fn a_right_click_opens_the_grindstone() {
    let (mut game, id) = open(&[]);
    let sent = packets(&mut game, id);
    let opened = sent.iter().find_map(|packet| match packet {
        Clientbound::OpenScreen(open) => Some(open.menu),
        _ => None,
    });
    assert_eq!(opened, Some(VarInt(16)));
    assert_eq!(game.players[&id].player.inventory().menu_len(), 39);
}

/// Vanilla's `computeResult` for each pair of inputs.
#[test]
fn every_result_is_what_vanilla_computes() {
    let cases: &[(&[&str], Option<&str>)] = &[
        (
            &["diamond_sword 1 1000", "diamond_sword 1 1000"],
            Some("diamond_sword 1 361"),
        ),
        (
            &["diamond_sword 1 100", "diamond_sword 1"],
            Some("diamond_sword 1"),
        ),
        (
            &[
                "diamond_sword 1 1500 sharpness=3,vanishing_curse=1",
                "diamond_sword 1 1500 looting=2",
            ],
            Some("diamond_sword 1 1361 vanishing_curse=1 cost=1"),
        ),
        (&["iron_pickaxe 1 efficiency=4"], Some("iron_pickaxe 1")),
        (&["iron_pickaxe 1"], None),
        (&["iron_pickaxe 1 200"], None),
        (&["enchanted_book 1 mending=1"], Some("book 1")),
        (
            &["enchanted_book 1 binding_curse=1,mending=1,vanishing_curse=1"],
            Some("enchanted_book 1 binding_curse=1,vanishing_curse=1 cost=3"),
        ),
        (
            &["enchanted_book 1 mending=1", "enchanted_book 1 sharpness=1"],
            None,
        ),
        (&["bow 1 power=5", "bow 1 300 infinity=1"], Some("bow 1")),
        (&["bow 1", "crossbow 1"], None),
        (&["stick 1 knockback=2"], Some("stick 1")),
        (
            &["stick 1 knockback=2", "stick 1 knockback=2"],
            Some("stick 2"),
        ),
        (
            &[
                "shield 1 300 binding_curse=1",
                "shield 1 300 binding_curse=1",
            ],
            Some("shield 1 248 binding_curse=1 cost=1"),
        ),
        // What does not stack is not merged, nor what differs, nor a whole stack.
        (
            &["enchanted_book 1 mending=1", "enchanted_book 1 mending=1"],
            None,
        ),
        (&["stick 1 knockback=1", "stick 1 knockback=2"], None),
        (&["stick 7 knockback=2"], None),
        // The larger durability of the two.
        (
            &["iron_pickaxe 1 400 max:500", "iron_pickaxe 1 200"],
            Some("iron_pickaxe 1 325 max:500"),
        ),
        // A curse keeps the level of the first input.
        (
            &[
                "diamond_sword 1 vanishing_curse=1",
                "diamond_sword 1 vanishing_curse=2",
            ],
            Some("diamond_sword 1 vanishing_curse=1 cost=1"),
        ),
    ];
    for (inputs, expected) in cases {
        // By the cursor: a shift-click would gather two of a stack in one input.
        let (mut game, id) = open(inputs);
        for place in 0..inputs.len() as i16 {
            left(&mut game, id, STORAGE + place);
            left(&mut game, id, place);
        }
        assert_eq!(at(&game, id, RESULT).as_deref(), *expected, "{inputs:?}");
    }
}

#[test]
fn taking_uses_both_inputs_and_gives_their_experience() {
    // Sharpness 3 costs at least 1 + 2 * 11 = 23, the curse nothing: from 12 to 23 points.
    let sword = "diamond_sword 1 sharpness=3,vanishing_curse=1";
    let (mut game, id) = loaded(&[sword, "diamond_sword 1 100"]);
    assert_eq!(given(&mut game, id), (0, 0));
    shift(&mut game, id, RESULT);
    for slot in [0, 1, RESULT] {
        assert_eq!(at(&game, id, slot), None, "{slot}");
    }
    assert!(at(&game, id, HOTBAR + 8).is_some());
    let (points, sounds) = given(&mut game, id);
    assert!((12..=23).contains(&points), "{points}");
    assert_eq!(sounds, 1);
}

#[test]
fn the_experience_counts_both_inputs() {
    // Sharpness 5 costs at least 45 and looting 3 at least 33: 156 for the two swords, from 78
    // to 155 points, and 77 at most for one.
    let sword = "diamond_sword 1 sharpness=5,looting=3";
    let (mut game, id) = loaded(&[sword, sword]);
    shift(&mut game, id, RESULT);
    let (points, _) = given(&mut game, id);
    assert!((78..=155).contains(&points), "{points}");
}

/// A double click gathers the result too, and takes it: the inputs are used.
#[test]
fn a_double_click_gathers_the_result_and_takes_it() {
    let (mut game, id) = open(&["stick 1 knockback=2", "stick 1"]);
    left(&mut game, id, STORAGE);
    left(&mut game, id, 0);
    left(&mut game, id, STORAGE + 1);
    click(&mut game, id, STORAGE + 1, 0, PickupAll);
    let inventory = game.players[&id].player.inventory();
    let cursor = inventory.cursor.as_ref().map(written);
    assert_eq!(cursor.as_deref(), Some("stick 2"));
    for slot in [0, RESULT] {
        assert_eq!(at(&game, id, slot), None, "{slot}");
    }
    assert_eq!(given(&mut game, id).1, 1);
}

/// A stick which the grindstone gives back as it is: a double click which gathers it from the
/// inputs must not gather the result which they made too.
#[test]
fn a_double_click_makes_no_item() {
    let stick = "stick 1 vanishing_curse=1 cost:1";
    // In the inputs, then on the cursor and in the storage.
    for (inputs, stored) in [(1, 0), (1, 1), (2, 1)] {
        for button in [0, 1] {
            let (mut game, id) = open(&[stick; 4][..inputs + 1 + stored]);
            for place in 0..inputs as i16 {
                left(&mut game, id, STORAGE + place);
                left(&mut game, id, place);
            }
            left(&mut game, id, STORAGE + inputs as i16);
            let count = |game: &Game| {
                let inventory = game.players[&id].player.inventory();
                let result = inventory.slot_at(RESULT as usize).unwrap();
                let held = inventory.slots.iter().enumerate();
                let held = held.filter(|&(slot, _)| slot != result);
                let stacks = held.filter_map(|(_, slot)| match slot {
                    Slot::Stack(stack) => Some(stack.count),
                    _ => None,
                });
                let cursor = inventory.cursor.as_ref().map_or(0, |stack| stack.count);
                stacks.sum::<i32>() + cursor
            };
            let before = count(&game);
            assert_eq!(before, (inputs + 1 + stored) as i32);
            click(&mut game, id, STORAGE + 20, button, PickupAll);
            assert_eq!(count(&game), before, "{inputs} {stored} {button}");
        }
    }
}

#[test]
fn a_repair_without_enchantments_gives_no_experience() {
    let (mut game, id) = loaded(&["iron_pickaxe 1 200", "iron_pickaxe 1 200"]);
    click(&mut game, id, RESULT, 0, Throw);
    assert_eq!(given(&mut game, id), (0, 1));
}

#[test]
fn the_inputs_take_what_wears_out_or_is_enchanted_and_come_back() {
    let (mut game, id) = open(&["stone 3", "bow 1", "bow 1", "bow 1"]);
    left(&mut game, id, STORAGE);
    for slot in [0, 1, RESULT] {
        left(&mut game, id, slot);
        assert_eq!(at(&game, id, slot), None, "{slot}");
    }
    left(&mut game, id, STORAGE);
    // Nothing else takes it: it stays where it is.
    shift(&mut game, id, STORAGE);
    assert_eq!(at(&game, id, STORAGE).as_deref(), Some("stone 3"));
    for slot in 1..4 {
        shift(&mut game, id, STORAGE + slot);
    }
    // With both inputs full, a shift-click moves between the storage and the hotbar.
    assert_eq!(at(&game, id, HOTBAR).as_deref(), Some("bow 1"));
    game.input(id, Input::CloseContainer).unwrap();
    assert_eq!(window(&game, id), 0);
    let inventory = game.players[&id].player.inventory();
    let held = inventory.slots.iter();
    let bows = held.filter(|slot| matches!(slot, Slot::Stack(s) if written(s) == "bow 1"));
    assert_eq!(bows.count(), 3);
}

/// Building a result copies its input: the inputs' weight counts in `BUILD_BUDGET`.
#[test]
fn building_a_result_counts_what_the_inputs_weigh() {
    let (mut game, id) = open(&["iron_pickaxe 1 200"]);
    let inventory = game.players[&id].player.inventory();
    let slot = inventory.slot_at(STORAGE as usize).unwrap();
    let Slot::Stack(input) = &inventory.slots[slot] else {
        panic!("no input")
    };
    let (weight, before) = (input.kind.weight, inventory.built);
    assert!(weight > 0);
    shift(&mut game, id, STORAGE);
    let (mut two, id2) = loaded(&["iron_pickaxe 1 200", "iron_pickaxe 1 200"]);
    let both = two.players.get_mut(&id2).unwrap().player.inventory().built;
    assert!(both >= before + 2 * weight);
    assert_eq!(game.players[&id].player.inventory().built, before);
}
