//! Scaffolding: where one goes when it is put against more, how far it reaches and falls.

use blazerod_data::{Block, BlockState, Item, properties};
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::save::GameType;

use super::tests::{builder, click_face, give, held};
use crate::collision::BlockView;
use crate::game::movement::tests::FLOOR;
use crate::game::{Game, SHIFT};
use crate::world_change::UPDATE_ALL;

const Y: i32 = FLOOR as i32;
const UNDER: [i32; 3] = [2, Y - 1, 2];
const FOOT: [i32; 3] = [2, Y, 2];

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).unwrap()
}

fn set(game: &mut Game, at: [i32; 3], block: BlockState) {
    game.chunks.change_block(at, block, UPDATE_ALL);
}

fn run(game: &mut Game, ticks: usize) {
    for _ in 0..ticks {
        game.tick();
    }
}

/// The block, its distance and whether it is a `bottom` one.
fn scaffold(game: &Game, at: [i32; 3]) -> (Block, Option<u8>, Option<bool>) {
    let state = state(game, at);
    let distance = state.get(properties::DISTANCE);
    (state.block(), distance, state.get(properties::BOTTOM))
}

fn holds(distance: u8, bottom: bool) -> (Block, Option<u8>, Option<bool>) {
    (Block::SCAFFOLDING, Some(distance), Some(bottom))
}

/// A player with scaffolding, and a column of two on the floor.
fn column() -> (Game, i32) {
    let (mut game, id) = builder(GameType::Survival, "minecraft:scaffolding", &[]);
    give(&mut game, id, 0, "minecraft:scaffolding", 20, Vec::new());
    click_face(&mut game, id, UNDER, Direction::Up);
    // Against its side, the next one goes on top.
    click_face(&mut game, id, FOOT, Direction::West);
    run(&mut game, 2);
    (game, id)
}

fn turn(game: &mut Game, id: i32, yaw: f32) {
    game.players.get_mut(&id).unwrap().player.yaw = yaw;
}

#[test]
fn a_click_on_the_side_builds_the_column_up_from_anywhere_along_it() {
    let (mut game, id) = column();
    assert_eq!(scaffold(&game, FOOT), holds(0, false));
    assert_eq!(scaffold(&game, [2, Y + 1, 2]), holds(0, false));
    click_face(&mut game, id, FOOT, Direction::North);
    assert_eq!(scaffold(&game, [2, Y + 2, 2]), holds(0, false));
    assert_eq!(held(&game, id, 0), 17);
}

#[test]
fn a_click_on_top_goes_ahead_and_sneaking_goes_out_of_the_face() {
    for (yaw, [dx, dz]) in [
        (0.0, [0, 1]),
        (90.0, [-1, 0]),
        (180.0, [0, -1]),
        (-90.0, [1, 0]),
    ] {
        let (mut game, id) = column();
        turn(&mut game, id, yaw);
        click_face(&mut game, id, [2, Y + 1, 2], Direction::Up);
        let at = [2 + dx, Y + 1, 2 + dz];
        assert_eq!(scaffold(&game, at), holds(1, true), "{yaw}");
    }
    let (mut game, id) = column();
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.data.set_flag(SHIFT, true);
    click_face(&mut game, id, FOOT, Direction::East);
    // Over the floor, it holds by itself.
    assert_eq!(scaffold(&game, [3, Y, 2]), holds(0, false));
}

#[test]
fn it_reaches_six_across_and_the_seventh_falls_and_stands() {
    let (mut game, id) = column();
    turn(&mut game, id, -90.0);
    for step in 1..=6 {
        click_face(&mut game, id, [2, Y + 1, 2], Direction::Up);
        run(&mut game, 2);
        assert_eq!(
            scaffold(&game, [2 + step, Y + 1, 2]),
            holds(step as u8, true)
        );
    }
    click_face(&mut game, id, [2, Y + 1, 2], Direction::Up);
    let last = [9, Y + 1, 2];
    assert_eq!(state(&game, last).block(), Block::SCAFFOLDING);
    run(&mut game, 30);
    assert!(state(&game, last).air());
    assert_eq!(scaffold(&game, [9, Y, 2]), holds(0, false));
    // Past seven steps nothing is looked at.
    let count = held(&game, id, 0);
    set(&mut game, [9, Y + 1, 2], Block::SCAFFOLDING.default_state());
    click_face(&mut game, id, [2, Y + 1, 2], Direction::Up);
    assert_eq!(held(&game, id, 0), count);
    assert!(state(&game, [10, Y + 1, 2]).air());
}

#[test]
fn what_loses_its_support_breaks() {
    let (mut game, id) = column();
    turn(&mut game, id, -90.0);
    click_face(&mut game, id, [2, Y + 1, 2], Direction::Up);
    run(&mut game, 2);
    set(&mut game, FOOT, Block::AIR.default_state());
    run(&mut game, 30);
    for at in [[2, Y + 1, 2], [3, Y + 1, 2]] {
        assert!(state(&game, at).air(), "{at:?}");
    }
}

#[test]
fn none_is_put_where_nothing_holds_it() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:scaffolding", &[]);
    let wall = [2, Y + 3, 2];
    set(&mut game, wall, Block::STONE.default_state());
    click_face(&mut game, id, wall, Direction::West);
    assert!(state(&game, [1, Y + 3, 2]).air());
    assert_eq!(held(&game, id, 0), 3);
}

