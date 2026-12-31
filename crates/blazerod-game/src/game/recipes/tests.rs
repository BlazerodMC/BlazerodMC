//! What a player learns by playing, as long as there are no advancements.

use std::collections::BTreeSet;

use blazerod_data::Block;
use blazerod_data::recipes::{
    BOOK, UNLOCKED_AT_ONCE, UNLOCKED_BY_ITEM, UNLOCKED_BY_SLOTS, UNLOCKED_IN_WATER, book_index,
};
use blazerod_nbt::Compound;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_world::save::{GameType, Spawn};

use crate::game::movement::tests::{advance, arrive_as, entered, world, world_of};
use crate::game::{Game, Out};
use crate::inventory::Slot;
use crate::player::{JoinRules, Player};

fn knows(game: &Game, id: i32, name: &str) -> bool {
    let recipe = book_index(&format!("minecraft:{name}")).expect("a recipe of the book");
    game.players[&id].player.book.knows(recipe)
}

/// The names of what the player knows.
fn learned(game: &Game, id: i32) -> Vec<&'static str> {
    let book = &game.players[&id].player.book;
    let known = (0..BOOK.len()).filter(|&index| book.knows(index as u16));
    known.map(|index| BOOK[index].name).collect()
}

/// The additions to the book waiting for `id`: the number of displays of each.
fn added(game: &mut Game, id: i32) -> Vec<i32> {
    let out = game.take_out(id);
    let added = out.iter().filter_map(|out| match out {
        Out::Packet(body) => match Packet::decode(body).unwrap() {
            Packet::RecipeBookAdd(add) if !add.replace => Some(add.entries.count),
            _ => None,
        },
        _ => None,
    });
    added.collect()
}

/// Puts one of the item of `command` in the inventory slot `slot`, the only one it comes to.
fn hold(game: &mut Game, id: i32, item: &str, slot: usize) {
    game.run_console(&format!("give p{id} {item}"), false);
    let slots = &mut game
        .players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots;
    let from = slots[..36].iter().rposition(|s| *s != Slot::Empty).unwrap();
    slots.swap(from, slot);
}

/// The stack of the first slot, in each of `into`.
fn copy(game: &mut Game, id: i32, into: std::ops::Range<usize>) {
    let slots = &mut game
        .players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots;
    for slot in into {
        slots[slot] = slots[0].clone();
    }
}

fn empty(game: &mut Game, id: i32) {
    let slots = &mut game
        .players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots;
    slots.iter_mut().for_each(|slot| *slot = Slot::Empty);
}

#[test]
fn the_crafting_table_is_learned_at_the_first_tick() {
    let (mut game, id) = entered(GameType::Survival);
    assert_eq!(learned(&game, id), [""; 0]);
    advance(&mut game, &[]);
    assert_eq!(added(&mut game, id), [1]);
    assert_eq!(learned(&game, id), ["minecraft:crafting_table"]);
    advance(&mut game, &[]);
    assert_eq!(added(&mut game, id), [0; 0]);
}

/// `tick` is earned once: what is taken back does not come back by itself.
#[test]
fn what_is_taken_back_waits_for_its_item() {
    let (mut game, id) = world(GameType::Survival, &[]);
    hold(&mut game, id, "oak_log", 0);
    advance(&mut game, &[]);
    assert!(knows(&game, id, "oak_planks"));
    game.run_console("recipe take p1 *", false);
    game.take_out(id);
    advance(&mut game, &[]);
    // A count which changes brings no item, nor does an item which leaves.
    game.run_console("give p1 oak_log", false);
    advance(&mut game, &[]);
    assert_eq!(added(&mut game, id), [0; 0]);
    empty(&mut game, id);
    advance(&mut game, &[]);
    assert_eq!(added(&mut game, id), [0; 0]);
    hold(&mut game, id, "oak_log", 0);
    advance(&mut game, &[]);
    assert!(knows(&game, id, "oak_planks"));
    assert!(!knows(&game, id, "crafting_table"));
}

