//! Items in water and lava: they rise, and currents carry them.

use blazerod_data::{Block, Fluid, properties};
use blazerod_world::save::GameType;

use super::*;
use crate::collision::BlockView;
use crate::game::movement::View;
use crate::game::movement::tests::world;
use crate::item_entity::ItemEntity;
use crate::world_change::UPDATE_ALL;

/// A glass tank of `fluid`, six cells long eastward from x 2, two high, and a player.
fn tank(fluid: Option<Block>) -> Game {
    let (mut game, _) = world(GameType::Creative, &[]);
    let glass = Block::GLASS.default_state();
    for x in 1..=8 {
        for y in -60..-58 {
            for z in [2, 4] {
                game.chunks.change_block([x, y, z], glass, UPDATE_ALL);
            }
        }
    }
    for y in -60..-58 {
        for x in [1, 8] {
            game.chunks.change_block([x, y, 3], glass, UPDATE_ALL);
        }
        for x in 2..8 {
            if let Some(fluid) = fluid {
                let state = fluid.default_state();
                game.chunks.change_block([x, y, 3], state, UPDATE_ALL);
            }
        }
    }
    game
}

fn summon(game: &mut Game, item: &str, x: f64) {
    let line = format!("summon item {x} -60 3.5 {{Item:{{id:\"minecraft:{item}\",count:1}}}}");
    game.run_console(&line, true);
}

fn position(game: &Game) -> [f64; 3] {
    let mut items = game.entities.store.of::<ItemEntity>().iter();
    items.next().unwrap().position
}

#[test]
fn an_item_rises_in_water_and_netherite_in_lava() {
    for (fluid, item) in [
        (Some(Block::WATER), "stone"),
        (Some(Block::LAVA), "netherite_ingot"),
        (None, "stone"),
    ] {
        let mut game = tank(fluid);
        summon(&mut game, item, 5.5);
        for _ in 0..120 {
            game.tick();
        }
        let [_, y, _] = position(&game);
        // The surface of two cells of it is near -58.1.
        assert_eq!(y > -59.0, fluid.is_some(), "{fluid:?} {y}");
    }
}

#[test]
fn running_water_carries_an_item() {
    let mut game = tank(None);
    let water = Block::WATER.default_state();
    // A source at the west end, and what runs from it eastward, each lower.
    for (x, level) in (2..8).zip(0..) {
        let state = water.set(properties::LEVEL, level).unwrap();
        game.chunks.change_block([x, -60, 3], state, UPDATE_ALL);
    }
    summon(&mut game, "stone", 3.5);
    for _ in 0..20 {
        game.tick();
    }
    let [x, ..] = position(&game);
    assert!(x > 4.0, "{x}");
}

#[test]
fn only_sections_with_a_fluid_are_said_to_hold_one() {
    let dry = tank(None);
    let (low, high) = ([1, -60, 1], [6, -59, 4]);
    assert!(!View::new(&dry.chunks).may_hold_fluid(low, high));
    let mut wet = dry;
    let water = Block::WATER.default_state();
    wet.chunks.change_block([3, -60, 3], water, UPDATE_ALL);
    assert!(View::new(&wet.chunks).may_hold_fluid(low, high));
    // Another chunk and another section hold none.
    assert!(!View::new(&wet.chunks).may_hold_fluid([17, -60, 1], [18, -59, 4]));
    assert!(!View::new(&wet.chunks).may_hold_fluid([1, -30, 1], [6, -29, 4]));
    let at = wet.chunks.block_state(3, -60, 3).unwrap();
    assert_eq!(at.fluid(), Fluid::WATER);
}

#[test]
fn a_slow_thing_is_pushed_at_least_so_hard() {
    let mut game = tank(None);
    let lava = Block::LAVA.default_state();
    for (x, level) in (2..6).zip([0, 2, 4, 6]) {
        let state = lava.set(properties::LEVEL, level).unwrap();
        game.chunks.change_block([x, -60, 3], state, UPDATE_ALL);
    }
    let view = View::new(&game.chunks);
    let body = crate::body::Body::new(0.25, 0.25, [3.5, -60.0, 3.5], [0.0; 3]);
    let push = |velocity| crate::fluid::push(&view, body.bounds(), velocity, false)[0];
    // Slow lava's own push is under the least, which a thing at rest is given; one which
    // goes already is given the push as it is.
    assert!((push([0.0; 3]) - 0.0045).abs() < 1.0e-9);
    let going = push([0.1, 0.0, 0.0]);
    assert!(
        (going - 0.002_333_333_333_333_333_5).abs() < 1.0e-9,
        "{going}"
    );
}

#[test]
fn running_water_carries_an_orb() {
    let mut game = tank(None);
    let water = Block::WATER.default_state();
    for (x, level) in (2..8).zip(0..) {
        let state = water.set(properties::LEVEL, level).unwrap();
        game.chunks.change_block([x, -60, 3], state, UPDATE_ALL);
    }
    // Out of sight of the player, who would draw it.
    game.run_console("gamemode spectator @a", true);
    game.run_console("summon experience_orb 3.5 -60 3.5 {Value:1}", true);
    for _ in 0..20 {
        game.tick();
    }
    let mut orbs = game
        .entities
        .store
        .of::<crate::experience_orb::ExperienceOrb>()
        .iter();
    let x = orbs.next().unwrap().position[0];
    assert!(x > 4.0, "{x}");
}

#[test]
fn lava_carries_a_thing_slowly_and_fast_in_the_nether() {
    let carried = |dimension: usize| {
        let mut game = tank(None);
        let lava = Block::LAVA.default_state();
        // A source, and what runs from it, two levels a cell.
        for (x, level) in (2..6).zip([0, 2, 4, 6]) {
            let state = lava.set(properties::LEVEL, level).unwrap();
            game.chunks.change_block([x, -60, 3], state, UPDATE_ALL);
        }
        game.dimension = dimension;
        summon(&mut game, "netherite_ingot", 2.5);
        // Before the lava itself moves.
        for _ in 0..15 {
            game.tick();
        }
        position(&game)[0] - 2.5
    };
    let (slow, fast) = (carried(0), carried(1));
    assert!(slow > 0.05, "{slow}");
    assert!(fast > slow * 1.8, "{slow} {fast}");
}
