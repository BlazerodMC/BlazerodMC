//! The window of a brewing stand.

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput;
use blazerod_world::save::GameType;

use super::brewing_tests::water_bottles;
use super::tests::{AT, holds, items, ticks};
use crate::game::movement::tests::{packets, world};
use crate::game::window::tests::{inventory, use_block, window};
use crate::game::{Game, Input};
use crate::inventory::Slot;
use crate::world_change::UPDATE_ALL;

const WART: &str = "minecraft:nether_wart";
const BLAZE: &str = "minecraft:blaze_powder";
const BOTTLE: &str = "minecraft:glass_bottle";
const DIRT: &str = "minecraft:dirt";
/// Where the storage and the hotbar start in the menu of a brewing stand.
const STORAGE: i16 = 5;
const HOTBAR: i16 = 32;

/// A player with `stacks` who looks into a stand which holds `held`, and what they were told.
fn opened(held: &[(i8, &str, i32)], stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    let state = Block::BREWING_STAND.default_state();
    assert!(game.chunks.change_block(AT, state, UPDATE_ALL));
    let mut fields = Compound::new();
    fields.insert("Items", items(held));
    game.chunks.fill_container(AT, fields);
    *game.players.get_mut(&id).unwrap().player.inventory_mut() = inventory(stacks);
    packets(&mut game, id);
    use_block(&mut game, id, AT, false);
    (game, id)
}

