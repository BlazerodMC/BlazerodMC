//! The window of a furnace.

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::ContainerInput;
use blazerod_world::save::GameType;

use super::tests::{AT, counters, holds, items, ticks};
use crate::game::movement::tests::{arrive, packets, world};
use crate::game::window::tests::{alone, inventory, left, use_block, window};
use crate::game::{Game, Input};
use crate::inventory::Slot;
use crate::world_change::UPDATE_ALL;

const IRON: &str = "minecraft:raw_iron";
const INGOT: &str = "minecraft:iron_ingot";
const COAL: &str = "minecraft:coal";
const BUCKET: &str = "minecraft:bucket";
const DIRT: &str = "minecraft:dirt";
const RECIPE: &str = "minecraft:iron_ingot_from_smelting_raw_iron";
/// Where the storage and the hotbar start in the menu of a furnace.
const STORAGE: i16 = 3;
const HOTBAR: i16 = 30;

/// A player with `stacks` who looks into a `block` which holds `held`.
fn opened(block: Block, held: &[(i8, &str, i32)], stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert!(
        game.chunks
            .change_block(AT, block.default_state(), UPDATE_ALL)
    );
    let mut fields = Compound::new();
    fields.insert("Items", items(held));
    game.chunks.fill_container(AT, fields);
    *game.players.get_mut(&id).unwrap().player.inventory_mut() = inventory(stacks);
    packets(&mut game, id);
    use_block(&mut game, id, AT, false);
    (game, id)
}

fn click(game: &mut Game, id: i32, slot: i16, button: i8, input: ContainerInput) {
    let input = Input::Click {
        container: window(game, id),
        slot,
        button,
        input,
        seen: Default::default(),
    };
    game.input(id, input).unwrap();
}

fn shift(game: &mut Game, id: i32, slot: i16) {
    click(game, id, slot, 0, ContainerInput::QuickMove);
}

/// The slot `slot` of the inventory of `id`.
fn has(game: &Game, id: i32, slot: usize) -> (&'static str, i32) {
    match &game.players[&id].player.inventory().slots[slot] {
        Slot::Stack(stack) => (stack.kind.item.name(), stack.count),
        _ => ("", 0),
    }
}

