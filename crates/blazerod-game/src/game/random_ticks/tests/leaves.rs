use std::time::{Duration, Instant};

use blazerod_data::{Block, BlockState, properties};

use crate::collision::BlockView;
use crate::game::Game;
use crate::game::movement::tests::world_of;
use crate::world_change::UPDATE_ALL;

use blazerod_world::save::GameType;

/// The first air above the stone of the flat world.
const Y: i32 = -60;

fn leaves(distance: u8) -> BlockState {
    let state = Block::OAK_LEAVES.default_state();
    state.set(properties::DISTANCE, distance).expect("distance")
}

fn persistent(state: BlockState) -> BlockState {
    state.set(properties::PERSISTENT, true).expect("persistent")
}

fn waterlogged(state: BlockState) -> BlockState {
    let wet = state.set(properties::WATERLOGGED, true);
    wet.expect("waterlogged")
}

fn distance(game: &Game, [x, y, z]: [i32; 3]) -> Option<u8> {
    let state = game.chunks.block_state(x, y, z)?;
    state.get(properties::DISTANCE)
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    game.chunks.block_state(x, y, z).expect("loaded")
}

/// A game without random ticks, with these blocks.
fn still(edits: &[([i32; 3], BlockState)]) -> Game {
    let mut game = world_of(GameType::Creative, edits).0;
    game.set_random_tick_speed(0);
    game
}

fn set(game: &mut Game, pos: [i32; 3], state: BlockState) {
    game.chunks.change_block(pos, state, UPDATE_ALL);
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

#[test]
fn only_leaves_far_from_any_log_and_not_placed_tick_at_random() {
    for distance in 1..=7 {
        assert_eq!(leaves(distance).random_ticks(), distance == 7, "{distance}");
        assert!(!persistent(leaves(distance)).random_ticks());
    }
}

/// A trunk with a branch of leaves eastwards: the distances follow the log, one block a tick.
#[test]
fn distances_follow_the_log_as_it_goes_and_comes_back() {
    let log = [1, Y, 8];
    let branch: Vec<[i32; 3]> = (2..9).map(|x| [x, Y, 8]).collect();
    let mut edits = vec![(log, Block::OAK_LOG.default_state())];
    for (&at, d) in branch.iter().zip(1..) {
        // The third was placed by a player: its distance follows all the same.
        let state = leaves(d);
        edits.push((at, if d == 3 { persistent(state) } else { state }));
    }
    let mut game = still(&edits);
    let read = |game: &Game| -> Vec<_> {
        let at = |&at| distance(game, at).expect("leaves");
        branch.iter().map(at).collect()
    };

    set(&mut game, log, Block::AIR.default_state());
    // Nothing moves before the tick the first one asked for.
    assert_eq!(read(&game), [1, 2, 3, 4, 5, 6, 7]);
    ticks(&mut game, 1);
    assert_eq!(read(&game)[..2], [3, 2]);
    ticks(&mut game, 40);
    assert_eq!(read(&game), [7; 7]);

    set(&mut game, log, Block::OAK_LOG.default_state());
    ticks(&mut game, 8);
    assert_eq!(read(&game), [1, 2, 3, 4, 5, 6, 7]);
}

/// Neighbours which only touch by an edge do not count, and a change which keeps the distance
/// right writes nothing.
#[test]
fn the_distance_counts_through_faces_only() {
    let at = [8, Y + 1, 8];
    let mut game = still(&[
        (at, leaves(7)),
        ([9, Y + 2, 8], Block::OAK_LOG.default_state()),
    ]);
    set(&mut game, [8, Y + 2, 8], Block::STONE.default_state());
    ticks(&mut game, 3);
    assert_eq!(distance(&game, at), Some(7));
    set(&mut game, [8, Y + 2, 8], leaves(1));
    ticks(&mut game, 3);
    assert_eq!(distance(&game, at), Some(2));
}

/// `LeavesBlock.randomTick`: air, or water from waterlogged leaves, the drops of the table and no
/// particles.
#[test]
fn leaves_too_far_decay_and_drop() {
    let row = |z: i32| (0..16).map(move |x| [x, Y + 2, z]);
    let mut edits = Vec::new();
    edits.extend((0..12).flat_map(row).map(|at| (at, leaves(7))));
    edits.extend(row(12).map(|at| (at, persistent(leaves(7)))));
    edits.extend(row(13).map(|at| (at, leaves(6))));
    let wet = [8, Y, 14];
    edits.push((wet, waterlogged(leaves(7))));
    let mut game = still(&edits);
    for &(at, state) in &edits {
        if state.random_ticks() {
            game.random_tick(at, state);
        }
    }
    for at in (0..12).flat_map(row) {
        assert_eq!(state(&game, at), Block::AIR.default_state(), "{at:?}");
    }
    assert_eq!(state(&game, [3, Y + 2, 12]), persistent(leaves(7)));
    assert_eq!(state(&game, [3, Y + 2, 13]), leaves(6));
    assert_eq!(state(&game, wet), Block::WATER.default_state());
    assert!(game.chunks.destroyed.is_empty());
    let dropped = game.loot.spawned.iter().flat_map(|drops| &drops.stacks);
    let mut names: Vec<_> = dropped.map(|drop| drop.item.name()).collect();
    names.sort_unstable();
    names.dedup();
    // 193 oak leaves with no tool: saplings, sticks or apples, never the leaves themselves.
    assert!(names.contains(&"minecraft:oak_sapling"), "{names:?}");
    assert!(!names.contains(&"minecraft:oak_leaves"), "{names:?}");
}

/// A trunk under a crown of 13 by 13 by 9 leaves, felled: the longest tick while they follow.
fn fell() -> (Duration, usize) {
    let trunk: Vec<[i32; 3]> = (0..9).map(|y| [8, Y + y, 8]).collect();
    let mut edits = Vec::new();
    for x in 2..15i32 {
        for z in 2..15i32 {
            for y in 0..9 {
                let far = (x - 8).abs() + (z - 8).abs();
                if far > 0 {
                    let d = far.min(7).try_into().expect("small");
                    edits.push(([x, Y + y, z], leaves(d)));
                }
            }
        }
    }
    edits.extend(trunk.iter().map(|&at| (at, Block::OAK_LOG.default_state())));
    let mut game = still(&edits);
    for &at in &trunk {
        set(&mut game, at, Block::AIR.default_state());
    }
    let mut longest = Duration::ZERO;
    for _ in 0..60 {
        let start = Instant::now();
        game.tick();
        longest = longest.max(start.elapsed());
    }
    let near = edits
        .iter()
        .filter(|(at, _)| distance(&game, *at).is_some_and(|d| d < 7));
    (longest, near.count())
}

#[test]
fn a_felled_crown_is_left_too_far_from_any_log() {
    assert_eq!(fell().1, 0);
}

/// `cargo test --release -p blazerod-game --lib felling_a_big_tree -- --ignored --nocapture`.
#[test]
#[ignore = "measurement, in release"]
fn felling_a_big_tree() {
    for _ in 0..3 {
        println!("longest tick {:?}", fell().0);
    }
}
