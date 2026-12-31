//! Corals which die out of water, from the writes which ask for their tick to what is left.

use blazerod_world::ChunkPos;

use super::*;
use crate::command::BlockInput;
use crate::fluid::tests::chunks_to;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

const AT: [i32; 3] = [0, 64, 0];
const SIDES: [[i32; 3]; 6] = [
    [1, 64, 0],
    [-1, 64, 0],
    [0, 65, 0],
    [0, 63, 0],
    [0, 64, 1],
    [0, 64, -1],
];

struct World {
    chunks: LoadedChunks,
    time: i64,
}

impl World {
    /// Stone under the coral and on its west, for the plants and the wall fans.
    fn new() -> Self {
        let mut world = Self {
            chunks: chunks_to(2),
            time: 0,
        };
        for at in [[0, 63, 0], [-1, 64, 0]] {
            world.set(at, Block::STONE.default_state());
        }
        world
    }

    fn set(&mut self, at: [i32; 3], state: BlockState) {
        self.chunks.change_block(at, state, UPDATE_ALL);
    }

    fn state(&self) -> BlockState {
        self.chunks.block_state(AT[0], AT[1], AT[2]).expect("chunk")
    }

    /// Runs `ticks` game ticks of the scheduled ones.
    fn run(&mut self, ticks: i64) {
        for _ in 0..ticks {
            self.time += 1;
            self.chunks.time = self.time;
            for (at, tick) in self.chunks.due_ticks(self.time, |_| true, |_| true) {
                self.chunks.tick_block(at, tick);
            }
        }
    }

    fn waits(&self) -> bool {
        let chunk = ChunkPos { x: 0, z: 0 };
        self.chunks.ticks.waits(chunk, AT, self.state().block())
    }
}

/// The states a coral may be in without water of its own: wall fans point away from the stone.
fn dry(block: Block) -> BlockState {
    let state = block.default_state();
    let state = state.set(properties::WATERLOGGED, false).unwrap_or(state);
    state
        .set(properties::FACING, Direction::East.facing())
        .unwrap_or(state)
}

const KINDS: [&str; 5] = ["tube", "brain", "bubble", "fire", "horn"];
const SHAPES: [&str; 4] = ["coral_block", "coral", "coral_fan", "coral_wall_fan"];

fn named(name: &str) -> Block {
    Block::from_name(&format!("minecraft:{name}")).expect("a block")
}

#[test]
fn every_coral_dies_between_three_and_five_seconds_out_of_water() {
    for kind in KINDS {
        for shape in SHAPES {
            let block = named(&format!("{kind}_{shape}"));
            let mut world = World::new();
            world.set(AT, dry(block));
            // A full block asks only as it is shaped or placed.
            if shape == "coral_block" {
                assert!(!world.waits());
                world.chunks.coral_asks_tick(AT, world.state());
            }
            world.run(59);
            assert_eq!(world.state(), dry(block), "{kind} {shape} too soon");
            world.run(41);
            let left = dry(named(&format!("dead_{kind}_{shape}")));
            assert_eq!(world.state(), left, "{kind} {shape}");
        }
    }
}

#[test]
fn water_on_any_side_keeps_a_coral_alive() {
    let fan = dry(Block::TUBE_CORAL_FAN);
    for side in SIDES {
        // The fan stands on the block below: water has no place there.
        if side == [0, 63, 0] {
            continue;
        }
        let mut world = World::new();
        world.set(side, Block::WATER.default_state());
        world.set(AT, fan);
        assert!(!world.waits(), "{side:?}");
    }
    for side in SIDES {
        let mut world = World::new();
        let block = dry(Block::TUBE_CORAL_BLOCK);
        world.set(side, Block::WATER.default_state());
        world.set(AT, block);
        world.chunks.coral_asks_tick(AT, block);
        assert!(!world.waits(), "{side:?}");
    }
    let mut world = World::new();
    let waterlogged = Block::TUBE_CORAL_FAN.default_state();
    world.set(AT, waterlogged);
    assert!(!world.waits());
}

#[test]
fn water_which_leaves_or_comes_back_is_noticed() {
    // Taken away after the coral was placed, the neighbour asks for the tick.
    for block in [Block::TUBE_CORAL_BLOCK, Block::TUBE_CORAL] {
        let mut world = World::new();
        world.set([1, 64, 0], Block::WATER.default_state());
        world.set(AT, dry(block));
        assert!(!world.waits());
        world.set([1, 64, 0], Block::AIR.default_state());
        assert!(world.waits(), "{block:?}");
        // Back before the tick is due: it lives on.
        world.set([1, 64, 0], Block::WATER.default_state());
        world.run(100);
        assert_eq!(world.state().block(), block);
    }
}

#[test]
fn coral_plants_and_fans_go_with_what_holds_them() {
    for (block, support) in [
        (Block::TUBE_CORAL, [0, 63, 0]),
        (Block::TUBE_CORAL_FAN, [0, 63, 0]),
        (Block::DEAD_TUBE_CORAL, [0, 63, 0]),
        (Block::DEAD_TUBE_CORAL_FAN, [0, 63, 0]),
        (Block::TUBE_CORAL_WALL_FAN, [-1, 64, 0]),
        (Block::DEAD_TUBE_CORAL_WALL_FAN, [-1, 64, 0]),
    ] {
        let mut world = World::new();
        world.set(AT, dry(block));
        // The other stone holds nothing of it.
        let other = if support == [0, 63, 0] {
            [-1, 64, 0]
        } else {
            [0, 63, 0]
        };
        world.set(other, Block::AIR.default_state());
        assert_eq!(world.state().block(), block, "{block:?}");
        world.set(support, Block::AIR.default_state());
        assert!(world.state().air(), "{block:?}");
    }
    let mut world = World::new();
    world.set(AT, dry(Block::TUBE_CORAL_BLOCK));
    world.set([0, 63, 0], Block::AIR.default_state());
    assert_eq!(world.state().block(), Block::TUBE_CORAL_BLOCK);
}

#[test]
fn a_coral_block_written_by_setblock_asks_for_its_tick() {
    let mut world = World::new();
    // As `/setblock` writes it.
    let input = BlockInput {
        state: Block::TUBE_CORAL_BLOCK.default_state(),
        properties: Vec::new(),
        data: None,
    };
    world
        .chunks
        .place_input(AT, &input, UPDATE_CLIENTS, &mut None);
    assert!(world.waits());
    world.run(100);
    assert_eq!(world.state().block(), Block::DEAD_TUBE_CORAL_BLOCK);
}

#[test]
fn no_coral_takes_longer_than_five_seconds_to_die() {
    let mut world = World::new();
    for placed in 0..40 {
        world.set(AT, dry(Block::TUBE_CORAL_FAN));
        world.run(100);
        assert_eq!(
            world.state().block(),
            Block::DEAD_TUBE_CORAL_FAN,
            "{placed}"
        );
    }
}