fn click(game: &mut Game, id: i32, slot: i16, input: ContainerInput) {
    let input = Input::Click {
        container: window(game, id),
        slot,
        button: 0,
        input,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

fn shift(game: &mut Game, id: i32, slot: i16) {
    click(game, id, slot, ContainerInput::QuickMove);
}

/// The slot `slot` of the inventory of `id`.
fn has(game: &Game, id: i32, slot: usize) -> (&'static str, i32) {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => (stack.kind.item.name(), stack.count),
        _ => ("", 0),
    }
}

/// The values of the menu the client was told of.
fn values(game: &mut Game, id: i32) -> Vec<(i16, i16)> {
    let values = packets(game, id).into_iter();
    values
        .filter_map(|packet| match packet {
            Clientbound::ContainerSetData(data) => Some((data.id, data.value)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_window_opens_and_shows_the_brew_and_the_fuel() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let state = Block::BREWING_STAND.default_state();
    assert!(game.chunks.change_block(AT, state, UPDATE_ALL));
    packets(&mut game, id);
    use_block(&mut game, id, AT, false);
    let sent = packets(&mut game, id);
    let menu = sent.iter().find_map(|packet| match packet {
        Clientbound::OpenScreen(screen) => Some(screen.menu.0),
        _ => None,
    });
    assert_eq!(menu, Some(12));

    let held = [(0, BOTTLE, 1), (3, WART, 1), (4, BLAZE, 1)];
    let (mut game, id) = opened(&held, &[]);
    ticks(&mut game, 1);
    // Brew time, fuel, total brew time, total fuel: a bottle alone does not brew.
    assert_eq!(values(&mut game, id), [(0, 0), (1, 20), (2, 0), (3, 20)]);
}

#[test]
fn a_brew_is_followed_in_the_window() {
    let (mut game, id) = opened(&[], &[]);
    let mut held = water_bottles(&[0]);
    if let Tag::List(others) = items(&[(3, WART, 1), (4, BLAZE, 1)]) {
        held.extend(others);
    }
    let mut fields = Compound::new();
    fields.insert("Items", Tag::List(held));
    game.chunks.fill_container(AT, fields);
    ticks(&mut game, 1);
    packets(&mut game, id);
    ticks(&mut game, 1);
    // Only what changed is told.
    assert_eq!(values(&mut game, id), [(0, 399)]);
    ticks(&mut game, 399);
    assert_eq!(values(&mut game, id).last(), Some(&(0, 0)));
    // The window holds what the stand does.
    let inventory = game.players[&id].player.inventory();
    assert_eq!(inventory.container_slots()[3], Slot::Empty);
}

#[test]
fn shift_clicks_put_each_item_in_its_slot() {
    let stacks = [
        (9, BOTTLE, 4),
        (10, BLAZE, 64),
        (11, BLAZE, 3),
        (12, WART, 2),
        (13, DIRT, 1),
        (0, DIRT, 1),
    ];
    let (mut game, id) = opened(&[], &stacks);
    // One bottle in each of the three slots, the rest stays.
    shift(&mut game, id, STORAGE);
    assert_eq!(has(&game, id, 9), (BOTTLE, 1));
    // Blaze powder is fuel first, then an ingredient.
    shift(&mut game, id, STORAGE + 1);
    shift(&mut game, id, STORAGE + 2);
    assert_eq!(
        holds(&mut game, AT),
        [
            (BOTTLE, 1),
            (BOTTLE, 1),
            (BOTTLE, 1),
            (BLAZE, 3),
            (BLAZE, 64)
        ]
    );
    // Neither the fuel nor the ingredient slot takes the wart: it stays.
    shift(&mut game, id, STORAGE + 3);
    assert_eq!(has(&game, id, 12), (WART, 2));
    // What goes nowhere passes between the storage and the hotbar.
    shift(&mut game, id, STORAGE + 4);
    shift(&mut game, id, HOTBAR);
    assert_eq!((has(&game, id, 0), has(&game, id, 9).0), (("", 0), BOTTLE));
    assert_eq!(
        (has(&game, id, 13), has(&game, id, 10)),
        (("", 0), (DIRT, 2))
    );
    // Out of the stand: onto what is alike, else from the end of the hotbar.
    shift(&mut game, id, 0);
    shift(&mut game, id, 3);
    assert_eq!(
        (has(&game, id, 9), has(&game, id, 8)),
        ((BOTTLE, 2), (BLAZE, 3))
    );
}

#[test]
fn the_slots_take_only_what_is_theirs() {
    let (mut game, id) = opened(&[], &[(9, DIRT, 5), (10, BOTTLE, 8)]);
    click(&mut game, id, STORAGE, ContainerInput::Pickup);
    for slot in 0..5 {
        click(&mut game, id, slot, ContainerInput::Pickup);
    }
    assert_eq!(holds(&mut game, AT), vec![("", 0); 5]);
    click(&mut game, id, STORAGE, ContainerInput::Pickup);
    click(&mut game, id, STORAGE + 1, ContainerInput::Pickup);
    // A bottle slot holds one; the others take no bottle.
    for slot in [3, 4, 1] {
        click(&mut game, id, slot, ContainerInput::Pickup);
    }
    assert_eq!(
        holds(&mut game, AT),
        [("", 0), (BOTTLE, 1), ("", 0), ("", 0), ("", 0)]
    );
}

/// What fits of a fuel goes to the fuel slot, and nothing of the rest to the ingredient's.
#[test]
fn a_fuel_which_partly_fits_stops_at_the_fuel_slot() {
    let (mut game, id) = opened(&[(4, BLAZE, 63)], &[(9, BLAZE, 3)]);
    shift(&mut game, id, STORAGE);
    assert_eq!(holds(&mut game, AT)[3..], [("", 0), (BLAZE, 64)]);
    assert_eq!(has(&game, id, 9), (BLAZE, 2));
}

#[test]
fn the_inventory_has_its_own_rules_once_the_window_is_closed() {
    let (mut game, id) = opened(&[], &[(9, BLAZE, 3)]);
    game.input(id, Input::CloseContainer).unwrap();
    // Menu slot 9 of the inventory's window: from the storage to the hotbar.
    let click = Input::Click {
        container: 0,
        slot: 9,
        button: 0,
        input: ContainerInput::QuickMove,
        seen: Default::default(),
    };
    game.input(id, click).unwrap();
    assert_eq!(
        (has(&game, id, 9), has(&game, id, 0)),
        (("", 0), (BLAZE, 3))
    );
}
