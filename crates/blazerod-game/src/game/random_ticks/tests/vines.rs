use blazerod_data::{Block, BlockState, properties};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use crate::block;
use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::world_of;
use crate::world_change::UPDATE_ALL;

/// The first air above the stone of the flat world.
const Y: i32 = -60;

fn at(y: i32) -> [i32; 3] {
    [8, Y + y, 8]
}

/// A game without random ticks, with these blocks.
fn still(edits: &[([i32; 3], BlockState)]) -> Game {
    let mut game = world_of(GameType::Creative, edits).0;
    game.set_random_tick_speed(0);
    game
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("loaded")
}

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn berries(state: BlockState) -> BlockState {
    state.set(properties::BERRIES, true).expect("berries")
}

/// Growing past a head makes it body, cutting what is beyond a body makes it a head again, with
/// an age of its own, and the berries stay.
#[test]
fn a_head_and_its_body_turn_into_each_other() {
    let head = Block::CAVE_VINES.default_state();
    let roof = (at(3), Block::STONE.default_state());
    let mut game = still(&[roof, (at(2), berries(head))]);
    set(&mut game, at(1), head);
    assert_eq!(
        state(&game, at(2)),
        berries(Block::CAVE_VINES_PLANT.default_state())
    );
    let mut ages = Vec::new();
    for _ in 0..40 {
        set(&mut game, at(1), head);
        set(&mut game, at(1), Block::AIR.default_state());
        let now = state(&game, at(2));
        assert_eq!(now.block(), Block::CAVE_VINES);
        assert_eq!(now.get(properties::BERRIES), Some(true));
        ages.push(now.get(properties::AGE).expect("age"));
    }
    assert!(ages.iter().all(|&age| age < 25), "{ages:?}");
    ages.sort_unstable();
    ages.dedup();
    assert!(ages.len() > 10, "drawn each time: {ages:?}");
}

/// Without what holds it, a strand breaks one block a tick, and kelp leaves its water.
#[test]
fn a_strand_without_its_support_breaks() {
    let water = Block::WATER.default_state();
    let strands = [
        (Block::KELP_PLANT, Block::KELP, 1, water),
        (
            Block::WEEPING_VINES_PLANT,
            Block::WEEPING_VINES,
            -1,
            Block::AIR.default_state(),
        ),
    ];
    for (body, head, step, left) in strands {
        let support = (at(4), Block::STONE.default_state());
        let cells = [1, 2].map(|i| (at(4 + i * step), body.default_state()));
        let top = (at(4 + 3 * step), head.default_state());
        let mut game = still(&[support, cells[0], cells[1], top]);
        set(&mut game, at(4), Block::AIR.default_state());
        game.tick();
        assert_eq!(state(&game, cells[0].0), left);
        assert_ne!(state(&game, top.0), left);
        for _ in 0..3 {
            game.tick();
        }
        assert_eq!(state(&game, top.0), left, "{head:?}");
    }
}

#[test]
fn kelp_does_not_stand_on_magma() {
    let kelp = Block::KELP.default_state();
    let mut game = still(&[(at(0), Block::STONE.default_state()), (at(1), kelp)]);
    set(&mut game, at(0), Block::MAGMA_BLOCK.default_state());
    game.tick();
    assert_eq!(state(&game, at(1)), Block::WATER.default_state());
}

/// The game grows them at its random ticks, up to the last age.
#[test]
fn a_vine_grows_in_the_game() {
    let mut game = still(&[(at(0), Block::TWISTING_VINES.default_state())]);
    game.set_random_tick_speed(4096);
    for _ in 0..600 {
        game.tick();
    }
    let top = (1..=25).take_while(|&y| !state(&game, at(y)).air()).last();
    assert_eq!(top, Some(25));
    assert_eq!(state(&game, at(25)).get(properties::AGE), Some(25));
    assert_eq!(state(&game, at(24)).block(), Block::TWISTING_VINES_PLANT);
}

/// Bone meal on the body grows the tip by several, and only the new end stays a tip.
#[test]
fn bone_meal_on_a_stem_grows_the_strand() {
    let plant = Block::TWISTING_VINES_PLANT.default_state();
    let head = Block::TWISTING_VINES.default_state();
    let floor = (at(0), Block::STONE.default_state());
    let mut game = still(&[floor, (at(1), plant), (at(2), head)]);
    let [x, y, z] = at(1);
    let heights = game.chunks.heights([x, y, z]).expect("loaded");
    let mut random = LegacyRandom::new(3);
    let grown = block::bonemeal(&game.chunks, heights, at(1), plant, &mut random).expect("grows");
    let count = grown.writes.len() as i32;
    assert!(count > 1, "{count}");
    for (pos, new, flags) in grown.writes {
        game.chunks.change_block(pos, new, flags);
    }
    for y in 1..2 + count {
        assert_eq!(
            state(&game, at(y)).block(),
            Block::TWISTING_VINES_PLANT,
            "{y}"
        );
    }
    assert_eq!(state(&game, at(2 + count)).block(), Block::TWISTING_VINES);
}
