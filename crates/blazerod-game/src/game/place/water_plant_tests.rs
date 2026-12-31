//! What is laid on water or grows from it: lily pads and frogspawn, big dripleaf and the pale
//! moss carpet.

use blazerod_data::{Block, BlockState, Item, Property, properties, properties::Side};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::tests::{builder, click_face, give, held};
use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, packets};
use crate::game::{Game, Input};
use crate::inventory::OFFHAND;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE};

const Y: i32 = FLOOR as i32;
const UNDER: [i32; 3] = [2, Y - 1, 0];
const CELL: [i32; 3] = [2, Y, 0];
const ABOVE: [i32; 3] = [2, Y + 1, 0];

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).unwrap()
}

fn set(game: &mut Game, at: [i32; 3], block: BlockState) {
    game.chunks.change_block(at, block, UPDATE_ALL);
}

fn water(level: u8) -> BlockState {
    let water = Block::WATER.default_state();
    water.set(properties::LEVEL, level).unwrap()
}

/// Uses what the hand holds while looking at `point`.
fn aim(game: &mut Game, id: i32, point: [f64; 3], offhand: bool) {
    let [x, y, z] = game.players[&id].player.position;
    let [dx, dy, dz] = [point[0] - x, point[1] - (y + 1.62), point[2] - z];
    let yaw = (-dx).atan2(dz).to_degrees() as f32;
    let pitch = -dy.atan2(dx.hypot(dz)).to_degrees() as f32;
    let used = Input::UseItem {
        offhand,
        sequence: 1,
        rotation: [yaw, pitch],
    };
    game.input(id, used).unwrap();
}

/// The top of the water in the floor under `CELL`.
const SURFACE: [f64; 3] = [2.5, FLOOR - 0.2, 0.5];

#[test]
fn a_use_aimed_at_a_source_lays_it_on_the_water() {
    for (item, block) in [
        (Item::LILY_PAD, Block::LILY_PAD),
        (Item::FROGSPAWN, Block::FROGSPAWN),
    ] {
        for (offhand, slot) in [(false, 0), (true, OFFHAND)] {
            let (mut game, id) = builder(GameType::Survival, "minecraft:air", &[]);
            give(&mut game, id, slot as i8, item.name(), 3, Vec::new());
            set(&mut game, UNDER, water(0));
            aim(&mut game, id, SURFACE, offhand);
            assert_eq!(state(&game, CELL).block(), block, "{offhand}");
            assert_eq!(held(&game, id, slot), 2);
        }
        // Flowing water is looked through, to a floor which holds neither.
        let (mut game, id) = builder(GameType::Survival, item.name(), &[]);
        set(&mut game, UNDER, water(1));
        aim(&mut game, id, SURFACE, false);
        assert!(state(&game, CELL).air());
        assert_eq!(held(&game, id, 0), 3);
    }
}

#[test]
fn a_click_on_a_block_passes_them_by() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:lily_pad", &[]);
    // Ice holds a lily pad.
    set(&mut game, UNDER, Block::ICE.default_state());
    click_face(&mut game, id, UNDER, Direction::Up);
    assert!(state(&game, CELL).air());
    assert_eq!(held(&game, id, 0), 3);
    aim(&mut game, id, [2.5, FLOOR, 0.5], false);
    assert_eq!(state(&game, CELL).block(), Block::LILY_PAD);
}

#[test]
fn water_out_of_reach_takes_none_and_creative_reaches_further() {
    // From the eyes, the surface is 4.7 blocks away.
    let far = [4, Y - 1, 0];
    let at = [4.9, FLOOR - 0.12, 0.5];
    for (mode, placed) in [(GameType::Survival, false), (GameType::Creative, true)] {
        let (mut game, id) = builder(mode, "minecraft:lily_pad", &[]);
        set(&mut game, far, water(0));
        aim(&mut game, id, at, false);
        let block = state(&game, [4, Y, 0]).block();
        assert_eq!(block == Block::LILY_PAD, placed, "{mode:?}");
    }
}

#[test]
fn water_at_the_top_of_the_world_says_so() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:lily_pad", &[]);
    let top = [2, 319, 0];
    set(&mut game, top, water(0));
    game.players.get_mut(&id).unwrap().place([0.5, 319.0, 0.5]);
    game.take_out(id);
    aim(&mut game, id, [2.5, 319.8, 0.5], false);
    let told = |packet: &Clientbound| matches!(packet, Clientbound::SystemChat(_));
    assert!(packets(&mut game, id).iter().any(told));
    assert_eq!(held(&game, id, 0), 3);
}

