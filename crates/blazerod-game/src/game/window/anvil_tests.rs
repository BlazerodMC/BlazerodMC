//! The window of an anvil. In its menu: the item 0, what is added 1, the result 2, the storage
//! from 3 and the hotbar from 30.

use blazerod_data::{Block, BlockState};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput::{
    self, Pickup, PickupAll, QuickMove, Swap, Throw,
};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::grindstone_tests::{entry, written};
use super::tests::{use_block, window};
use crate::collision::BlockView as _;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::{Game, Input};
use crate::inventory::{Inventory, Slot};
use crate::item_entity::ItemEntity;

const AT: [i32; 3] = [2, FLOOR as i32, 0];
const RESULT: i16 = 2;
const STORAGE: i16 = 3;

/// A player of level `level` with these stacks in their storage, the anvil open.
fn open(mode: GameType, level: i32, stacks: &[&str]) -> (Game, i32) {
    let (mut game, id) = world(mode, &[(AT, Block::ANVIL)]);
    let list = (9..).zip(stacks);
    let list = list.map(|(slot, text)| Tag::Compound(entry(slot, text)));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(list.collect()));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = Inventory::read(&file);
    player.xp_level = level;
    packets(&mut game, id);
    use_block(&mut game, id, AT, false);
    (game, id)
}

