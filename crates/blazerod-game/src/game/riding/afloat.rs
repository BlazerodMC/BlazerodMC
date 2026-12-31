//! How a boat which nobody rows moves (`boat/float.rs`).

use blazerod_data::{Block, BlockState, properties};

use super::tests::{accept, use_it};
use crate::boat::Boat;
use crate::game::mobs::tests::{ready, run};
use crate::game::{Game, Input};
use crate::world_change::UPDATE_ALL;

/// A boat `height` blocks over the floor, three blocks south of a player, and the floor's height.
fn summoned(height: f64, set: &[([i32; 3], BlockState)]) -> (Game, i32, i32, f64) {
    let (mut game, player) = ready();
    accept(&mut game, player);
    run(&mut game, "gamemode survival @a");
    let [_, floor, _] = game.players[&player].player.position;
    for &([x, y, z], state) in set {
        let at = [x, floor as i32 + y, z];
        game.chunks.change_block(at, state, UPDATE_ALL);
    }
    run(
        &mut game,
        &format!("summon oak_boat 0.5 {} 3.5", floor + height),
    );
    let boat = game.boats().iter().next().unwrap().id;
    (game, player, boat, floor)
}

/// A block everywhere in the layer `y` over the floor, around the boat.
fn layer(y: i32, state: BlockState) -> Vec<([i32; 3], BlockState)> {
    let row = |x| (1..=6).map(move |z| ([x, y, z], state));
    (-3..=12).flat_map(row).collect()
}

fn boat(game: &Game, id: i32) -> &Boat {
    game.boats().get(id).unwrap()
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

#[test]
fn a_boat_in_the_air_falls_and_rests_on_the_floor() {
    let (mut game, _, id, floor) = summoned(3.0, &[]);
    game.tick();
    let first = floor + 3.0 - boat(&game, id).position[1];
    assert!((first - 0.04).abs() < 1.0e-9, "{first}");
    ticks(&mut game, 60);
    assert_eq!(boat(&game, id).position, [0.5, floor, 3.5]);
    assert!(boat(&game, id).on_ground);
}

#[test]
fn a_boat_floats_at_the_surface_and_sinks_once_under_it() {
    let water = Block::WATER.default_state();
    let mut pool = layer(0, water);
    pool.extend(layer(1, water));
    let (mut game, _, id, floor) = summoned(1.6, &pool);
    ticks(&mut game, 200);
    // The surface of the upper layer is eight ninths up its cell.
    let surface = floor + 1.0 + 8.0 / 9.0;
    let at = boat(&game, id).position[1];
    assert!(at > surface - 0.5625 && at < surface, "{at} {surface}");
    let before = at;
    ticks(&mut game, 20);
    assert!((boat(&game, id).position[1] - before).abs() < 0.01);

    // As vanilla: one which is wholly under water goes down.
    let (mut game, _, id, floor) = summoned(0.6, &pool);
    ticks(&mut game, 100);
    assert_eq!(boat(&game, id).position[1], floor);
}

#[test]
fn a_boat_dropped_into_water_is_set_onto_its_surface() {
    let water = Block::WATER.default_state();
    let (mut game, _, id, floor) = summoned(3.0, &layer(0, water));
    let mut lowest = f64::MAX;
    for _ in 0..80 {
        game.tick();
        lowest = lowest.min(boat(&game, id).position[1]);
    }
    assert!(lowest > floor + 0.3, "{lowest} {floor}");
}

#[test]
fn running_water_carries_a_boat() {
    let water = Block::WATER.default_state();
    let level = water.set(properties::LEVEL, 4).unwrap();
    let mut stream = layer(0, level);
    stream.extend((-3..=0).flat_map(|x| (1..=6).map(move |z| ([x, 0, z], water))));
    let (mut game, _, id, _) = summoned(0.3, &stream);
    ticks(&mut game, 20);
    assert!(
        boat(&game, id).position[0] > 0.6,
        "{:?}",
        boat(&game, id).position
    );
}

#[test]
fn ice_lets_a_boat_slide_further_than_stone() {
    let slid = |block: Block| {
        let (mut game, _, id, _) = summoned(0.0, &layer(-1, block.default_state()));
        ticks(&mut game, 2);
        game.entities.store.get_mut::<Boat>(id).unwrap().velocity = [0.3, 0.0, 0.0];
        ticks(&mut game, 20);
        boat(&game, id).position[0] - 0.5
    };
    let (ice, stone) = (slid(Block::BLUE_ICE), slid(Block::STONE));
    assert!(ice > 4.0 && stone < 1.0, "{ice} {stone}");
}

#[test]
fn a_boat_under_falling_water_lets_nobody_stay() {
    let (mut game, player, id, floor) = summoned(0.0, &[]);
    use_it(&mut game, player, id);
    ticks(&mut game, 2);
    let at = [0, floor as i32, 3];
    let water = Block::WATER.default_state();
    game.chunks.change_block(at, water, UPDATE_ALL);
    ticks(&mut game, 59);
    assert_eq!(game.players[&player].riding(), Some(id));
    ticks(&mut game, 2);
    assert_eq!(game.players[&player].riding(), None);
}

#[test]
fn a_boat_under_the_world_is_gone() {
    let (mut game, _, id, _) = summoned(0.0, &[]);
    game.entities.store.get_mut::<Boat>(id).unwrap().position[1] = -200.0;
    game.tick();
    assert!(game.boats().get(id).is_none());
}

#[test]
fn a_boat_with_a_rider_is_left_to_their_client() {
    let (mut game, player, id, floor) = summoned(0.0, &[]);
    use_it(&mut game, player, id);
    accept(&mut game, player);
    let drift = |game: &mut Game| {
        game.entities.store.get_mut::<Boat>(id).unwrap().velocity = [0.3, 0.0, 0.0];
    };
    drift(&mut game);
    ticks(&mut game, 3);
    assert_eq!(boat(&game, id).position, [0.5, floor, 3.5]);
    // Nor does it set off again once they are out.
    drift(&mut game);
    game.tick();
    game.input(player, Input::Sneak(true)).unwrap();
    ticks(&mut game, 5);
    assert_eq!(game.players[&player].riding(), None);
    assert_eq!(boat(&game, id).position, [0.5, floor, 3.5]);
}

#[test]
fn the_time_under_water_starts_again_at_the_surface() {
    let (mut game, player, id, floor) = summoned(0.0, &[]);
    use_it(&mut game, player, id);
    let at = [0, floor as i32, 3];
    for _ in 0..2 {
        let water = Block::WATER.default_state();
        game.chunks.change_block(at, water, UPDATE_ALL);
        ticks(&mut game, 40);
        let air = Block::AIR.default_state();
        game.chunks.change_block(at, air, UPDATE_ALL);
        ticks(&mut game, 40);
    }
    assert_eq!(game.players[&player].riding(), Some(id));
}

#[test]
fn falling_water_lets_a_boat_down_gently() {
    let water = Block::WATER.default_state();
    let falling = water.set(properties::LEVEL, 8).unwrap();
    let mut column = layer(0, falling);
    column.extend(layer(1, falling));
    column.extend(layer(2, falling));
    let (mut game, _, id, floor) = summoned(0.6, &column);
    ticks(&mut game, 5);
    let down = floor + 0.6 - boat(&game, id).position[1];
    assert!(down > 0.003 && down < 0.02, "{down}");
}