#[test]
fn it_takes_the_water_of_a_source_as_it_is_placed_or_as_it_lands() {
    let water = Block::WATER.default_state();
    let (mut game, id) = builder(GameType::Survival, "minecraft:scaffolding", &[]);
    set(&mut game, FOOT, water);
    click_face(&mut game, id, UNDER, Direction::Up);
    let wet = state(&game, FOOT).get(properties::WATERLOGGED);
    assert_eq!(wet, Some(true));

    let (mut game, _) = builder(GameType::Survival, "minecraft:scaffolding", &[]);
    set(&mut game, FOOT, water);
    // Put in the air without being held, far from the water below.
    set(&mut game, [2, Y + 3, 2], Block::SCAFFOLDING.default_state());
    run(&mut game, 30);
    assert!(state(&game, [2, Y + 3, 2]).air());
    let landed = state(&game, FOOT);
    assert_eq!(landed.block(), Block::SCAFFOLDING);
    assert_eq!(landed.get(properties::WATERLOGGED), Some(true));
}

#[test]
fn what_lands_where_nothing_holds_it_is_an_item() {
    let (mut game, _) = builder(GameType::Survival, "minecraft:scaffolding", &[]);
    set(&mut game, FOOT, Block::OAK_FENCE.default_state());
    set(&mut game, [2, Y + 3, 2], Block::SCAFFOLDING.default_state());
    // Before the item may be picked up.
    run(&mut game, 18);
    assert!(state(&game, [2, Y + 1, 2]).air());
    assert!(state(&game, [2, Y + 3, 2]).air());
    assert_eq!(dropped(&game), 1);
}

#[test]
fn a_column_climbs_past_the_seven_steps_counted_across() {
    let (mut game, id) = column();
    for _ in 0..8 {
        click_face(&mut game, id, FOOT, Direction::West);
        run(&mut game, 2);
    }
    assert_eq!(scaffold(&game, [2, Y + 9, 2]), holds(0, false));
}

#[test]
fn another_block_used_on_scaffolding_goes_beside_it() {
    let (mut game, id) = column();
    give(&mut game, id, 0, "minecraft:stone", 1, Vec::new());
    click_face(&mut game, id, FOOT, Direction::West);
    assert_eq!(state(&game, FOOT).block(), Block::SCAFFOLDING);
    assert_eq!(state(&game, [1, Y, 2]).block(), Block::STONE);
}

#[test]
fn what_falls_leaves_its_water_behind() {
    let (mut game, _) = builder(GameType::Survival, "minecraft:scaffolding", &[]);
    let high = [2, Y + 3, 2];
    let wet = Block::SCAFFOLDING.default_state();
    let wet = wet.set(properties::WATERLOGGED, true).unwrap();
    set(&mut game, high, wet);
    run(&mut game, 2);
    assert_eq!(state(&game, high), water(0));
    // Before what it pours reaches the floor.
    run(&mut game, 14);
    let landed = state(&game, FOOT);
    assert_eq!(landed.block(), Block::SCAFFOLDING);
    assert_eq!(landed.get(properties::WATERLOGGED), Some(false));
}

/// The water of the cell at `level`: a source, flowing (1) or falling (8).
fn water(level: u8) -> BlockState {
    let water = Block::WATER.default_state();
    water.set(properties::LEVEL, level).unwrap()
}

#[test]
fn only_a_source_is_kept_by_scaffolding_placed_in_water() {
    for (level, wet) in [(0, true), (1, false), (8, false)] {
        let (mut game, id) = builder(GameType::Survival, "minecraft:scaffolding", &[]);
        set(&mut game, FOOT, water(level));
        click_face(&mut game, id, UNDER, Direction::Up);
        let now = state(&game, FOOT);
        assert_eq!(now.block(), Block::SCAFFOLDING, "{level}");
        assert_eq!(now.get(properties::WATERLOGGED), Some(wet), "{level}");
    }
}

#[test]
fn scaffolding_which_lands_in_water_that_flows_or_falls_stays_dry() {
    let beside = [2, Y, 1];
    // A source on the floor flows to the foot; one over a stone beside pours down on it.
    for (source, stone, level) in [(beside, None, 1), ([3, Y + 1, 2], Some([3, Y, 2]), 8)] {
        let (mut game, _) = builder(GameType::Survival, "minecraft:scaffolding", &[]);
        if let Some(stone) = stone {
            set(&mut game, stone, Block::STONE.default_state());
        }
        set(&mut game, source, water(0));
        run(&mut game, 20);
        assert_eq!(state(&game, FOOT), water(level));
        set(&mut game, [2, Y + 3, 2], Block::SCAFFOLDING.default_state());
        run(&mut game, 30);
        let landed = state(&game, FOOT);
        assert_eq!(landed.block(), Block::SCAFFOLDING, "{level}");
        assert_eq!(landed.get(properties::WATERLOGGED), Some(false), "{level}");
    }
}

/// How many scaffolding lie around as items.
fn dropped(game: &Game) -> i32 {
    let items = game.items();
    let stacks = items.iter().map(|item| &item.stack);
    let ours = stacks.filter(|stack| stack.kind.item == Item::SCAFFOLDING);
    ours.map(|stack| stack.count).sum()
}

#[test]
fn a_tower_and_platform_which_lose_their_foot_leave_one_item_for_each() {
    let (mut game, id) = column();
    turn(&mut game, id, -90.0);
    for _ in 0..3 {
        click_face(&mut game, id, [2, Y + 1, 2], Direction::Up);
        run(&mut game, 2);
    }
    assert_eq!(dropped(&game), 0);
    set(&mut game, FOOT, Block::AIR.default_state());
    // Before anything may be picked up.
    run(&mut game, 8);
    for at in [[2, Y + 1, 2], [3, Y + 1, 2], [4, Y + 1, 2], [5, Y + 1, 2]] {
        assert!(state(&game, at).air(), "{at:?}");
    }
    assert_eq!(dropped(&game), 4);
}
