//! Bubble columns: what they carry up and drag down.

use blazerod_data::{Block, properties};
use blazerod_world::save::GameType;

use super::*;
use crate::body::Body;
use crate::game::movement::tests::world;
use crate::item_entity::ItemEntity;
use crate::world_change::UPDATE_ALL;

/// A shaft of six cells of bubble column over `floor`, walled, beside the player.
fn shaft(floor: Block) -> Game {
    let (mut game, _) = world(GameType::Creative, &[]);
    let mut set = |at: [i32; 3], state| {
        game.chunks.change_block(at, state, UPDATE_ALL);
    };
    for y in -60..-53 {
        for (x, z) in [(2, 3), (4, 3), (3, 2), (3, 4)] {
            set([x, y, z], Block::GLASS.default_state());
        }
    }
    set([3, -61, 3], floor.default_state());
    let column = Block::BUBBLE_COLUMN.default_state();
    let down = floor == Block::MAGMA_BLOCK;
    let column = column.set(properties::DRAG, down).unwrap_or(column);
    for y in -60..-54 {
        set([3, y, 3], column);
    }
    game
}

fn height(game: &Game) -> f64 {
    game.entities
        .store
        .of::<ItemEntity>()
        .iter()
        .next()
        .unwrap()
        .position[1]
}

fn thrown_in(game: &mut Game, y: i32) {
    game.run_console(
        &format!("summon item 3.5 {y} 3.5 {{Item:{{id:\"minecraft:stone\",count:1}}}}"),
        true,
    );
}

#[test]
fn a_column_over_soul_sand_carries_an_item_and_a_cow_up() {
    let mut game = shaft(Block::SOUL_SAND);
    thrown_in(&mut game, -60);
    game.run_console("summon cow 3.5 -60 3.5", true);
    for _ in 0..30 {
        game.tick();
    }
    assert!(height(&game) > -56.0, "{}", height(&game));
    let cow = game.mobs().iter().next().unwrap().position[1];
    assert!(cow > -56.0, "{cow}");
}

#[test]
fn a_column_over_magma_drags_an_item_down() {
    let mut game = shaft(Block::MAGMA_BLOCK);
    thrown_in(&mut game, -56);
    for _ in 0..30 {
        game.tick();
    }
    assert!(height(&game) < -59.5, "{}", height(&game));
}

#[test]
fn a_column_pushes_by_how_it_goes_and_harder_at_its_surface() {
    for (floor, y, from, to) in [
        // Inside, then at the surface, up to the most each gives.
        (Block::SOUL_SAND, -58.0, 0.0, 0.06),
        (Block::SOUL_SAND, -58.0, 0.69, 0.7),
        (Block::SOUL_SAND, -55.0, 0.0, 0.1),
        (Block::SOUL_SAND, -55.0, 1.79, 1.8),
        (Block::MAGMA_BLOCK, -58.0, 0.0, -0.03),
        (Block::MAGMA_BLOCK, -58.0, -0.29, -0.3),
        (Block::MAGMA_BLOCK, -55.0, -0.5, -0.53),
        (Block::MAGMA_BLOCK, -55.0, -0.89, -0.9),
    ] {
        let game = shaft(floor);
        let mut body = Body::new(0.25, 0.25, [3.5, y, 3.5], [0.0, from, 0.0]);
        body.fall_distance = 5.0;
        body.step_on(&game.chunks, false);
        let [_, rise, _] = body.velocity;
        assert!((rise - to).abs() < 1.0e-9, "{floor:?} {y} {from}: {rise}");
        // Only one inside is held up.
        let surface = y > -56.0;
        assert_eq!(body.fall_distance == 5.0, surface, "{floor:?} {y}");
    }
}
