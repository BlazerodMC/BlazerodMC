//! The window of a smithing table. In its menu: the template 0, the base 1, the addition 2, the
//! result 3, the storage from 4 and the hotbar from 31.

use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput::{
    self, Pickup, PickupAll, QuickMove, Swap, Throw,
};
use blazerod_world::save::GameType;

use super::tests::{use_block, window};
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::{Game, Input};
use crate::inventory::{Inventory, Slot};
use crate::world_change::UPDATE_ALL;

const TABLE: [i32; 3] = [2, FLOOR as i32, 0];
const TEMPLATE: i16 = 0;
const BASE: i16 = 1;
const ADDITION: i16 = 2;
const RESULT: i16 = 3;
const STORAGE: i16 = 4;
const HOTBAR: i16 = 31;
const UPGRADE: &str = "netherite_upgrade_smithing_template";
const COAST: &str = "coast_armor_trim_smithing_template";

fn entry(slot: i8, item: &str, count: i32) -> Compound {
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(slot));
    let item = format!("minecraft:{item}");
    entry.insert("id", Tag::String(item.as_str().into()));
    entry.insert("count", Tag::Int(count));
    entry
}

/// A player with these stacks in their storage from the first slot, the smithing table open.
fn open(stacks: &[(&str, i32)]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[(TABLE, Block::SMITHING_TABLE)]);
    let list = (9..).zip(stacks);
    let list = list.map(|(slot, &(item, count))| Tag::Compound(entry(slot, item, count)));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(list.collect()));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = Inventory::read(&file);
    packets(&mut game, id);
    use_block(&mut game, id, TABLE, false);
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

fn name(item: Item, count: i32) -> (&'static str, i32) {
    (item.name().strip_prefix("minecraft:").unwrap(), count)
}

/// What menu slot `menu` shows.
fn at(game: &Game, id: i32, menu: i16) -> Option<(&'static str, i32)> {
    let inventory = game.players[&id].player.inventory();
    match &inventory.slots[inventory.slot_at(menu as usize).unwrap()] {
        Slot::Stack(stack) => Some(name(stack.kind.item, stack.count)),
        _ => None,
    }
}

/// The values of the data slot the client is told, then the sounds of a table used.
fn told(game: &mut Game, id: i32) -> (Vec<i16>, usize) {
    let (mut values, mut sounds) = (Vec::new(), 0);
    for packet in packets(game, id) {
        match packet {
            Clientbound::ContainerSetData(data) => values.push(data.value),
            Clientbound::LevelEvent(event) if event.event == 1044 => sounds += 1,
            _ => {}
        }
    }
    (values, sounds)
}

#[test]
fn a_right_click_opens_the_table_without_an_error() {
    let (mut game, id) = open(&[]);
    game.tick();
    let sent = packets(&mut game, id);
    let opened = sent.iter().find_map(|packet| match packet {
        Clientbound::OpenScreen(open) => Some(open.menu),
        _ => None,
    });
    assert_eq!(opened, Some(VarInt(22)));
    let data: Vec<i16> = sent
        .iter()
        .filter_map(|packet| match packet {
            Clientbound::ContainerSetData(data) => Some(data.value),
            _ => None,
        })
        .collect();
    assert_eq!(data, [0]);
    assert_eq!(game.players[&id].player.inventory().menu_len(), 40);
}

#[test]
fn each_input_takes_only_what_a_recipe_has_there() {
    let (mut game, id) = open(&[("stone", 3)]);
    left(&mut game, id, STORAGE);
    for slot in [TEMPLATE, BASE, ADDITION, RESULT] {
        left(&mut game, id, slot);
        assert_eq!(at(&game, id, slot), None, "{slot}");
    }
    left(&mut game, id, STORAGE);
    // Shift-click goes to the other part of the inventory.
    shift(&mut game, id, STORAGE);
    assert_eq!(at(&game, id, HOTBAR), Some(("stone", 3)));
    shift(&mut game, id, HOTBAR);
    assert_eq!(at(&game, id, STORAGE), Some(("stone", 3)));
}

#[test]
fn shift_click_fills_the_inputs_and_takes_the_upgrade() {
    let stacks = [("diamond_sword", 1), ("netherite_ingot", 3), (UPGRADE, 2)];
    let (mut game, id) = open(&stacks);
    for slot in 0..3 {
        shift(&mut game, id, STORAGE + slot);
    }
    assert_eq!(at(&game, id, BASE), Some(("diamond_sword", 1)));
    assert_eq!(at(&game, id, RESULT), Some(("netherite_sword", 1)));
    game.tick();
    told(&mut game, id);
    shift(&mut game, id, RESULT);
    assert_eq!(at(&game, id, HOTBAR + 8), Some(("netherite_sword", 1)));
    assert_eq!(at(&game, id, BASE), None);
    assert_eq!(at(&game, id, TEMPLATE), Some((UPGRADE, 1)));
    assert_eq!(at(&game, id, ADDITION), Some(("netherite_ingot", 2)));
    game.tick();
    assert_eq!(told(&mut game, id), (vec![], 1));
}

#[test]
fn a_trim_is_made_once_and_the_same_one_is_an_error() {
    let stacks = [("iron_chestplate", 1), ("gold_ingot", 2), (COAST, 2)];
    let (mut game, id) = open(&stacks);
    for slot in 0..3 {
        shift(&mut game, id, STORAGE + slot);
    }
    game.tick();
    assert_eq!(told(&mut game, id).0, [0]);
    // The chestplate comes back trimmed, and goes on the base again.
    left(&mut game, id, RESULT);
    left(&mut game, id, BASE);
    assert_eq!(at(&game, id, BASE), Some(("iron_chestplate", 1)));
    assert_eq!(at(&game, id, RESULT), None);
    game.tick();
    assert_eq!(told(&mut game, id), (vec![1], 1));
    // Without the addition there is nothing to say.
    left(&mut game, id, ADDITION);
    game.tick();
    assert_eq!(told(&mut game, id), (vec![0], 0));
}

