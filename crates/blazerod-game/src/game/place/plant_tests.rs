//! What hangs, climbs and clings: kelp and the vines, lichen, veins and resin, the shelf
//! mushroom.

use blazerod_data::{Block, BlockState, Property, properties};
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::tests::{builder, click_face, give, held};
use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::FLOOR;
use crate::world_change::{UPDATE_ALL, UPDATE_KNOWN_SHAPE};

const Y: i32 = FLOOR as i32;
const UNDER: [i32; 3] = [2, Y - 1, 0];
const CELL: [i32; 3] = [2, Y, 0];
const ABOVE: [i32; 3] = [2, Y + 1, 0];

/// The six cells around `CELL`, each with the face it turns to it and the property of what
/// clings to it.
const AROUND: [([i32; 3], Direction, Property<bool>); 6] = [
    (UNDER, Direction::Up, properties::DOWN),
    (ABOVE, Direction::Down, properties::UP),
    ([2, Y, -1], Direction::South, properties::NORTH),
    ([2, Y, 1], Direction::North, properties::SOUTH),
    ([1, Y, 0], Direction::East, properties::WEST),
    ([3, Y, 0], Direction::West, properties::EAST),
];

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).unwrap()
}

fn set(game: &mut Game, at: [i32; 3], block: BlockState) {
    game.chunks.change_block(at, block, UPDATE_ALL);
}

/// A player with 20 of `item`, and stone all around `CELL`.
fn walled(item: &str) -> (Game, i32) {
    let (mut game, id) = builder(GameType::Survival, item, &[]);
    give(&mut game, id, 0, item, 20, Vec::new());
    for (at, ..) in AROUND {
        set(&mut game, at, Block::STONE.default_state());
    }
    (game, id)
}

fn faces(state: BlockState) -> Vec<bool> {
    let of = |(.., face): &(_, _, _)| state.get(*face) == Some(true);
    AROUND.iter().map(of).collect()
}

#[test]
fn what_clings_takes_each_face_in_turn_and_loses_each_with_its_hold() {
    for (item, block) in [
        ("minecraft:glow_lichen", Block::GLOW_LICHEN),
        ("minecraft:sculk_vein", Block::SCULK_VEIN),
        ("minecraft:resin_clump", Block::RESIN_CLUMP),
    ] {
        let (mut game, id) = walled(item);
        for (taken, (support, towards, _)) in AROUND.into_iter().enumerate() {
            click_face(&mut game, id, support, towards);
            assert_eq!(state(&game, CELL).block(), block, "{item}");
            let expected: Vec<bool> = (0..6).map(|face| face <= taken).collect();
            assert_eq!(faces(state(&game, CELL)), expected, "{item}");
        }
        assert_eq!(held(&game, id, 0), 14, "{item}");
        // With no face left it takes no more of itself.
        click_face(&mut game, id, UNDER, Direction::Up);
        assert_eq!(held(&game, id, 0), 14, "{item}");

        for (gone, (support, ..)) in AROUND.into_iter().enumerate() {
            set(&mut game, support, Block::AIR.default_state());
            let after = state(&game, CELL);
            if gone < 5 {
                let expected: Vec<bool> = (0..6).map(|face| face > gone).collect();
                assert_eq!(faces(after), expected, "{item}");
            } else {
                assert!(after.air(), "{item}");
            }
        }
    }
}

#[test]
fn a_source_of_water_waterlogs_what_clings_in_it() {
    for (water, logged) in [(0, true), (1, false)] {
        let (mut game, id) = walled("minecraft:glow_lichen");
        let water = Block::WATER.default_state().set(properties::LEVEL, water);
        set(&mut game, CELL, water.unwrap());
        click_face(&mut game, id, UNDER, Direction::Up);
        let placed = state(&game, CELL);
        assert_eq!(placed.block(), Block::GLOW_LICHEN);
        assert_eq!(placed.get(properties::WATERLOGGED), Some(logged));
    }
}

#[test]
fn a_shelf_mushroom_grows_out_of_each_wall_and_goes_with_it() {
    for (support, towards, _) in &AROUND[2..] {
        let (mut game, id) = builder(GameType::Survival, "minecraft:shelf_mushroom", &[]);
        set(&mut game, *support, Block::STONE.default_state());
        click_face(&mut game, id, *support, *towards);
        let placed = state(&game, CELL);
        assert_eq!(placed.block(), Block::SHELF_MUSHROOM, "{towards:?}");
        let facing = format!("{:?}", placed.get(properties::FACING).unwrap());
        assert_eq!(facing, format!("{towards:?}"));
        // Another side going leaves it.
        set(&mut game, ABOVE, Block::STONE.default_state());
        set(&mut game, ABOVE, Block::AIR.default_state());
        assert_eq!(state(&game, CELL), placed);
        set(&mut game, *support, Block::AIR.default_state());
        assert!(state(&game, CELL).air(), "{towards:?}");
    }
    // With a floor only there is nowhere to grow from.
    let (mut game, id) = builder(GameType::Survival, "minecraft:shelf_mushroom", &[]);
    click_face(&mut game, id, UNDER, Direction::Up);
    assert!(state(&game, CELL).air());
    assert_eq!(held(&game, id, 0), 3);
}

