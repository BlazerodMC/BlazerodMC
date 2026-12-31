//! Copper which weathers by itself, with the draws given.

use std::collections::{HashMap, HashSet, VecDeque};

use blazerod_worldgen::random::{PositionalFactory, Random};

use super::*;
use crate::block::random::{Sky, random_tick};
use crate::world_change::UPDATE_ALL;

const AT: [i32; 3] = [0, 0, 0];

/// Air everywhere but the given cells.
#[derive(Default)]
struct Cells(HashMap<[i32; 3], BlockState>);

impl BlockView for Cells {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let air = Block::AIR.default_state();
        Some(self.0.get(&[x, y, z]).copied().unwrap_or(air))
    }
}

/// Gives these floats, and nothing else.
struct Floats(VecDeque<f32>);

impl RandomSource for Floats {
    fn next_float(&mut self) -> f32 {
        self.0.pop_front().expect("a draw too many")
    }
    fn next_int_bounded(&mut self, _: i32) -> i32 {
        unreachable!("copper only draws floats")
    }
    fn next_int(&mut self) -> i32 {
        unreachable!("copper only draws floats")
    }
    fn next_long(&mut self) -> i64 {
        unreachable!("copper only draws floats")
    }
    fn next_bool(&mut self) -> bool {
        unreachable!("copper only draws floats")
    }
    fn next_double(&mut self) -> f64 {
        unreachable!("copper only draws floats")
    }
    fn next_gaussian(&mut self) -> f64 {
        unreachable!("copper only draws floats")
    }
    fn set_seed(&mut self, _: i64) {}
    fn consume(&mut self, _: u32) {}
    fn fork(&mut self) -> Random {
        unreachable!("copper only draws floats")
    }
    fn fork_positional(&mut self) -> PositionalFactory {
        unreachable!("copper only draws floats")
    }
}

/// What the random tick of `state` leaves among `around`, with these draws, all of them taken.
fn ticked(state: BlockState, around: &[([i32; 3], Block)], draws: &[f32]) -> Option<BlockState> {
    let mut cells = Cells::default();
    cells.0.insert(AT, state);
    for &(at, block) in around {
        cells.0.insert(at, block.default_state());
    }
    let mut floats = Floats(draws.iter().copied().collect());
    let sky = Sky {
        rained_above: false,
        darken: 0,
    };
    let writes = random_tick(&cells, -64..=319, AT, state, &mut floats, sky);
    assert!(floats.0.is_empty(), "draws left: {:?}", floats.0);
    assert!(writes.len() <= 1);
    writes.first().map(|write| {
        assert_eq!((write.0, write.2), (AT, UPDATE_ALL));
        write.1
    })
}

#[test]
fn every_copper_which_is_not_waxed_goes_one_stage_further_until_the_last() {
    let mut seen = HashSet::new();
    let states = (0..).map_while(BlockState::from_id);
    for state in states {
        let block = state.block();
        let name = block.name().trim_start_matches("minecraft:");
        if !block.class().starts_with("Weathering") {
            if name.starts_with("waxed_") {
                assert!(!state.random_ticks(), "{name}");
            }
            continue;
        }
        let stage = parts(block).0;
        assert_eq!(state.random_ticks(), stage < 3, "{name}");
        if stage == 3 {
            assert_eq!(next(block), None, "{name}");
            continue;
        }
        if follows(state) {
            assert_eq!(ticked(state, &[], &[]), None, "{state:?}");
            continue;
        }
        let new = ticked(state, &[], &[0.0, 0.0]).expect(name);
        assert_eq!(new.block().class(), block.class(), "{name}");
        assert_eq!(parts(new.block()).0, stage + 1, "{name}");
        assert_eq!(new, as_block(state, new.block()), "{name}");
        seen.insert(block);
    }
    // 3 stages of 10 full blocks, stairs, slabs and the like, chests and statues.
    assert!(seen.len() >= 42, "{}", seen.len());
}

#[test]
fn the_chances_are_vanillas() {
    let new = Block::COPPER_BLOCK.default_state();
    let exposed = Block::EXPOSED_COPPER.default_state();
    // The first draw alone decides whether to look.
    assert_eq!(ticked(new, &[], &[0.056_888_89]), None);
    assert!(ticked(new, &[], &[0.056_888, 0.74]).is_some());
    // Untouched copper is slower.
    assert_eq!(ticked(new, &[], &[0.0, 0.75]), None);
    assert!(ticked(exposed, &[], &[0.0, 0.99]).is_some());
    // One as far and one further: two thirds, squared.
    let around = [
        ([4, 0, 0], Block::EXPOSED_COPPER),
        ([0, -2, 2], Block::WEATHERED_CUT_COPPER_STAIRS),
    ];
    assert!(ticked(exposed, &around, &[0.0, 0.444]).is_some());
    assert_eq!(ticked(exposed, &around, &[0.0, 0.445]), None);
}

#[test]
fn newer_copper_within_four_steps_holds_it_back() {
    let exposed = Block::EXPOSED_COPPER.default_state();
    for near in [[4, 0, 0], [-2, 0, -2], [0, 4, 0], [0, -4, 0], [1, 1, 2]] {
        for block in [Block::COPPER_BLOCK, Block::COPPER_GOLEM_STATUE] {
            assert_eq!(ticked(exposed, &[(near, block)], &[0.0]), None, "{near:?}");
        }
    }
    // Further than that, waxed, or no copper at all: as if alone.
    for (near, block) in [
        ([5, 0, 0], Block::COPPER_BLOCK),
        ([3, 2, 0], Block::COPPER_BLOCK),
        ([1, 0, 0], Block::WAXED_COPPER_BLOCK),
        ([1, 0, 0], Block::STONE),
    ] {
        let around = [(near, block)];
        assert!(ticked(exposed, &around, &[0.0, 0.99]).is_some(), "{near:?}");
    }
}
