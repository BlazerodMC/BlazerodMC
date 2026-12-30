use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::world;
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;
const AT: [i32; 3] = [2, Y + 1, 0];
const EAST: [i32; 3] = [3, Y + 1, 0];
/// West of the dropper: where a signal reaches it from.
const WEST: [i32; 3] = [1, Y + 1, 0];

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn put(game: &mut Game, pos: [i32; 3], block: Block) {
    set(game, pos, block.default_state());
}

fn facing(block: Block, towards: &str) -> BlockState {
    let state = block.default_state();
    state.with_property("facing", towards).expect("facing")
}

fn fill(game: &mut Game, pos: [i32; 3], slot: usize, item: Item, count: i32) {
    let mut slots = game.chunks.container(pos).expect("container").to_vec();
    slots[slot] = Slot::Stack(Stack::plain(item, count));
    game.chunks.set_container(pos, &slots);
}

fn holds(game: &mut Game, pos: [i32; 3]) -> Vec<(usize, Item, i32)> {
    let slots = game.chunks.container(pos).expect("container");
    let held = slots
        .iter()
        .enumerate()
        .filter_map(|(at, slot)| match slot {
            Slot::Stack(stack) => Some((at, stack.kind.item, stack.count)),
            _ => None,
        });
    held.collect()
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

fn triggered(game: &Game, pos: [i32; 3]) -> Option<bool> {
    let [x, y, z] = pos;
    let state = game.chunks.block_state(x, y, z).expect("loaded");
    state.get(properties::TRIGGERED)
}

/// A dropper facing east with 3 stone in its slot 4.
fn dropper(towards: &str) -> Game {
    let mut game = world(GameType::Spectator, &[]).0;
    set(&mut game, AT, facing(Block::DROPPER, towards));
    fill(&mut game, AT, 4, Item::STONE, 3);
    game
}

#[test]
fn a_signal_makes_one_item_drop_four_ticks_later_and_once() {
    let mut game = dropper("east");
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    assert_eq!(triggered(&game, AT), Some(true));
    ticks(&mut game, 3);
    assert_eq!(game.items().iter().count(), 0);
    ticks(&mut game, 1);
    assert_eq!(game.items().iter().count(), 1);
    let item = game.items().iter().next().expect("item");
    assert_eq!(item.stack.count, 1);
    assert!(item.body.velocity[0] > 0.05, "{:?}", item.body.velocity);
    let [x, y, z] = item.body.position;
    assert!(x > 3.0 && x < 3.8 && (y - f64::from(Y + 1)).abs() < 0.6 && (z - 0.5).abs() < 0.4);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 2)]);
    ticks(&mut game, 20);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 2)]);
    put(&mut game, WEST, Block::AIR);
    assert_eq!(triggered(&game, AT), Some(false));
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 1)]);
}

#[test]
fn a_signal_to_the_cell_above_counts_at_the_next_update() {
    let mut game = dropper("east");
    put(&mut game, [2, Y + 3, 0], Block::REDSTONE_BLOCK);
    assert_eq!(triggered(&game, AT), Some(false));
    // Any update of the dropper finds it.
    put(&mut game, WEST, Block::STONE);
    assert_eq!(triggered(&game, AT), Some(true));
}

#[test]
fn a_dropper_feeds_the_container_it_faces_and_keeps_what_does_not_fit() {
    for (slots, left) in [(Item::DIRT, 3), (Item::STONE, 2)] {
        let mut game = dropper("east");
        put(&mut game, EAST, Block::BARREL);
        for slot in 0..27 {
            let count = if slot == 0 && slots == Item::STONE {
                1
            } else {
                64
            };
            fill(&mut game, EAST, slot, slots, count);
        }
        put(&mut game, WEST, Block::REDSTONE_BLOCK);
        ticks(&mut game, 4);
        assert_eq!(holds(&mut game, AT), [(4, Item::STONE, left)]);
        assert_eq!(game.items().iter().count(), 0);
    }
}

#[test]
fn a_hopper_fed_by_a_dropper_waits_eight_ticks() {
    let mut game = dropper("east");
    set(&mut game, EAST, facing(Block::HOPPER, "down"));
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    assert_eq!(holds(&mut game, EAST), [(0, Item::STONE, 1)]);
    // Given 8 before the hoppers' turn of the same tick, which takes one off.
    assert_eq!(game.chunks.hopper(EAST).expect("held").cooldown, 7);
}

#[test]
fn a_dropper_does_not_fill_the_result_of_a_furnace() {
    let mut game = dropper("up");
    let above = [2, Y + 2, 0];
    put(&mut game, above, Block::FURNACE);
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 4);
    // From below: the result and the fuel, and stone is neither.
    assert_eq!(holds(&mut game, above), []);
    assert_eq!(holds(&mut game, AT), [(4, Item::STONE, 3)]);
}

#[test]
fn every_slot_which_holds_something_is_drawn_and_an_empty_dropper_does_nothing() {
    let mut game = dropper("east");
    fill(&mut game, AT, 0, Item::DIRT, 40);
    fill(&mut game, AT, 4, Item::STONE, 40);
    for _ in 0..30 {
        put(&mut game, WEST, Block::REDSTONE_BLOCK);
        ticks(&mut game, 4);
        put(&mut game, WEST, Block::AIR);
    }
    let held = holds(&mut game, AT);
    assert!(held[0].2 < 40 && held[1].2 < 40, "{held:?}");
    assert_eq!(held[0].2 + held[1].2, 50);
    let mut game = world(GameType::Spectator, &[]).0;
    set(&mut game, AT, facing(Block::DROPPER, "east"));
    put(&mut game, WEST, Block::REDSTONE_BLOCK);
    ticks(&mut game, 5);
    assert_eq!(game.items().iter().count(), 0);
}