#[test]
fn a_head_laid_by_hand_has_the_age_drawn_and_a_body_goes_before_more_of_it() {
    for (item, head, body, support, towards, beyond) in [
        (
            "minecraft:twisting_vines",
            Block::TWISTING_VINES,
            Block::TWISTING_VINES_PLANT,
            UNDER,
            Direction::Up,
            ABOVE,
        ),
        (
            "minecraft:weeping_vines",
            Block::WEEPING_VINES,
            Block::WEEPING_VINES_PLANT,
            ABOVE,
            Direction::Down,
            UNDER,
        ),
        (
            "minecraft:glow_berries",
            Block::CAVE_VINES,
            Block::CAVE_VINES_PLANT,
            ABOVE,
            Direction::Down,
            UNDER,
        ),
    ] {
        let (mut game, id) = builder(GameType::Survival, item, &[]);
        set(&mut game, UNDER, Block::STONE.default_state());
        set(&mut game, ABOVE, Block::STONE.default_state());
        // Vanilla draws 10 of 25 from a new random of seed 0.
        game.loot.level = LegacyRandom::new(0);
        click_face(&mut game, id, support, towards);
        let placed = state(&game, CELL);
        assert_eq!(placed.block(), head, "{item}");
        assert_eq!(placed.get(properties::AGE), Some(10), "{item}");

        set(&mut game, CELL, Block::AIR.default_state());
        set(&mut game, beyond, head.default_state());
        click_face(&mut game, id, support, towards);
        assert_eq!(state(&game, CELL), body.default_state(), "{item}");
        set(&mut game, CELL, Block::AIR.default_state());
        set(&mut game, beyond, body.default_state());
        click_face(&mut game, id, support, towards);
        assert_eq!(state(&game, CELL), body.default_state(), "{item}");
    }
}

#[test]
fn kelp_only_goes_into_full_water() {
    // A source, a falling column, a thinner flow and no water.
    for (level, goes) in [
        (Some(0), true),
        (Some(8), true),
        (Some(1), false),
        (None, false),
    ] {
        let (mut game, id) = builder(GameType::Survival, "minecraft:kelp", &[]);
        set(&mut game, UNDER, Block::STONE.default_state());
        if let Some(level) = level {
            let water = Block::WATER.default_state().set(properties::LEVEL, level);
            set(&mut game, CELL, water.unwrap());
        }
        click_face(&mut game, id, UNDER, Direction::Up);
        let placed = state(&game, CELL).block() == Block::KELP;
        assert_eq!(placed, goes, "{level:?}");
        assert_eq!(held(&game, id, 0), if goes { 2 } else { 3 }, "{level:?}");
    }
}

/// Writes a clinging block with these faces, held or not.
fn put_clinging(game: &mut Game, block: Block, with: &[Property<bool>]) -> BlockState {
    let mut state = block.default_state();
    for &face in with {
        state = state.set(face, true).unwrap();
    }
    game.chunks.change_block(CELL, state, UPDATE_KNOWN_SHAPE);
    state
}

#[test]
fn a_click_with_no_face_left_to_take_places_and_takes_nothing() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:glow_lichen", &[]);
    set(&mut game, UNDER, Block::STONE.default_state());
    click_face(&mut game, id, UNDER, Direction::Up);
    let placed = state(&game, CELL);
    click_face(&mut game, id, UNDER, Direction::Up);
    assert_eq!(state(&game, CELL), placed);
    assert_eq!(held(&game, id, 0), 2);
}

#[test]
fn a_face_is_not_added_beside_one_which_nothing_holds() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:glow_lichen", &[]);
    set(&mut game, UNDER, Block::STONE.default_state());
    let unheld = put_clinging(&mut game, Block::GLOW_LICHEN, &[properties::UP]);
    click_face(&mut game, id, UNDER, Direction::Up);
    assert_eq!(state(&game, CELL), unheld);
    assert_eq!(held(&game, id, 0), 3);
}