#[test]
fn a_dripleaf_under_another_becomes_its_stem_and_both_go_with_the_soil() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:big_dripleaf", &[]);
    set(&mut game, UNDER, Block::CLAY.default_state());
    click_face(&mut game, id, UNDER, Direction::Up);
    let first = state(&game, CELL);
    assert_eq!(first.block(), Block::BIG_DRIPLEAF);
    // The next one looks as it does, wherever the player looks.
    game.players.get_mut(&id).unwrap().player.yaw = 90.0;
    click_face(&mut game, id, CELL, Direction::Up);
    let [stem, leaf] = [state(&game, CELL), state(&game, ABOVE)];
    assert_eq!(stem.block(), Block::BIG_DRIPLEAF_STEM);
    assert_eq!(leaf.block(), Block::BIG_DRIPLEAF);
    let facing = first.get(properties::FACING);
    assert_eq!(leaf.get(properties::FACING), facing);
    assert_eq!(stem.get(properties::FACING), facing);

    set(&mut game, UNDER, Block::AIR.default_state());
    for _ in 0..4 {
        game.tick();
    }
    assert!(state(&game, CELL).air());
    assert!(state(&game, ABOVE).air());
}

#[test]
fn a_stem_which_loses_its_leaf_goes_and_water_stays_in_it() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:big_dripleaf", &[]);
    set(&mut game, UNDER, Block::CLAY.default_state());
    set(&mut game, CELL, water(0));
    click_face(&mut game, id, UNDER, Direction::Up);
    click_face(&mut game, id, CELL, Direction::Up);
    let stem = state(&game, CELL);
    assert_eq!(stem.block(), Block::BIG_DRIPLEAF_STEM);
    assert_eq!(stem.get(properties::WATERLOGGED), Some(true));
    assert_eq!(
        state(&game, ABOVE).get(properties::WATERLOGGED),
        Some(false)
    );
    set(&mut game, ABOVE, Block::AIR.default_state());
    for _ in 0..3 {
        game.tick();
    }
    assert_ne!(state(&game, CELL).block(), Block::BIG_DRIPLEAF_STEM);

    // Stone holds none.
    let (mut game, id) = builder(GameType::Survival, "minecraft:big_dripleaf", &[]);
    set(&mut game, UNDER, Block::STONE.default_state());
    click_face(&mut game, id, UNDER, Direction::Up);
    assert!(state(&game, CELL).air());
}

const WALLS: [([i32; 2], Property<Side>); 4] = [
    ([0, -1], properties::NORTH_SIDE),
    ([1, 0], properties::EAST_SIDE),
    ([0, 1], properties::SOUTH_SIDE),
    ([-1, 0], properties::WEST_SIDE),
];

#[test]
fn a_moss_carpet_climbs_its_walls_and_may_grow_a_second_layer() {
    // Vanilla draws one boolean a wall from a new random of the seed.
    for seed in [0, 1, 2, 3, 4, 5, 6, 7] {
        let (mut game, id) = builder(GameType::Survival, "minecraft:pale_moss_carpet", &[]);
        set(&mut game, UNDER, Block::STONE.default_state());
        for ([x, z], _) in WALLS {
            for y in [Y, Y + 1] {
                set(&mut game, [2 + x, y, z], Block::STONE.default_state());
            }
        }
        game.loot.level = LegacyRandom::new(seed);
        let mut drawn = LegacyRandom::new(seed);
        let kept: Vec<bool> = WALLS.iter().map(|_| drawn.next_bool()).collect();
        click_face(&mut game, id, UNDER, Direction::Up);
        let [low, top] = [state(&game, CELL), state(&game, ABOVE)];
        assert_eq!(low.get(properties::BOTTOM), Some(true));
        for ((_, side), &kept) in WALLS.iter().zip(&kept) {
            let expected = if kept { Side::Tall } else { Side::Low };
            assert_eq!(low.get(*side), Some(expected), "{seed}");
            if top.block() == Block::PALE_MOSS_CARPET {
                let expected = if kept { Side::Low } else { Side::None };
                assert_eq!(top.get(*side), Some(expected), "{seed}");
            }
        }
        let grew = top.block() == Block::PALE_MOSS_CARPET;
        assert_eq!(grew, kept.contains(&true), "{seed}");
        if grew {
            assert_eq!(top.get(properties::BOTTOM), Some(false));
        }
    }
}

#[test]
fn a_moss_carpet_loses_its_sides_with_their_walls_and_goes_with_its_floor() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:pale_moss_carpet", &[]);
    set(&mut game, UNDER, Block::STONE.default_state());
    // Something above keeps the second layer out.
    set(&mut game, ABOVE, Block::STONE.default_state());
    for ([x, z], _) in WALLS {
        set(&mut game, [2 + x, Y, z], Block::STONE.default_state());
    }
    click_face(&mut game, id, UNDER, Direction::Up);
    assert_eq!(state(&game, ABOVE).block(), Block::STONE);
    for (gone, ([x, z], _)) in WALLS.into_iter().enumerate() {
        set(&mut game, [2 + x, Y, z], Block::AIR.default_state());
        let carpet = state(&game, CELL);
        for (at, (_, side)) in WALLS.iter().enumerate() {
            let expected = if at <= gone { Side::None } else { Side::Low };
            assert_eq!(carpet.get(*side), Some(expected));
        }
    }
    // The base needs no wall.
    assert_eq!(state(&game, CELL).block(), Block::PALE_MOSS_CARPET);
    set(&mut game, UNDER, Block::AIR.default_state());
    assert!(state(&game, CELL).air());
}

