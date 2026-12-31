//! The crafting grid of a player in the game: what is sent back, what closing, leaving and saving
//! do with it, and what gets thrown.

use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput;
use blazerod_world::save::GameType;

use crate::game::movement::creative_price;
use crate::game::movement::tests::{arrive, packets, world};
use crate::game::{Game, Input};
use crate::inventory::{BUILD_BUDGET, Creative, Inventory, Slot};

/// The `Inventory` slot of the crafting result, and the first of the grid.
const RESULT: usize = 41;
const GRID: usize = 42;

fn inventory(stacks: &[(i8, &str, i32)]) -> Inventory {
    let entry = |&(slot, item, count): &(i8, &str, i32)| {
        let mut entry = Compound::new();
        entry.insert("Slot", Tag::Byte(slot));
        entry.insert("id", Tag::String(item.into()));
        entry.insert("count", Tag::Int(count));
        Tag::Compound(entry)
    };
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(stacks.iter().map(entry).collect()));
    Inventory::read(&file)
}

/// A survival player with these stacks.
fn player(stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    give(&mut game, id, stacks);
    (game, id)
}

fn give(game: &mut Game, id: i32, stacks: &[(i8, &str, i32)]) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    *player.inventory_mut() = inventory(stacks);
}

fn click(game: &mut Game, id: i32, slot: i16, button: i8, input: ContainerInput) {
    let input = Input::Click {
        container: 0,
        slot,
        button,
        input,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

/// Takes the stack of menu slot `from` and puts one item of it in each of the slots `to`.
fn spread(game: &mut Game, id: i32, from: i16, to: &[i16]) {
    click(game, id, from, 0, ContainerInput::Pickup);
    for &slot in to {
        click(game, id, slot, 1, ContainerInput::Pickup);
    }
    click(game, id, from, 0, ContainerInput::Pickup);
}

fn at(inventory: &Inventory, slot: usize) -> Option<(&'static str, i32)> {
    match &inventory.slots[slot] {
        Slot::Stack(stack) => Some((stack.kind.item.name(), stack.count)),
        _ => None,
    }
}

fn held(game: &Game, id: i32, slot: usize) -> Option<(&'static str, i32)> {
    at(&game.players[&id].player.inventory(), slot)
}

fn on_the_ground(game: &Game) -> Vec<(&'static str, i32)> {
    let items = game.items().iter();
    items
        .map(|item| (item.stack.kind.item.name(), item.stack.count))
        .collect()
}

/// Every slot of the inventory full of dirt, but those in `others`.
fn full(others: &[(i8, &'static str, i32)]) -> Vec<(i8, &'static str, i32)> {
    let dirt = (0..36).filter(|slot| others.iter().all(|other| other.0 != *slot));
    let dirt = dirt.map(|slot| (slot, "minecraft:dirt", 64));
    dirt.chain(others.iter().copied()).collect()
}

const LOG: &str = "minecraft:oak_log";
const PLANKS: &str = "minecraft:oak_planks";

#[test]
fn a_change_of_the_grid_sends_the_result() {
    let (mut game, id) = player(&[(9, LOG, 2)]);
    packets(&mut game, id);
    click(&mut game, id, 9, 0, ContainerInput::Pickup);
    click(&mut game, id, 1, 0, ContainerInput::Pickup);
    game.tick();
    let sent = packets(&mut game, id).into_iter().rev();
    let content = sent.into_iter().find_map(|packet| match packet {
        Clientbound::ContainerSetContent(content) => Some(content.items.0),
        _ => None,
    });
    let result = &content.unwrap()[0];
    assert_eq!(
        (result.item, result.count),
        (Item::from_name(PLANKS).unwrap(), 4)
    );
}

#[test]
fn closing_the_window_gives_the_cursor_and_the_grid_back() {
    let (mut game, id) = player(&[(9, LOG, 2), (10, "minecraft:stone", 3)]);
    click(&mut game, id, 9, 0, ContainerInput::Pickup);
    click(&mut game, id, 4, 0, ContainerInput::Pickup);
    click(&mut game, id, 10, 0, ContainerInput::Pickup);
    assert_eq!(held(&game, id, RESULT), Some((PLANKS, 4)));
    game.input(id, Input::CloseContainer).unwrap();
    // `placeItemBackInInventory`: the first free slots, the cursor first.
    assert_eq!(held(&game, id, 0), Some(("minecraft:stone", 3)));
    assert_eq!(held(&game, id, 1), Some((LOG, 2)));
    assert_eq!(held(&game, id, GRID + 3), None);
    assert_eq!(held(&game, id, RESULT), None);
    assert!(game.players[&id].player.inventory().cursor.is_none());
    assert!(on_the_ground(&game).is_empty());
}

#[test]
fn what_finds_no_room_is_thrown_when_the_window_closes() {
    let (mut game, id) = player(&[(9, LOG, 2)]);
    spread(&mut game, id, 9, &[1, 2]);
    // The slots freed meanwhile are taken.
    let stacks = full(&[]);
    let inventory_now = game.players[&id].player.inventory();
    let mut filled = inventory(&stacks);
    filled.slots[GRID..].clone_from_slice(&inventory_now.slots[GRID..]);
    *game.players.get_mut(&id).unwrap().player.inventory_mut() = filled;
    game.input(id, Input::CloseContainer).unwrap();
    assert_eq!(on_the_ground(&game), [(LOG, 1), (LOG, 1)]);
    assert_eq!(held(&game, id, GRID), None);
}

#[test]
fn a_crafted_stack_that_does_not_fit_is_thrown() {
    // Room for two planks on the stack of slot 0, and no free slot once the log is placed.
    let (mut game, id) = player(&full(&[(0, PLANKS, 62), (9, LOG, 1)]));
    click(&mut game, id, 9, 0, ContainerInput::Pickup);
    click(&mut game, id, 1, 0, ContainerInput::Pickup);
    let dirt = Some(("minecraft:dirt", 64));
    assert_eq!(held(&game, id, 9), None);
    // The free slot of the log is filled, so that only slot 0 takes planks.
    let now = game.players[&id].player.inventory().slots[10].clone();
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[9] = now;
    assert_eq!(held(&game, id, 9), dirt);
    click(&mut game, id, 0, 0, ContainerInput::QuickMove);
    assert_eq!(held(&game, id, 0), Some((PLANKS, 64)));
    assert_eq!(held(&game, id, GRID), None);
    assert_eq!(on_the_ground(&game), [(PLANKS, 2)]);
}

#[test]
fn throwing_the_result_crafts_as_long_as_it_is_the_same() {
    let (mut game, id) = player(&[(9, LOG, 3)]);
    click(&mut game, id, 9, 0, ContainerInput::Pickup);
    click(&mut game, id, 1, 0, ContainerInput::Pickup);
    click(&mut game, id, 0, 0, ContainerInput::Throw);
    assert_eq!(on_the_ground(&game), [(PLANKS, 4)]);
    assert_eq!(held(&game, id, GRID), Some((LOG, 2)));
    click(&mut game, id, 0, 1, ContainerInput::Throw);
    assert_eq!(on_the_ground(&game), [(PLANKS, 4); 3]);
    assert_eq!(held(&game, id, GRID), None);
}

#[test]
fn a_save_writes_the_window_put_away_and_leaves_it_open() {
    let (mut game, id) = player(&[(9, LOG, 2)]);
    let saved = |game: &mut Game| {
        let (uuid, _, saved) = game.save_players().next().unwrap();
        Inventory::read(&saved.save(uuid))
    };
    // The grid alone.
    spread(&mut game, id, 9, &[1]);
    assert_eq!(at(&saved(&mut game), 9), Some((LOG, 2)));
    click(&mut game, id, 9, 0, ContainerInput::Pickup);
    let back = saved(&mut game);
    // The cursor first, into the first free slot, then the grid onto it.
    assert_eq!((at(&back, 0), at(&back, 9)), (Some((LOG, 2)), None));
    assert_eq!(held(&game, id, GRID), Some((LOG, 1)));
    assert!(game.players[&id].player.inventory().cursor.is_some());
}

#[test]
fn a_leaving_player_drops_the_cursor_then_the_grid() {
    let (mut game, id) = player(&[(9, LOG, 2), (10, "minecraft:stone", 1)]);
    spread(&mut game, id, 9, &[1]);
    click(&mut game, id, 10, 0, ContainerInput::Pickup);
    // Another player sees what is dropped.
    arrive(&mut game, GameType::Survival, 2);
    let (uuid, saved) = game.leave(id).unwrap();
    assert!(saved.inventory().is_put_away());
    let back = Inventory::read(&saved.save(uuid));
    // What stayed in the slot; neither the log of the grid nor the stone of the cursor.
    assert_eq!(at(&back, 9), Some((LOG, 1)));
    assert_eq!(at(&back, 10), None);
    let mut dropped = on_the_ground(&game);
    dropped.sort();
    assert_eq!(dropped, [(LOG, 1), ("minecraft:stone", 1)]);
}

/// Two honey bottles in one slot of the grid, no room anywhere, and the sugar taken: a glass
/// bottle has nowhere to go.
fn sugar_from_a_full_inventory(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    give(&mut game, id, &[(9, "minecraft:honey_bottle", 2)]);
    click(&mut game, id, 9, 0, ContainerInput::Pickup);
    click(&mut game, id, 1, 0, ContainerInput::Pickup);
    let inventory_now = game.players[&id].player.inventory();
    let mut filled = inventory(&full(&[]));
    filled.slots[GRID..].clone_from_slice(&inventory_now.slots[GRID..]);
    filled.slots[RESULT] = inventory_now.slots[RESULT].clone();
    *game.players.get_mut(&id).unwrap().player.inventory_mut() = filled;
    click(&mut game, id, 0, 0, ContainerInput::Pickup);
    assert_eq!(held(&game, id, GRID), Some(("minecraft:honey_bottle", 1)));
    (game, id)
}

#[test]
fn a_remainder_with_no_room_is_thrown() {
    let (game, _) = sugar_from_a_full_inventory(GameType::Survival);
    assert_eq!(on_the_ground(&game), [("minecraft:glass_bottle", 1)]);
}

#[test]
fn a_remainder_with_no_room_is_consumed_with_infinite_materials() {
    let (game, _) = sugar_from_a_full_inventory(GameType::Creative);
    assert!(on_the_ground(&game).is_empty());
}

#[test]
fn what_does_not_fit_of_a_crafted_stack_is_not_thrown_by_hand() {
    let (mut game, id) = player(&full(&[(0, PLANKS, 62), (9, LOG, 1)]));
    click(&mut game, id, 9, 0, ContainerInput::Pickup);
    click(&mut game, id, 1, 0, ContainerInput::Pickup);
    let now = game.players[&id].player.inventory().slots[10].clone();
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[9] = now;
    click(&mut game, id, 0, 0, ContainerInput::QuickMove);
    let thrown: Vec<_> = game.items().iter().map(|item| item.thrower).collect();
    assert_eq!(thrown, [None]);
}

#[test]
fn a_save_puts_the_cursor_then_the_grid_into_the_off_hand_and_armor() {
    let (mut game, id) = player(&[(9, LOG, 1), (10, "minecraft:iron_helmet", 1)]);
    // The helmet on the grid, the log on the cursor.
    spread(&mut game, id, 10, &[1]);
    click(&mut game, id, 9, 0, ContainerInput::Pickup);
    let now = game.players[&id].player.inventory();
    let mut filled = inventory(&full(&[]));
    filled.slots[GRID..].clone_from_slice(&now.slots[GRID..]);
    filled.cursor = now.cursor.clone();
    *game.players.get_mut(&id).unwrap().player.inventory_mut() = filled;
    let (uuid, _, saved) = game.save_players().next().unwrap();
    let back = Inventory::read(&saved.save(uuid));
    // The log of the cursor in the off hand, the helmet of the grid on the head.
    assert_eq!(at(&back, 40), Some((LOG, 1)));
    assert_eq!(at(&back, 39), Some(("minecraft:iron_helmet", 1)));
}

#[test]
fn past_what_a_tick_may_build_clicks_wait_for_the_next() {
    let (mut game, id) = player(&[(9, LOG, 2)]);
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    inventory.built = BUILD_BUDGET;
    let next = Input::Click {
        container: 0,
        slot: 9,
        button: 0,
        input: ContainerInput::Pickup,
        seen: Default::default(),
    };
    assert!(game.must_wait(id, &next));
    let creative = Input::CreativeSlot(9, Creative::Ignored);
    assert!(game.must_wait(id, &creative));
    // What builds nothing goes on.
    assert!(!game.must_wait(id, &Input::Punch));
    game.tick();
    assert!(!game.must_wait(id, &next));
}

#[test]
fn a_build_counts_in_the_shared_load() {
    let (mut game, id) = player(&[
        (9, "minecraft:shulker_box", 1),
        (10, "minecraft:white_dye", 1),
    ]);
    for (from, cell) in [(9, 1), (10, 2)] {
        click(&mut game, id, from, 0, ContainerInput::Pickup);
        click(&mut game, id, cell, 0, ContainerInput::Pickup);
    }
    let built = game.players[&id].player.inventory().built;
    assert!(built >= 8, "{built}");
    assert_eq!(game.load, built as u64 / 8);
    assert_eq!(game.players[&id].travel.spent, game.load);
}

#[test]
fn a_build_from_a_creative_stack_counts_too() {
    let (mut game, id) = world(GameType::Creative, &[]);
    let mut prices = 0;
    for (slot, name) in [(1, "minecraft:shulker_box"), (2, "minecraft:white_dye")] {
        let Slot::Stack(stack) = inventory(&[(0, name, 1)]).slots[0].clone() else {
            panic!("{name} is unreadable");
        };
        let creative = Creative::Set(Some(stack));
        prices += creative_price(&creative);
        game.input(id, Input::CreativeSlot(slot, creative)).unwrap();
    }
    let built = game.players[&id].player.inventory().built;
    assert!(built >= 8, "{built}");
    assert_eq!(game.load, prices + built as u64 / 8);
    assert_eq!(game.players[&id].travel.spent, game.load);
}