/// The same with the first two stacks in the inputs, in order.
fn loaded(level: i32, stacks: &[&str]) -> (Game, i32) {
    let (mut game, id) = open(GameType::Survival, level, stacks);
    for slot in (STORAGE..).take(stacks.len()) {
        click(&mut game, id, slot, 0, QuickMove);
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

fn rename(game: &mut Game, id: i32, name: &str) {
    game.input(id, Input::RenameItem(name.to_owned())).unwrap();
}

fn at(game: &Game, id: i32, menu: i16) -> Option<String> {
    let inventory = game.players[&id].player.inventory();
    let slot = inventory.slot_at(menu as usize).unwrap();
    match &inventory.slots[slot] {
        Slot::Stack(stack) => Some(written(stack)),
        _ => None,
    }
}

/// The result and the price shown.
fn made(game: &Game, id: i32) -> (Option<String>, i16) {
    let cost = game.players[&id].player.inventory().data_slot().unwrap();
    (at(game, id, RESULT), cost)
}

fn level(game: &Game, id: i32) -> i32 {
    game.players[&id].player.xp_level
}

#[test]
fn a_right_click_opens_the_anvil_and_shows_its_price() {
    let (mut game, id) = open(GameType::Survival, 0, &["stone 1"]);
    let sent = packets(&mut game, id);
    let opened = sent.iter().find_map(|packet| match packet {
        Clientbound::OpenScreen(open) => Some(open.menu),
        _ => None,
    });
    assert_eq!(opened, Some(VarInt(9)));
    assert_eq!(game.players[&id].player.inventory().menu_len(), 39);
    click(&mut game, id, STORAGE, 0, QuickMove);
    rename(&mut game, id, "Rock");
    game.tick();
    let prices = packets(&mut game, id);
    let price = prices.iter().filter_map(|packet| match packet {
        Clientbound::ContainerSetData(data) => Some(data.value),
        _ => None,
    });
    assert_eq!(price.collect::<Vec<_>>().last(), Some(&1));
}

#[test]
fn every_work_has_the_result_and_price_of_vanilla() {
    // The two inputs, the result and its price, for a player of level 30.
    let cases: &[([&str; 2], Option<&str>, i16)] = &[
        // Repair with material: a quarter of the durability for each.
        (
            ["iron_pickaxe 1 200", "iron_ingot 5"],
            Some("iron_pickaxe 1 cost=1"),
            4,
        ),
        (
            ["iron_pickaxe 1 200", "iron_ingot 2"],
            Some("iron_pickaxe 1 76 cost=1"),
            2,
        ),
        (["iron_pickaxe 1", "iron_ingot 2"], None, 0),
        (["iron_pickaxe 1 200", "diamond 2"], None, 0),
        // By merging, with 12% more.
        (
            ["iron_pickaxe 1 200", "iron_pickaxe 1 150"],
            Some("iron_pickaxe 1 70 cost=1"),
            2,
        ),
        (["iron_pickaxe 1", "iron_pickaxe 1 150"], None, 0),
        (["iron_pickaxe 1 200", "iron_shovel 1 150"], None, 0),
        (["stone 1", "stone 1"], None, 0),
        // The earlier uses of both are paid, and the larger one doubles.
        (
            ["iron_pickaxe 1 200 cost:3", "iron_pickaxe 1 150 cost:1"],
            Some("iron_pickaxe 1 70 cost=7"),
            6,
        ),
        // Enchantments: equal levels make one more, up to the maximum.
        (
            [
                "diamond_sword 1 sharpness=3",
                "enchanted_book 1 sharpness=3",
            ],
            Some("diamond_sword 1 sharpness=4 cost=1"),
            4,
        ),
        (
            [
                "diamond_sword 1 sharpness=5",
                "enchanted_book 1 sharpness=5",
            ],
            Some("diamond_sword 1 sharpness=5 cost=1"),
            5,
        ),
        (
            ["diamond_sword 1", "diamond_sword 1 unbreaking=3"],
            Some("diamond_sword 1 unbreaking=3 cost=1"),
            6,
        ),
        (
            [
                "enchanted_book 1 sharpness=1",
                "enchanted_book 1 sharpness=1",
            ],
            Some("enchanted_book 1 sharpness=2 cost=1"),
            2,
        ),
        // What excludes another is left out, at a level each.
        (
            ["diamond_sword 1 sharpness=1", "enchanted_book 1 smite=2"],
            None,
            0,
        ),
        (
            [
                "diamond_sword 1 sharpness=1",
                "enchanted_book 1 smite=2,unbreaking=3",
            ],
            Some("diamond_sword 1 sharpness=1,unbreaking=3 cost=1"),
            4,
        ),
        // The item must be one the enchantment is for.
        (["iron_shovel 1", "enchanted_book 1 sharpness=1"], None, 0),
        // A stack is enchanted only in creative.
        (
            ["compass 2", "enchanted_book 1 vanishing_curse=1"],
            None,
            40,
        ),
        // Too expensive.
        (["iron_pickaxe 1 200 cost:39", "iron_ingot 1"], None, 40),
        (
            ["iron_pickaxe 1 200 cost:38", "iron_ingot 1"],
            Some("iron_pickaxe 1 138 cost=77"),
            39,
        ),
    ];
    for (stacks, result, price) in cases {
        let (game, id) = loaded(30, stacks);
        assert_eq!(
            made(&game, id),
            (result.map(str::to_owned), *price),
            "{stacks:?}"
        );
    }
}

#[test]
fn the_level_needed_is_enough_and_one_less_is_not() {
    for (has, left) in [(4, 0), (3, 3)] {
        let (mut game, id) = loaded(has, &["iron_pickaxe 1 200", "iron_ingot 5"]);
        click(&mut game, id, RESULT, 0, Pickup);
        assert_eq!(level(&game, id), left);
    }
}

#[test]
fn a_repair_cost_at_the_ends_of_its_number_stays_in_bounds() {
    // Below zero counts as none; the largest is too dear, and doubling it saturates.
    let (game, id) = loaded(30, &["iron_pickaxe 1 200 cost:-5", "iron_ingot 1"]);
    assert_eq!(
        made(&game, id),
        (Some("iron_pickaxe 1 138 cost=1".to_owned()), 1)
    );
    let stacks = ["iron_pickaxe 1 200 cost:2147483647", "iron_ingot 1"];
    let (mut game, id) = open(GameType::Creative, 0, &stacks);
    click(&mut game, id, STORAGE, 0, QuickMove);
    click(&mut game, id, STORAGE + 1, 0, QuickMove);
    let result = Some("iron_pickaxe 1 138 cost=2147483647".to_owned());
    assert_eq!(made(&game, id), (result, -1));
}

#[test]
fn a_name_is_bounded_filtered_and_costs_a_level() {
    let (mut game, id) = loaded(30, &["stone 64"]);
    let same = |game: &Game, name: Option<String>| assert_eq!(made(game, id).0, name);
    // The name it already has.
    rename(&mut game, id, "Stone");
    same(&game, None);
    rename(&mut game, id, "   ");
    same(&game, None);
    rename(&mut game, id, "§Ro\u{7f}ck\n");
    same(&game, Some("stone 64 name:Rock".to_owned()));
    let long = "a".repeat(50);
    rename(&mut game, id, &long);
    same(&game, Some(format!("stone 64 name:{long}")));
    // Too long in UTF-16 units: the name before stays.
    rename(&mut game, id, &"a".repeat(51));
    rename(&mut game, id, &"\u{1F600}".repeat(26));
    same(&game, Some(format!("stone 64 name:{long}")));
    assert_eq!(made(&game, id).1, 1);

    // A name is taken away by an empty one, and earlier uses never make a name too dear.
    let (mut game, id) = loaded(39, &["stone 1 cost:100 name:Rock"]);
    rename(&mut game, id, "");
    assert_eq!(made(&game, id), (Some("stone 1 cost=100".to_owned()), 39));
    click(&mut game, id, RESULT, 0, Pickup);
    assert_eq!(level(&game, id), 0);
}

#[test]
fn a_taking_uses_the_inputs_and_the_levels() {
    let (mut game, id) = loaded(30, &["iron_pickaxe 1 200", "iron_ingot 5"]);
    click(&mut game, id, RESULT, 0, QuickMove);
    assert_eq!(level(&game, id), 26);
    let left = [at(&game, id, 0), at(&game, id, 1), at(&game, id, 2)];
    assert_eq!(left, [None, Some("iron_ingot 1".to_owned()), None]);
    assert_eq!(made(&game, id).1, 0);

    // A new name alone leaves the second input.
    let (mut game, id) = loaded(30, &["iron_pickaxe 1", "iron_pickaxe 1"]);
    rename(&mut game, id, "Rock");
    click(&mut game, id, RESULT, 0, Pickup);
    assert_eq!(
        (at(&game, id, 0), at(&game, id, 1)),
        (None, Some("iron_pickaxe 1".to_owned()))
    );

    // Creative pays nothing and has no limit.
    let (mut game, id) = open(
        GameType::Creative,
        5,
        &["iron_pickaxe 1 200 cost:99", "iron_ingot 1"],
    );
    click(&mut game, id, STORAGE, 0, QuickMove);
    click(&mut game, id, STORAGE + 1, 0, QuickMove);
    click(&mut game, id, RESULT, 0, Pickup);
    assert!(game.players[&id].player.inventory().cursor.is_some());
    assert_eq!(level(&game, id), 5);
}

#[test]
fn without_the_levels_no_click_takes_the_result() {
    let clicks = [
        (0, Pickup),
        (1, Pickup),
        (0, QuickMove),
        (0, Throw),
        (1, Throw),
        (0, Swap),
        (40, Swap),
        (0, PickupAll),
    ];
    for (button, input) in clicks {
        let (mut game, id) = loaded(3, &["iron_pickaxe 1 200", "iron_ingot 5"]);
        click(&mut game, id, RESULT, button, input);
        assert_eq!(
            made(&game, id),
            (Some("iron_pickaxe 1 cost=1".to_owned()), 4)
        );
        assert_eq!(at(&game, id, 0), Some("iron_pickaxe 1 200".to_owned()));
        assert_eq!(at(&game, id, 1), Some("iron_ingot 5".to_owned()));
        assert_eq!(level(&game, id), 3, "{button} {input:?}");
    }
}

/// The first seed whose first float is below, or not below, the chance of wear.
fn seed(wears: bool) -> i64 {
    (0..)
        .find(|&seed| (LegacyRandom::new(seed).next_float() < 0.12) == wears)
        .unwrap()
}

/// Renames the stone of storage slot `slot`, with the next draw wearing the anvil or not; returns the block then and
/// the events heard.
fn taking(game: &mut Game, id: i32, slot: i16, wears: bool) -> (BlockState, Vec<i32>) {
    click(game, id, STORAGE + slot, 0, QuickMove);
    rename(game, id, "Rock");
    packets(game, id);
    game.entities.random = LegacyRandom::new(seed(wears));
    click(game, id, RESULT, 0, Throw);
    game.tick();
    let events = packets(game, id);
    let events = events.iter().filter_map(|packet| match packet {
        Clientbound::LevelEvent(event) => Some(event.event),
        _ => None,
    });
    let state = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    (state, events.collect())
}

#[test]
fn a_taking_may_wear_the_block_until_it_breaks() {
    let stacks = ["stone 1", "stone 1", "stone 1", "stone 1"];
    let (mut game, id) = open(GameType::Survival, 30, &stacks);
    let facing = |state: BlockState| state.properties().find(|p| p.0 == "facing").map(|p| p.1);
    let start = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    let turned = start.with_property("facing", "east").unwrap();
    game.chunks
        .change_block(AT, turned, crate::world_change::UPDATE_CLIENTS);

    let (state, events) = taking(&mut game, id, 0, false);
    assert_eq!((state.block(), events), (Block::ANVIL, vec![1030]));
    let (state, events) = taking(&mut game, id, 1, true);
    assert_eq!((state.block(), events), (Block::CHIPPED_ANVIL, vec![1030]));
    assert_eq!(facing(state), Some("east"));
    // The window stays on a worn anvil.
    assert_ne!(window(&game, id), 0);
    let (state, _) = taking(&mut game, id, 2, true);
    assert_eq!(state.block(), Block::DAMAGED_ANVIL);
    let (state, events) = taking(&mut game, id, 3, true);
    assert_eq!((state.block(), events), (Block::AIR, vec![1029]));
    assert_eq!(window(&game, id), 0);
}

#[test]
fn creative_wears_no_anvil() {
    let (mut game, id) = open(GameType::Creative, 0, &["stone 1"]);
    let (state, events) = taking(&mut game, id, 0, true);
    assert_eq!((state.block(), events), (Block::ANVIL, vec![1030]));
}

/// Vanilla uses the input up and forgets the rest of the result: here it is thrown.
#[test]
fn what_a_shift_click_has_no_room_for_is_thrown() {
    let (mut game, id) = open(GameType::Survival, 30, &["stone 64", "stone 60 name:Rock"]);
    click(&mut game, id, STORAGE, 0, QuickMove);
    let dirt = crate::crafting::stack(blazerod_data::Item::DIRT, 64, None);
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    // Every slot but the named stones is full.
    loop {
        let mut more = dirt.clone();
        if inventory.add(&mut more, 0, false).is_none() {
            break;
        }
    }
    rename(&mut game, id, "Rock");
    click(&mut game, id, RESULT, 0, QuickMove);
    assert_eq!(at(&game, id, 0), None);
    assert_eq!(
        at(&game, id, STORAGE + 1),
        Some("stone 64 name:Rock".to_owned())
    );
    let thrown = game.entities.store.of::<ItemEntity>();
    let thrown: Vec<_> = thrown.iter().map(|item| written(&item.stack)).collect();
    assert_eq!(thrown, ["stone 60 name:Rock"]);
}

/// What the inputs give depends on the mode: creative puts any enchantment on anything.
#[test]
fn a_mode_changed_with_the_window_open_changes_the_result() {
    let stacks = ["iron_pickaxe 1", "enchanted_book 1 sharpness=1"];
    let (mut game, id) = loaded(30, &stacks);
    assert_eq!(at(&game, id, RESULT), None);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.force_game_mode(GameType::Creative);
    rename(&mut game, id, "Rock");
    let made = at(&game, id, RESULT).unwrap();
    assert!(made.contains("sharpness=1"), "{made}");
}

#[test]
fn a_rename_counts_the_weight_of_the_one_stack_it_writes_and_waits_like_a_click() {
    let (mut game, id) = loaded(30, &["iron_pickaxe 1 200", "iron_ingot 5"]);
    let inventory = game.players[&id].player.inventory();
    let Slot::Stack(input) = &inventory.slots[inventory.slot_at(0).unwrap()] else {
        panic!("no input")
    };
    let (weight, before) = (input.kind.weight, inventory.built);
    // The repair is not worked out again.
    rename(&mut game, id, "Rock");
    assert_eq!(game.players[&id].player.inventory().built, before + weight);
    let renaming = Input::RenameItem("a".to_owned());
    assert!(!game.must_wait(id, &renaming));
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().built = crate::inventory::BUILD_BUDGET;
    assert!(game.must_wait(id, &renaming));
}

#[test]
fn a_double_click_gathers_the_result_and_takes_it() {
    let stacks = ["stone 1", "stone 1 name:Rock"];
    let (mut game, id) = open(GameType::Survival, 30, &stacks);
    click(&mut game, id, STORAGE, 0, QuickMove);
    rename(&mut game, id, "Rock");
    click(&mut game, id, STORAGE + 1, 0, Pickup);
    click(&mut game, id, STORAGE, 0, PickupAll);
    let inventory = game.players[&id].player.inventory();
    let held = inventory.cursor.as_ref().map(written);
    assert_eq!(held, Some("stone 2 name:Rock".to_owned()));
    assert_eq!((at(&game, id, 0), at(&game, id, RESULT)), (None, None));
    assert_eq!(level(&game, id), 29);
}

#[test]
fn a_rename_is_not_heard_without_the_anvil() {
    let (mut game, id) = loaded(30, &["stone 1"]);
    let air = Block::AIR.default_state();
    game.chunks
        .change_block(AT, air, crate::world_change::UPDATE_CLIENTS);
    rename(&mut game, id, "Rock");
    assert_eq!(at(&game, id, RESULT), None);
}

#[test]
fn a_closed_window_forgets_the_name() {
    let (mut game, id) = loaded(30, &["stone 1"]);
    rename(&mut game, id, "Rock");
    game.input(id, Input::CloseContainer).unwrap();
    use_block(&mut game, id, AT, false);
    // What was given back is the first of the hotbar.
    click(&mut game, id, 30, 0, QuickMove);
    assert_eq!(
        (at(&game, id, 0).is_some(), at(&game, id, RESULT)),
        (true, None)
    );
}

#[test]
fn a_shift_click_from_the_hotbar_reaches_the_inputs() {
    let (mut game, id) = open(GameType::Survival, 30, &["stone 1"]);
    click(&mut game, id, STORAGE, 0, Swap);
    assert_eq!(at(&game, id, 30), Some("stone 1".to_owned()));
    click(&mut game, id, 30, 0, QuickMove);
    assert_eq!(at(&game, id, 0), Some("stone 1".to_owned()));
}