#[test]
fn a_layer_without_a_base_goes_with_its_last_side() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:pale_moss_carpet", &[]);
    set(&mut game, UNDER, Block::STONE.default_state());
    let east = [3, Y + 1, 0];
    set(&mut game, [3, Y, 0], Block::STONE.default_state());
    set(&mut game, east, Block::STONE.default_state());
    // The first boolean of seed 0 keeps the only side.
    assert!(LegacyRandom::new(0).next_bool());
    game.loot.level = LegacyRandom::new(0);
    click_face(&mut game, id, UNDER, Direction::Up);
    if state(&game, ABOVE).air() {
        panic!("no second layer");
    }
    set(&mut game, east, Block::AIR.default_state());
    assert!(state(&game, ABOVE).air());
    assert_eq!(
        state(&game, CELL).get(properties::EAST_SIDE),
        Some(Side::Low)
    );
}

#[test]
fn bone_meal_grows_a_dripleaf_by_one_from_any_of_its_blocks() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:big_dripleaf", &[]);
    set(&mut game, UNDER, Block::CLAY.default_state());
    set(&mut game, CELL, water(0));
    game.players.get_mut(&id).unwrap().player.yaw = 90.0;
    click_face(&mut game, id, UNDER, Direction::Up);
    let facing = state(&game, CELL).get(properties::FACING);
    give(&mut game, id, 0, "minecraft:bone_meal", 9, Vec::new());
    let top = [2, Y + 2, 0];
    // From the leaf, then from the lowest stem.
    for (clicked, head) in [(CELL, ABOVE), (CELL, top)] {
        click_face(&mut game, id, clicked, Direction::North);
        assert_eq!(state(&game, head).block(), Block::BIG_DRIPLEAF);
        assert_eq!(state(&game, head).get(properties::FACING), facing);
        assert_eq!(state(&game, head).get(properties::WATERLOGGED), Some(false));
        let stem = state(&game, [2, head[1] - 1, 0]);
        assert_eq!(stem.block(), Block::BIG_DRIPLEAF_STEM);
        assert_eq!(stem.get(properties::FACING), facing);
    }
    assert_eq!(state(&game, CELL).get(properties::WATERLOGGED), Some(true));
    assert_eq!(held(&game, id, 0), 7);
    // Nothing to grow into: the bone meal stays.
    set(&mut game, [2, Y + 3, 0], Block::STONE.default_state());
    click_face(&mut game, id, CELL, Direction::North);
    assert_eq!(held(&game, id, 0), 7);
    // Into water, the new leaf is waterlogged.
    set(&mut game, [2, Y + 3, 0], water(0));
    click_face(&mut game, id, CELL, Direction::North);
    let leaf = state(&game, [2, Y + 3, 0]);
    assert_eq!(leaf.block(), Block::BIG_DRIPLEAF);
    assert_eq!(leaf.get(properties::WATERLOGGED), Some(true));
}

#[test]
fn a_second_moss_layer_grows_through_nothing_solid_and_bone_meal_gives_it_every_wall() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:pale_moss_carpet", &[]);
    set(&mut game, UNDER, Block::STONE.default_state());
    set(&mut game, ABOVE, Block::STONE.default_state());
    for ([x, z], _) in WALLS {
        for y in [Y, Y + 1] {
            set(&mut game, [2 + x, y, z], Block::STONE.default_state());
        }
    }
    game.loot.level = LegacyRandom::new(0);
    click_face(&mut game, id, UNDER, Direction::Up);
    assert_eq!(state(&game, ABOVE).block(), Block::STONE);
    give(&mut game, id, 0, "minecraft:bone_meal", 9, Vec::new());
    click_face(&mut game, id, CELL, Direction::Up);
    assert_eq!(held(&game, id, 0), 9);

    set(&mut game, ABOVE, Block::AIR.default_state());
    click_face(&mut game, id, CELL, Direction::Up);
    assert_eq!(held(&game, id, 0), 8);
    let [low, top] = [state(&game, CELL), state(&game, ABOVE)];
    assert_eq!(top.get(properties::BOTTOM), Some(false));
    for (_, side) in WALLS {
        assert_eq!(low.get(side), Some(Side::Tall));
        assert_eq!(top.get(side), Some(Side::Low));
    }
    // It has its second layer: nothing more, on either.
    for clicked in [CELL, ABOVE] {
        click_face(&mut game, id, clicked, Direction::Up);
    }
    assert_eq!(held(&game, id, 0), 8);
}