#[test]
fn a_new_block_which_holds_keeps_the_face() {
    let (mut game, id) = walled("minecraft:sculk_vein");
    click_face(&mut game, id, UNDER, Direction::Up);
    let placed = state(&game, CELL);
    set(&mut game, UNDER, Block::GOLD_BLOCK.default_state());
    assert_eq!(state(&game, CELL), placed);
}

#[test]
fn one_with_no_face_goes_when_a_neighbour_changes() {
    let (mut game, _) = walled("minecraft:sculk_vein");
    put_clinging(&mut game, Block::SCULK_VEIN, &[]);
    set(&mut game, UNDER, Block::GOLD_BLOCK.default_state());
    assert!(state(&game, CELL).air());
}

#[test]
fn a_full_one_clicked_sends_its_item_beyond_and_another_block_takes_its_place() {
    let east = [3, Y, 0];
    let (mut game, id) = builder(GameType::Survival, "minecraft:glow_lichen", &[]);
    set(&mut game, [3, Y - 1, 0], Block::STONE.default_state());
    let all: Vec<Property<bool>> = AROUND.iter().map(|&(.., face)| face).collect();
    put_clinging(&mut game, Block::GLOW_LICHEN, &all);
    click_face(&mut game, id, CELL, Direction::East);
    // The new one tells the old, whose faces nothing holds but the one just looked at.
    assert_eq!(state(&game, CELL).get(properties::UP), Some(true));
    assert_eq!(state(&game, east).block(), Block::GLOW_LICHEN);

    let (mut game, id) = walled("minecraft:glow_lichen");
    click_face(&mut game, id, UNDER, Direction::Up);
    give(&mut game, id, 0, "minecraft:stone", 3, Vec::new());
    click_face(&mut game, id, CELL, Direction::Up);
    assert_eq!(state(&game, CELL).block(), Block::STONE);
}

#[test]
fn between_two_walls_a_shelf_grows_out_of_the_one_clicked() {
    let (west, east) = (AROUND[4].0, AROUND[5].0);
    for (support, towards, facing) in [
        (west, Direction::East, properties::Facing::East),
        (east, Direction::West, properties::Facing::West),
    ] {
        let (mut game, id) = builder(GameType::Survival, "minecraft:shelf_mushroom", &[]);
        set(&mut game, west, Block::STONE.default_state());
        set(&mut game, east, Block::STONE.default_state());
        click_face(&mut game, id, support, towards);
        assert_eq!(state(&game, CELL).get(properties::FACING), Some(facing));
    }
}

#[test]
fn a_body_laid_by_hand_draws_no_age() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:twisting_vines", &[]);
    set(&mut game, UNDER, Block::STONE.default_state());
    set(&mut game, ABOVE, Block::TWISTING_VINES.default_state());
    game.loot.level = LegacyRandom::new(0);
    click_face(&mut game, id, UNDER, Direction::Up);
    assert_eq!(state(&game, CELL).block(), Block::TWISTING_VINES_PLANT);
    // The next draw is still the first of the seed.
    assert_eq!(game.loot.level.next_int_bounded(25), 10);
}

#[test]
fn a_clinging_block_takes_the_face_looked_at_whatever_the_order_of_the_sides() {
    let (mut game, id) = walled("minecraft:glow_lichen");
    for (taken, (support, towards, _)) in AROUND.into_iter().enumerate().rev() {
        click_face(&mut game, id, support, towards);
        let expected: Vec<bool> = (0..6).map(|face| face >= taken).collect();
        assert_eq!(faces(state(&game, CELL)), expected);
    }
}

#[test]
fn a_shelf_mushroom_asks_for_a_sturdy_wall() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:shelf_mushroom", &[]);
    let east = AROUND[5].0;
    set(&mut game, east, Block::OAK_LEAVES.default_state());
    click_face(&mut game, id, east, Direction::West);
    assert!(state(&game, CELL).air());
}

#[test]
fn a_face_asks_the_side_of_its_new_neighbour_which_looks_back() {
    let east = AROUND[5].0;
    // Stairs whose full side is towards the lichen, then away from it.
    for (faced, kept) in [
        (properties::Facing::West, true),
        (properties::Facing::East, false),
    ] {
        let (mut game, id) = walled("minecraft:glow_lichen");
        click_face(&mut game, id, UNDER, Direction::Up);
        click_face(&mut game, id, east, Direction::West);
        let stairs = Block::OAK_STAIRS.default_state();
        set(
            &mut game,
            east,
            stairs.set(properties::FACING, faced).unwrap(),
        );
        let placed = state(&game, CELL);
        assert_eq!(placed.get(properties::EAST), Some(kept), "{faced:?}");
    }
}