#[test]
fn an_item_in_any_slot_carried_unlocks_what_names_it() {
    // The first of the storage and the last, the four of the armor and the off hand.
    for slot in [0, 35, 36, 39, 40] {
        let (mut game, id) = world(GameType::Survival, &[]);
        hold(&mut game, id, "oak_log", slot);
        advance(&mut game, &[]);
        assert!(knows(&game, id, "oak_planks"), "slot {slot}");
        assert!(!knows(&game, id, "spruce_planks"));
    }
    // The result of the grid and the grid are not the inventory's.
    for slot in [41, 45] {
        let (mut game, id) = world(GameType::Survival, &[]);
        hold(&mut game, id, "oak_log", slot);
        advance(&mut game, &[]);
        assert!(!knows(&game, id, "oak_planks"), "slot {slot}");
    }
}

#[test]
fn another_item_in_the_same_slot_is_seen() {
    let (mut game, id) = world(GameType::Survival, &[]);
    hold(&mut game, id, "oak_log", 3);
    advance(&mut game, &[]);
    empty(&mut game, id);
    hold(&mut game, id, "spruce_log", 3);
    advance(&mut game, &[]);
    assert!(knows(&game, id, "spruce_planks"));
}

/// What was carried when the player left is looked at when they come back.
#[test]
fn a_saved_inventory_unlocks_at_the_first_tick() {
    let (mut game, id) = world(GameType::Survival, &[]);
    hold(&mut game, id, "oak_log", 0);
    let file = game.players[&id].player.save(1);
    let mut kept = Compound::new();
    for (name, value) in file.iter().filter(|(name, _)| *name != "recipeBook") {
        kept.insert(name.clone(), value.clone());
    }
    let file = kept;
    let spawn = Spawn::default();
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &spawn,
        random_yaw: 0.0,
    };
    let player = Player::join(Some(file), &rules, |_, _| [0.5, -60.0, 0.5]);
    let again = arrive_as(&mut game, player.unwrap(), 2);
    advance(&mut game, &[]);
    assert!(knows(&game, again, "oak_planks"));
}

/// The chest comes at the tenth slot occupied.
#[test]
fn ten_slots_occupied_unlock_the_chest() {
    let (mut game, id) = world(GameType::Survival, &[]);
    hold(&mut game, id, "dirt", 0);
    copy(&mut game, id, 1..9);
    advance(&mut game, &[]);
    assert!(!knows(&game, id, "chest"));
    copy(&mut game, id, 40..41);
    advance(&mut game, &[]);
    assert!(knows(&game, id, "chest"));
}

#[test]
fn entering_water_unlocks_the_boats() {
    let feet = [0, -60, 0];
    let water = Block::WATER.default_state();
    let flowing = water.with_property("level", "7").unwrap();
    let slab = Block::OAK_SLAB.default_state();
    let waterlogged = slab.with_property("waterlogged", "true").unwrap();
    for (state, boats) in [(water, true), (flowing, true), (waterlogged, false)] {
        let (mut game, id) = world_of(GameType::Survival, &[(feet, state)]);
        for _ in 0..70 {
            advance(&mut game, &[]);
        }
        assert_eq!(knows(&game, id, "oak_boat"), boats, "{state:?}");
        assert_eq!(knows(&game, id, "bamboo_raft"), boats, "{state:?}");
    }
}

/// Vanilla has one advancement a recipe: none is out of reach.
#[test]
fn every_recipe_of_the_book_has_something_which_unlocks_it() {
    let by_item = UNLOCKED_BY_ITEM.iter().flat_map(|row| row.1);
    let by_slots = UNLOCKED_BY_SLOTS.iter().map(|row| &row.1);
    let others = UNLOCKED_IN_WATER.iter().chain(UNLOCKED_AT_ONCE);
    let reached: BTreeSet<u16> = by_item.chain(by_slots).chain(others).copied().collect();
    assert_eq!(reached.len(), BOOK.len());
    assert!(
        UNLOCKED_BY_ITEM
            .windows(2)
            .all(|rows| rows[0].0 < rows[1].0)
    );
}