#[test]
fn bone_meal_grows_no_third_moss_layer_and_no_dripleaf_past_the_top_of_the_world() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:pale_moss_carpet", &[]);
    set(&mut game, UNDER, Block::STONE.default_state());
    for ([x, z], _) in WALLS {
        for y in [Y, Y + 1, Y + 2] {
            set(&mut game, [2 + x, y, z], Block::STONE.default_state());
        }
    }
    game.loot.level = LegacyRandom::new(0);
    click_face(&mut game, id, UNDER, Direction::Up);
    assert_eq!(state(&game, ABOVE).block(), Block::PALE_MOSS_CARPET);
    give(&mut game, id, 0, "minecraft:bone_meal", 9, Vec::new());
    click_face(&mut game, id, ABOVE, Direction::Up);
    assert!(state(&game, [2, Y + 2, 0]).air());
    assert_eq!(held(&game, id, 0), 9);

    let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &[]);
    let top = [2, 319, 0];
    set(&mut game, [2, 318, 0], Block::CLAY.default_state());
    set(&mut game, top, Block::BIG_DRIPLEAF.default_state());
    game.players.get_mut(&id).unwrap().place([0.5, 318.0, 0.5]);
    game.take_out(id);
    click_face(&mut game, id, top, Direction::North);
    assert_eq!(state(&game, top).block(), Block::BIG_DRIPLEAF);
    assert_eq!(held(&game, id, 0), 3);
}

#[test]
fn bone_meal_grows_a_big_dripleaf_into_a_small_one() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &[]);
    set(&mut game, UNDER, Block::CLAY.default_state());
    set(&mut game, CELL, Block::BIG_DRIPLEAF.default_state());
    let small = Block::SMALL_DRIPLEAF.default_state();
    // Without the updates, which would take it down at once.
    let quiet = UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE;
    game.chunks.change_block(ABOVE, small, quiet);
    click_face(&mut game, id, CELL, Direction::North);
    assert_eq!(state(&game, ABOVE).block(), Block::BIG_DRIPLEAF);
    assert_eq!(state(&game, CELL).block(), Block::BIG_DRIPLEAF_STEM);
    assert_eq!(held(&game, id, 0), 2);
}

#[test]
fn a_coral_block_a_player_places_dies_out_of_water() {
    let (mut game, id) = builder(GameType::Survival, "minecraft:tube_coral_block", &[]);
    click_face(&mut game, id, UNDER, Direction::Up);
    assert_eq!(state(&game, CELL).block(), Block::TUBE_CORAL_BLOCK);
    for _ in 0..101 {
        game.tick();
    }
    assert_eq!(state(&game, CELL).block(), Block::DEAD_TUBE_CORAL_BLOCK);
}

#[test]
fn a_coral_fan_on_a_wall_faces_away_from_it() {
    let wall = [2, Y, 2];
    for (item, placed) in [
        ("minecraft:tube_coral_fan", Block::TUBE_CORAL_WALL_FAN),
        (
            "minecraft:dead_tube_coral_fan",
            Block::DEAD_TUBE_CORAL_WALL_FAN,
        ),
    ] {
        let (mut game, id) = builder(GameType::Survival, item, &[]);
        set(&mut game, wall, Block::STONE.default_state());
        // A wall across from it too: the clicked one is the one taken.
        set(&mut game, [0, Y, 2], Block::STONE.default_state());
        click_face(&mut game, id, wall, Direction::West);
        let fan = state(&game, [1, Y, 2]);
        assert_eq!(fan.block(), placed);
        assert_eq!(fan.get(properties::FACING), Some(properties::Facing::West));
    }
}

#[test]
fn a_dripleaf_grown_by_bone_meal_keeps_only_the_water_of_a_source() {
    // Flowing, falling and a source where it grows.
    for (level, wet) in [(1, false), (8, false), (0, true)] {
        let (mut game, id) = builder(GameType::Survival, "minecraft:bone_meal", &[]);
        set(&mut game, UNDER, Block::CLAY.default_state());
        set(&mut game, CELL, Block::BIG_DRIPLEAF.default_state());
        set(&mut game, ABOVE, water(level));
        click_face(&mut game, id, CELL, Direction::North);
        let head = state(&game, ABOVE);
        assert_eq!(head.block(), Block::BIG_DRIPLEAF, "{level}");
        assert_eq!(head.get(properties::WATERLOGGED), Some(wet), "{level}");
        let stem = state(&game, CELL);
        assert_eq!(stem.get(properties::WATERLOGGED), Some(false), "{level}");
    }
}