fn carried(game: &Game, id: i32) -> Option<(&'static str, i32)> {
    let inventory = game.players[&id].player.inventory();
    inventory
        .cursor
        .as_ref()
        .map(|stack| (stack.kind.item.name(), stack.count))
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

fn experience(game: &Game, id: i32) -> (i32, i32, i32) {
    let player = &game.players[&id].player;
    (player.xp_total, player.xp_level, player.score)
}

#[test]
fn each_furnace_opens_its_menu_with_its_values() {
    for (block, menu) in [
        (Block::FURNACE, 15),
        (Block::BLAST_FURNACE, 11),
        (Block::SMOKER, 23),
    ] {
        let (mut game, id) = opened(block, &[], &[]);
        game.tick();
        let sent = packets(&mut game, id);
        let opened = sent.iter().find_map(|packet| match packet {
            Clientbound::OpenScreen(open) => Some(open.menu.0),
            _ => None,
        });
        assert_eq!(opened, Some(menu), "{block:?}");
        let values = sent.iter().filter_map(|packet| match packet {
            Clientbound::ContainerSetData(data) => Some((data.id, data.value)),
            _ => None,
        });
        assert_eq!(values.collect::<Vec<_>>(), [(0, 0), (1, 0), (2, 0), (3, 0)]);
        // Nobody is counted: there is no lid to open.
        assert_eq!(game.chunks.openers(AT), Some(&mut 0));
    }
}

#[test]
fn a_shift_click_sends_each_item_where_it_is_used() {
    let stacks = [
        (0, "minecraft:oak_log", 4),
        (1, COAL, 2),
        (2, DIRT, 1),
        (3, BUCKET, 1),
        (9, IRON, 5),
    ];
    let (mut game, id) = opened(Block::FURNACE, &[], &stacks);
    // What both cooks and burns cooks.
    shift(&mut game, id, HOTBAR);
    shift(&mut game, id, HOTBAR + 1);
    assert_eq!(
        holds(&mut game, AT),
        [("minecraft:oak_log", 4), (COAL, 2), ("", 0)]
    );
    // What the slot of its use does not take stays.
    shift(&mut game, id, STORAGE);
    assert_eq!(has(&game, id, 9), (IRON, 5));
    // The rest goes between the storage and the hotbar, a bucket too.
    shift(&mut game, id, HOTBAR + 2);
    assert_eq!(has(&game, id, 10), (DIRT, 1));
    shift(&mut game, id, STORAGE + 1);
    assert_eq!(has(&game, id, 0), (DIRT, 1));
    shift(&mut game, id, HOTBAR + 3);
    assert_eq!(has(&game, id, 10), (BUCKET, 1));
    // Out of the furnace, to the start of the storage.
    shift(&mut game, id, 0);
    assert_eq!(has(&game, id, 10 + 1), ("minecraft:oak_log", 4));
    shift(&mut game, id, 1);
    assert_eq!(has(&game, id, 12), (COAL, 2));
}

#[test]
fn what_is_cooked_leaves_the_result_for_the_end_of_the_hotbar() {
    let (mut game, id) = opened(Block::FURNACE, &[(2, INGOT, 7)], &[]);
    shift(&mut game, id, 2);
    assert_eq!(has(&game, id, 8), (INGOT, 7));
}

#[test]
fn the_fuel_slot_takes_one_bucket_and_the_result_slot_nothing() {
    let stacks = [(0, BUCKET, 3), (1, DIRT, 2), (2, "minecraft:stick", 8)];
    let (mut game, id) = opened(Block::FURNACE, &[], &stacks);
    left(&mut game, id, HOTBAR);
    left(&mut game, id, 1);
    assert_eq!(carried(&game, id), Some((BUCKET, 2)));
    left(&mut game, id, 2);
    assert_eq!(carried(&game, id), Some((BUCKET, 2)));
    left(&mut game, id, HOTBAR);
    left(&mut game, id, HOTBAR + 1);
    for slot in [1, 2] {
        left(&mut game, id, slot);
    }
    assert_eq!(carried(&game, id), Some((DIRT, 2)));
    assert_eq!(holds(&mut game, AT), [("", 0), (BUCKET, 1), ("", 0)]);
    // A fuel takes its place.
    left(&mut game, id, HOTBAR + 1);
    left(&mut game, id, HOTBAR + 2);
    left(&mut game, id, 1);
    assert_eq!(carried(&game, id), Some((BUCKET, 1)));
    assert_eq!(
        holds(&mut game, AT),
        [("", 0), ("minecraft:stick", 8), ("", 0)]
    );
}

#[test]
fn another_ingredient_starts_the_cooking_again() {
    let stacks = [(0, IRON, 4), (1, "minecraft:raw_copper", 4)];
    let (mut game, id) = opened(Block::BLAST_FURNACE, &[], &stacks);
    left(&mut game, id, HOTBAR);
    left(&mut game, id, 0);
    assert_eq!(counters(&mut game, AT).cooking_total_time, 200);
    let mut entity = game.chunks.block_entity(AT).unwrap().clone();
    entity.insert("cooking_time_spent", Tag::Int(40));
    game.chunks.fill_container(AT, entity);
    // More of the same changes nothing.
    left(&mut game, id, HOTBAR);
    click(&mut game, id, 0, 1, ContainerInput::Pickup);
    assert_eq!(counters(&mut game, AT).cooking_time_spent, 40);
    left(&mut game, id, HOTBAR + 1);
    left(&mut game, id, 0);
    assert_eq!(counters(&mut game, AT).cooking_time_spent, 0);
}

#[test]
fn those_who_look_see_the_furnace_work() {
    let stacks = [(0, IRON, 1), (1, COAL, 1)];
    let (mut game, id) = opened(Block::FURNACE, &[], &stacks);
    let other = arrive(&mut game, GameType::Survival, 2);
    use_block(&mut game, other, AT, false);
    shift(&mut game, id, HOTBAR);
    shift(&mut game, id, HOTBAR + 1);
    game.tick();
    for viewer in [id, other] {
        assert_eq!(
            values(&mut game, viewer),
            [(0, 1600), (1, 1600), (2, 1), (3, 200)]
        );
    }
    game.tick();
    assert_eq!(values(&mut game, other), [(0, 1599), (2, 2)]);
    ticks(&mut game, 197);
    packets(&mut game, other);
    ticks(&mut game, 1);
    // The ingot is in the window of those who have not touched it.
    let sent = alone(&packets(&mut game, other));
    assert_eq!(sent, [(1, 0, 0), (1, 2, 1)]);
    let inventory = game.players[&other].player.inventory();
    let shown = inventory.container_slots();
    let Slot::Stack(result) = &shown[2] else {
        panic!("no result");
    };
    assert_eq!(result.kind.item.name(), INGOT);
}

#[test]
fn two_players_take_from_one_furnace_without_making_items() {
    let (mut game, id) = opened(Block::FURNACE, &[(2, INGOT, 5)], &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    use_block(&mut game, other, AT, false);
    click(&mut game, id, 2, 1, ContainerInput::Pickup);
    left(&mut game, other, 2);
    left(&mut game, id, 2);
    assert_eq!(carried(&game, id), Some((INGOT, 3)));
    assert_eq!(carried(&game, other), Some((INGOT, 2)));
    assert_eq!(holds(&mut game, AT)[2], ("", 0));
}

/// `recipes_used` in the furnace and ingots in its result slot.
fn owes(count: i32, stacks: &[(i8, &str, i32)]) -> (Game, i32) {
    let (mut game, id) = opened(Block::FURNACE, &[(2, INGOT, 8)], stacks);
    let mut used = Compound::new();
    used.insert(RECIPE, Tag::Int(count));
    let mut entity = game.chunks.block_entity(AT).unwrap().clone();
    entity.insert("RecipesUsed", Tag::Compound(used));
    game.chunks.fill_container(AT, entity);
    (game, id)
}

#[test]
fn taking_the_result_gives_its_experience_once() {
    for (button, input) in [
        (0, ContainerInput::Pickup),
        (1, ContainerInput::Pickup),
        (0, ContainerInput::QuickMove),
        (0, ContainerInput::Swap),
        (0, ContainerInput::Throw),
    ] {
        // 10 ingots at 0.7 each.
        let (mut game, id) = owes(10, &[]);
        packets(&mut game, id);
        click(&mut game, id, 2, button, input);
        // An orb where the player stands, taken at the next tick.
        let at = game.players[&id].player.position;
        let orbs: Vec<_> = game.orbs().iter().map(|o| (o.value, o.position)).collect();
        assert_eq!(orbs, [(7, at)], "{input:?}");
        game.tick();
        assert_eq!(experience(&game, id), (7, 1, 7), "{input:?}");
        let told = packets(&mut game, id)
            .into_iter()
            .any(|packet| matches!(packet, Clientbound::SetExperience(sent) if sent.total.0 == 7));
        assert!(told);
        assert!(counters(&mut game, AT).recipes_used.is_empty());
        click(&mut game, id, 2, button, input);
        assert!(game.orbs().is_empty(), "{input:?}");
    }
}

#[test]
fn a_click_which_takes_nothing_gives_no_experience() {
    let (mut game, id) = owes(10, &[(0, DIRT, 1), (1, COAL, 1)]);
    left(&mut game, id, HOTBAR);
    left(&mut game, id, 2);
    left(&mut game, id, HOTBAR);
    shift(&mut game, id, HOTBAR + 1);
    assert_eq!(experience(&game, id), (0, 0, 0));
    assert_eq!(counters(&mut game, AT).recipes_used.len(), 1);
}

/// A recipe of the book takes the result back to the storage, which is not taking it: the
/// furnace still owes its experience.
#[test]
fn a_recipe_placed_takes_the_result_without_paying() {
    let (mut game, id) = owes(10, &[(0, IRON, 3)]);
    game.run_console("recipe give p1 iron_ingot_from_smelting_raw_iron", false);
    let index = blazerod_data::recipes::book_index(RECIPE).unwrap();
    let display = blazerod_data::recipes::BOOK[usize::from(index)].first_display;
    let input = Input::PlaceRecipe {
        container: window(&game, id),
        display: display.into(),
        most: true,
    };
    game.input(id, input).unwrap();
    assert_eq!(holds(&mut game, AT)[0], (IRON, 3));
    assert_eq!(holds(&mut game, AT)[2], ("", 0));
    assert_eq!(has(&game, id, 1), (INGOT, 8));
    assert!(game.orbs().is_empty());
    assert_eq!(counters(&mut game, AT).recipes_used.len(), 1);
}

#[test]
fn what_is_taken_out_of_a_furnace_counts_as_crafted() {
    let (mut game, id) = opened(Block::FURNACE, &[(2, INGOT, 3)], &[]);
    shift(&mut game, id, 2);
    let ingot = blazerod_data::Item::IRON_INGOT.id();
    let stat = crate::stats::Stat::of(blazerod_data::StatType::CRAFTED, ingot);
    assert_eq!(game.players[&id].player.statistics.get(stat), 3);
}
