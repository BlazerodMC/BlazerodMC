//! What a player learns by playing, as long as there are no advancements.

use std::collections::BTreeSet;

use blazerod_data::recipes::{
    BOOK, UNLOCKED_AT_ONCE, UNLOCKED_BY_ITEM, UNLOCKED_BY_SLOTS, UNLOCKED_IN_WATER, book_index,
};
use blazerod_data::{Block, Item};
use blazerod_nbt::Compound;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_world::save::{GameType, Spawn};

use crate::game::movement::tests::{advance, arrive_as, entered, world, world_of};
use crate::game::window::tests::{use_block, window};
use crate::game::{Game, Input, Out};
use crate::inventory::{Slot, Stack};
use crate::player::{JoinRules, Player};
use crate::world_change::UPDATE_ALL;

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

/// An advancement is earned once: what is taken back does not come back, whatever is carried
/// again, after a join neither.
#[test]
fn what_is_taken_back_is_not_learned_again() {
    let (mut game, id) = world(GameType::Survival, &[]);
    hold(&mut game, id, "oak_log", 0);
    advance(&mut game, &[]);
    assert!(knows(&game, id, "oak_planks"));
    game.run_console("recipe take p1 *", false);
    game.take_out(id);
    empty(&mut game, id);
    advance(&mut game, &[]);
    hold(&mut game, id, "oak_log", 0);
    advance(&mut game, &[]);
    assert_eq!(added(&mut game, id), [0; 0]);
    assert!(!knows(&game, id, "oak_planks"));
    assert!(!knows(&game, id, "crafting_table"));
    let player = Player::clone(&game.players[&id].player);
    let again = arrive_as(&mut game, player, 2);
    advance(&mut game, &[]);
    assert_eq!(learned(&game, again), [""; 0]);
    // What has not been earned yet still is.
    game.run_console("give p2 spruce_log", false);
    advance(&mut game, &[]);
    assert!(knows(&game, again, "spruce_planks"));
}

/// `recipe_unlocked`: a recipe given earns its advancement as one found does.
#[test]
fn a_recipe_given_and_taken_back_does_not_come_with_its_item() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.run_console("recipe give p1 oak_planks", false);
    game.run_console("recipe take p1 oak_planks", false);
    game.take_out(id);
    hold(&mut game, id, "oak_log", 0);
    advance(&mut game, &[]);
    assert!(!knows(&game, id, "oak_planks"));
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

/// A survival player who holds `stacks` (commands of `give`) and knows `recipe`.
fn knowing(recipe: &str, stacks: &[&str]) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    for stack in stacks {
        game.run_console(&format!("give p1 {stack}"), false);
    }
    game.run_console(&format!("recipe give p1 {recipe}"), false);
    advance(&mut game, &[]);
    game.take_out(id);
    (game, id)
}

fn display(name: &str) -> i32 {
    let index = book_index(&format!("minecraft:{name}")).unwrap();
    BOOK[usize::from(index)].first_display.into()
}

fn clicked(game: &mut Game, id: i32, container: i32, name: &str, most: bool) {
    let input = Input::PlaceRecipe {
        container,
        display: display(name),
        most,
    };
    game.input(id, input).unwrap();
}

/// The number of items in the grid of the inventory.
fn laid(game: &Game, id: i32) -> i32 {
    let slots = game.players[&id].player.inventory().slots;
    let held = slots[42..46].iter().map(|slot| match slot {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    });
    held.sum()
}

/// What the client is sent: a ghost recipe with its window and display, or slots.
fn answered(game: &mut Game, id: i32) -> Vec<String> {
    advance(game, &[]);
    let out = game.take_out(id);
    let named = out.iter().filter_map(|out| match out {
        Out::Packet(body) => match Packet::decode(body).unwrap() {
            Packet::PlaceGhostRecipe(ghost) => Some(format!(
                "ghost {} {:?}",
                ghost.container_id.0, ghost.display.0
            )),
            Packet::ContainerSetContent(_) => Some("content".to_owned()),
            Packet::ContainerSetSlot(p) => Some(format!("slot {}", p.slot)),
            _ => None,
        },
        _ => None,
    });
    named.collect()
}