/// The material and the pattern of the trim which the result shows.
fn trim(game: &Game, id: i32) -> [String; 2] {
    let inventory = game.players[&id].player.inventory();
    let result = &inventory.slots[inventory.slot_at(RESULT as usize).unwrap()];
    let Slot::Stack(stack) = result else {
        panic!("{result:?}");
    };
    let Some(Tag::Compound(trim)) = stack.component("trim") else {
        panic!("{:?}", stack.component("trim"));
    };
    ["material", "pattern"].map(|key| match trim.get(key) {
        Some(Tag::String(name)) => name.to_string_lossy(),
        other => panic!("{other:?}"),
    })
}

/// The result kept from the last time is not given again for another addition or template.
#[test]
fn a_swapped_input_changes_the_trim() {
    const DUNE: &str = "dune_armor_trim_smithing_template";
    let stacks = [
        ("iron_chestplate", 1),
        ("gold_ingot", 1),
        (COAST, 1),
        ("netherite_ingot", 1),
        (DUNE, 1),
    ];
    let (mut game, id) = open(&stacks);
    for slot in 0..3 {
        shift(&mut game, id, STORAGE + slot);
    }
    let shown =
        |material: &str, pattern: &str| [material, pattern].map(|n| format!("minecraft:{n}"));
    assert_eq!(trim(&game, id), shown("gold", "coast"));
    // Each is put in place of the other, the two other inputs staying where they are.
    left(&mut game, id, STORAGE + 3);
    left(&mut game, id, ADDITION);
    assert_eq!(at(&game, id, ADDITION), Some(("netherite_ingot", 1)));
    assert_eq!(trim(&game, id), shown("netherite", "coast"));
    left(&mut game, id, STORAGE + 3);
    left(&mut game, id, STORAGE + 4);
    left(&mut game, id, TEMPLATE);
    assert_eq!(at(&game, id, TEMPLATE), Some((DUNE, 1)));
    assert_eq!(trim(&game, id), shown("netherite", "dune"));
}

#[test]
fn the_other_gestures_on_the_result_pay_for_it() {
    for (button, input) in [(0, Throw), (1, Throw), (3, Swap)] {
        let stacks = [("diamond_axe", 1), ("netherite_ingot", 1), (UPGRADE, 1)];
        let (mut game, id) = open(&stacks);
        for slot in 0..3 {
            shift(&mut game, id, STORAGE + slot);
        }
        click(&mut game, id, RESULT, button, input);
        for slot in [TEMPLATE, BASE, ADDITION, RESULT] {
            assert_eq!(at(&game, id, slot), None, "{button} {slot}");
        }
        game.tick();
        assert_eq!(told(&mut game, id).1, 1, "{button}");
    }
}

#[test]
fn a_double_click_gathers_nothing_from_the_result() {
    let stacks = [("iron_chestplate", 1), ("gold_ingot", 1), (COAST, 1)];
    let (mut game, id) = open(&stacks);
    for slot in 0..3 {
        shift(&mut game, id, STORAGE + slot);
    }
    left(&mut game, id, BASE);
    left(&mut game, id, BASE);
    click(&mut game, id, HOTBAR, 0, PickupAll);
    assert_eq!(at(&game, id, RESULT), Some(("iron_chestplate", 1)));
    assert_eq!(at(&game, id, ADDITION), Some(("gold_ingot", 1)));
}

#[test]
fn closing_gives_the_inputs_back_and_forgets_the_result() {
    for broken in [false, true] {
        let stacks = [("diamond_sword", 1), ("netherite_ingot", 3), (UPGRADE, 2)];
        let (mut game, id) = open(&stacks);
        for slot in 0..3 {
            shift(&mut game, id, STORAGE + slot);
        }
        if broken {
            let air = Block::AIR.default_state();
            game.chunks.change_block(TABLE, air, UPDATE_ALL);
            game.tick();
        } else {
            game.input(id, Input::CloseContainer).unwrap();
        }
        assert_eq!(window(&game, id), 0, "{broken}");
        let inventory = game.players[&id].player.inventory();
        let held = inventory.slots.iter().filter_map(|slot| match slot {
            Slot::Stack(stack) => Some(name(stack.kind.item, stack.count)),
            _ => None,
        });
        let mut held: Vec<_> = held.collect();
        held.sort_unstable();
        assert_eq!(held, {
            let mut all = stacks;
            all.sort_unstable();
            all.to_vec()
        });
    }
}

/// Building a result copies the components of the base: its weight counts in `BUILD_BUDGET`.
#[test]
fn building_a_result_counts_what_the_base_weighs() {
    let stacks = [("diamond_sword", 1), ("netherite_ingot", 1), (UPGRADE, 1)];
    let (mut game, id) = open(&stacks);
    shift(&mut game, id, STORAGE);
    shift(&mut game, id, STORAGE + 1);
    let inventory = game.players[&id].player.inventory();
    let slot = inventory.slot_at(BASE as usize).unwrap();
    let Slot::Stack(base) = &inventory.slots[slot] else {
        panic!("no base")
    };
    let (weight, before) = (base.kind.weight, inventory.built);
    assert!(weight > 0);
    // The last input makes the result.
    shift(&mut game, id, STORAGE + 2);
    assert_eq!(game.players[&id].player.inventory().built, before + weight);
}
