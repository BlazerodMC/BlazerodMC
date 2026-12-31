use blazerod_world::ChunkPos;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::game::Game;
use crate::game::tests::game;

/// A mark in each thing a dimension has of its own.
fn mark(game: &mut Game) {
    game.chunks.time = 77;
    game.tickets.set_forced(ChunkPos { x: 3, z: -4 }, true);
    game.entities.weighed = 5;
    game.block_events.mark();
    game.tracker.insert(1, [0.0; 3]);
    game.tracker.insert(2, [0.0; 3]);
    game.tracker.set(2, 1, true);
    game.spawning.columns = 6;
    game.border.absolute_max = 1234;
    game.noise_sea_level = Some(63);
    game.hunts.queue.push_back([1, 2, 3]);
    game.loot.level = LegacyRandom::new(42);
    game.random_ticks.position = 9;
    game.weather.rain_level = 0.5;
    game.weather.thunder_level = 0.25;
    game.night.active = 4;
    game.night.sleeping = 2;
}

/// Which of the marks of [`mark`] the game has.
fn marks(game: &mut Game) -> [bool; 15] {
    let mut random = game.loot.level.clone();
    [
        game.chunks.time == 77,
        game.tickets
            .forced()
            .any(|pos| pos == ChunkPos { x: 3, z: -4 }),
        game.entities.weighed == 5,
        game.block_events.marked(),
        game.tracker.seen_by(1).next() == Some(2),
        game.spawning.columns == 6,
        game.border.absolute_max == 1234,
        game.noise_sea_level == Some(63),
        game.hunts.queue.front() == Some(&[1, 2, 3]),
        random.next_int() == LegacyRandom::new(42).next_int(),
        game.random_ticks.position == 9,
        game.weather.rain_level == 0.5,
        game.weather.thunder_level == 0.25,
        game.night.active == 4,
        game.night.sleeping == 2,
    ]
}

#[test]
fn a_dimension_swapped_out_leaves_nothing_and_swapped_back_is_as_before() {
    let mut game = game();
    mark(&mut game);
    assert_eq!(marks(&mut game), [true; 15]);
    let mut other = game.new_level();
    game.swap_level(&mut other);
    assert_eq!(marks(&mut game), [false; 15]);
    game.swap_level(&mut other);
    assert_eq!(marks(&mut game), [true; 15]);
}

/// What is global stays where it is, and a new dimension is under the settings of the game.
#[test]
fn what_is_global_stays_and_a_new_dimension_has_the_settings() {
    let mut game = game();
    game.time = 500;
    game.last_entity_id = 12;
    game.chunks.tnt_inert = true;
    game.chunks.max_chained = Some(7);
    let mut other = game.new_level();
    game.swap_level(&mut other);
    assert_eq!((game.time, game.last_entity_id), (500, 12));
    assert!(game.chunks.tnt_inert);
    assert_eq!(game.chunks.max_chained, Some(7));
    assert!(game.chunks.shape_random.is_some());
}