#[test]
fn a_click_on_a_recipe_fills_the_grid_and_the_client_is_told() {
    let (mut game, id) = knowing("oak_planks", &["oak_log 3"]);
    clicked(&mut game, id, 0, "oak_planks", false);
    assert_eq!(laid(&game, id), 1);
    // The result, the cell of the grid and the logs left.
    assert_eq!(answered(&mut game, id), ["slot 0", "slot 1", "slot 36"]);
    clicked(&mut game, id, 0, "oak_planks", true);
    assert_eq!(laid(&game, id), 3);
}

#[test]
fn a_recipe_with_things_missing_is_shown_as_a_ghost() {
    let (mut game, id) = knowing("crafting_table", &["oak_planks 3"]);
    clicked(&mut game, id, 0, "crafting_table", false);
    assert_eq!(laid(&game, id), 0);
    let recipe = &BOOK[usize::from(book_index("minecraft:crafting_table").unwrap())];
    let shown = &recipe.displays[0][..usize::from(recipe.shown[0])];
    let ghost = format!("ghost 0 {shown:?}");
    // The grid was empty: no slot changed.
    assert_eq!(answered(&mut game, id), [ghost]);
}

#[test]
fn a_click_which_may_not_place_changes_nothing() {
    type Spoil = fn(&mut Game, i32);
    let spoils: [(&str, Spoil, i32, &str); 5] = [
        ("another window", |_, _| {}, 1, "oak_planks"),
        (
            "a recipe taken away meanwhile",
            |game, _| {
                game.run_console("recipe take p1 oak_planks", false);
            },
            0,
            "oak_planks",
        ),
        (
            "a spectator",
            |game, id| {
                game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
            },
            0,
            "oak_planks",
        ),
        (
            "the dead",
            |game, id| game.players.get_mut(&id).unwrap().player.health = 0.0,
            0,
            "oak_planks",
        ),
        ("a furnace recipe", |_, _| {}, 0, "charcoal"),
    ];
    for (why, spoil, container, name) in spoils {
        let (mut game, id) = knowing("oak_planks", &["oak_log 3"]);
        game.run_console("recipe give p1 charcoal", false);
        spoil(&mut game, id);
        clicked(&mut game, id, container, name, false);
        assert_eq!(laid(&game, id), 0, "{why}");
    }
    // A display of no recipe.
    let (mut game, id) = knowing("oak_planks", &["oak_log 3"]);
    for display in [-1, i32::MAX] {
        let input = Input::PlaceRecipe {
            container: 0,
            display,
            most: false,
        };
        game.input(id, input).unwrap();
    }
    assert_eq!(laid(&game, id), 0);
}

#[test]
fn a_crafting_table_has_the_larger_grid() {
    let (mut game, id) = knowing("oak_door", &["oak_planks 6"]);
    clicked(&mut game, id, 0, "oak_door", false);
    assert_eq!(laid(&game, id), 0);
    let at = [1, -60, 0];
    let table = Block::CRAFTING_TABLE.default_state();
    assert!(game.chunks.change_block(at, table, UPDATE_ALL));
    use_block(&mut game, id, at, false);
    let container = window(&game, id);
    assert_ne!(container, 0);
    clicked(&mut game, id, container, "oak_door", false);
    let slots = game.players[&id].player.inventory().slots;
    let filled: Vec<usize> = (47..56)
        .filter(|&slot| slots[slot] != Slot::Empty)
        .collect();
    assert_eq!(filled, [47, 48, 50, 51, 53, 54]);
}

#[test]
fn what_creative_cannot_keep_is_thrown() {
    let (mut game, id) = knowing("oak_planks", &["oak_log 2304"]);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.game_mode = GameType::Creative;
    let slots = &mut player.inventory_mut().slots;
    slots[42] = Slot::Stack(Stack::plain(Item::DIRT, 5));
    clicked(&mut game, id, 0, "oak_planks", false);
    let thrown: Vec<i32> = game.items().iter().map(|item| item.stack.count).collect();
    assert_eq!(thrown, [5]);
}
