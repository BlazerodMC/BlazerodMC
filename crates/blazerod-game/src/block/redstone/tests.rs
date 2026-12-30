//! Circuits run through the server's own entry points. The digests of `circuits_as_in_vanilla`
//! come from vanilla 26.4.1: its blocks on a fake level with its `CollectingNeighborUpdater` and
//! `LevelTicks`, given the cases this test writes (`block/cases.rs`).

use blazerod_data::{Block, BlockState};
use blazerod_world::ChunkPos;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::block::{cases, used};
use crate::collision::BlockView;
use crate::fluid::tests::{chunks_to, put};
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_ALL;

/// A world in which redstone runs, one game tick at a time.
struct Circuit {
    chunks: LoadedChunks,
    time: i64,
}

impl Circuit {
    fn new(cells: &[([i32; 3], BlockState)]) -> Self {
        let mut chunks = chunks_to(2);
        for &(pos, state) in cells {
            put(&mut chunks, pos, state);
        }
        chunks.take_written();
        Self { chunks, time: 0 }
    }

    fn state(&self, [x, y, z]: [i32; 3]) -> BlockState {
        self.chunks.block_state(x, y, z).expect("a chunk")
    }

    /// A right click which needs nothing in hand.
    fn click(&mut self, pos: [i32; 3]) {
        if let Some(used) = used(self.state(pos), 0.0) {
            self.chunks.write_used(pos, &used);
        }
    }

    fn set(&mut self, pos: [i32; 3], state: BlockState) {
        self.chunks.change_block(pos, state, UPDATE_ALL);
    }

    fn tick(&mut self) {
        self.time += 1;
        for (at, tick) in self.chunks.due_ticks(self.time, |_| true, |_| true) {
            self.chunks.tick_block(at, tick);
        }
    }

    fn lit(&self, pos: [i32; 3]) -> bool {
        self.state(pos).get(blazerod_data::properties::LIT) == Some(true)
    }
}

fn state(block: Block, properties: &[(&str, &str)]) -> BlockState {
    let set = |state: BlockState, &(name, value): &(&str, &str)| {
        state.with_property(name, value).expect("a property")
    };
    properties.iter().fold(block.default_state(), set)
}

const LAMP_AT: [i32; 3] = [1, 64, 0];
const LEVER_AT: [i32; 3] = [0, 64, 0];

fn lever() -> BlockState {
    state(Block::LEVER, &[("face", "floor")])
}

fn stone_under(pos: [i32; 3]) -> ([i32; 3], BlockState) {
    ([pos[0], pos[1] - 1, pos[2]], Block::STONE.default_state())
}

#[test]
fn a_lever_lights_a_lamp_which_goes_out_four_ticks_later() {
    let lamp = Block::REDSTONE_LAMP.default_state();
    let cells = [stone_under(LEVER_AT), (LEVER_AT, lever()), (LAMP_AT, lamp)];
    let mut circuit = Circuit::new(&cells);
    circuit.click(LEVER_AT);
    assert!(circuit.lit(LAMP_AT), "at once");
    circuit.click(LEVER_AT);
    for tick in 1..4 {
        circuit.tick();
        assert!(circuit.lit(LAMP_AT), "tick {tick}");
    }
    circuit.tick();
    assert!(!circuit.lit(LAMP_AT));
}

#[test]
fn power_goes_through_the_block_a_lever_stands_on_but_not_through_glass() {
    for (block, powered) in [(Block::STONE, true), (Block::GLASS, false)] {
        // The lamp is beside the block under the lever: two steps from the lever.
        let lamp = ([1, 63, 0], Block::REDSTONE_LAMP.default_state());
        let support = ([0, 63, 0], block.default_state());
        let mut circuit = Circuit::new(&[support, (LEVER_AT, lever()), lamp]);
        circuit.click(LEVER_AT);
        assert_eq!(circuit.lit(lamp.0), powered, "{block:?}");
    }
}

#[test]
fn a_button_lets_go_by_itself() {
    let button = state(Block::STONE_BUTTON, &[("face", "floor")]);
    let lamp = (LAMP_AT, Block::REDSTONE_LAMP.default_state());
    let mut circuit = Circuit::new(&[stone_under(LEVER_AT), (LEVER_AT, button), lamp]);
    circuit.click(LEVER_AT);
    assert!(circuit.lit(LAMP_AT));
    // 20 ticks down, then 4 for the lamp.
    for _ in 0..23 {
        circuit.tick();
    }
    assert!(circuit.lit(LAMP_AT));
    circuit.tick();
    assert!(!circuit.lit(LAMP_AT));
}

#[test]
fn a_powered_lever_which_is_broken_stops_powering_through_its_support() {
    let lamp = ([1, 63, 0], Block::REDSTONE_LAMP.default_state());
    let mut circuit = Circuit::new(&[stone_under(LEVER_AT), (LEVER_AT, lever()), lamp]);
    circuit.click(LEVER_AT);
    circuit.set(LEVER_AT, Block::AIR.default_state());
    for _ in 0..4 {
        circuit.tick();
    }
    assert!(!circuit.lit(lamp.0));
}

#[test]
fn a_block_of_redstone_lights_a_lamp_placed_or_taken_away() {
    let lamp = (LAMP_AT, Block::REDSTONE_LAMP.default_state());
    let mut circuit = Circuit::new(&[lamp]);
    circuit.set(LEVER_AT, Block::REDSTONE_BLOCK.default_state());
    assert!(circuit.lit(LAMP_AT));
    circuit.set(LEVER_AT, Block::AIR.default_state());
    for _ in 0..4 {
        circuit.tick();
    }
    assert!(!circuit.lit(LAMP_AT));
}

#[test]
fn the_edge_of_what_is_loaded_gives_no_power() {
    // The chunks go from -32 to 31.
    let lamp = [31, 64, 31];
    let mut circuit = Circuit::new(&[]);
    circuit.set(lamp, Block::REDSTONE_LAMP.default_state());
    circuit.set([31, 64, 30], Block::STONE.default_state());
    assert!(!circuit.lit(lamp));
    assert!(circuit.chunks.get(ChunkPos { x: 2, z: 2 }).is_none());
}

/// The blocks of the random circuits.
const BLOCKS: [Block; 6] = [
    Block::STONE,
    Block::GLASS,
    Block::REDSTONE_BLOCK,
    Block::LEVER,
    Block::STONE_BUTTON,
    Block::REDSTONE_LAMP,
];

fn any_state(random: &mut LegacyRandom, block: Block) -> BlockState {
    let states: Vec<BlockState> = block.states().collect();
    states[random.next_int_bounded(states.len() as i32) as usize]
}

/// A random circuit and what is done to it, then every block written by each action.
fn case(seed: u64) -> String {
    let mut random = LegacyRandom::new(seed as i64);
    let mut draw = |bound: i32| random.next_int_bounded(bound);
    let mut cells = Vec::new();
    let mut picks = Vec::new();
    for x in 0..5 {
        for y in 64..67 {
            for z in 0..4 {
                if draw(10) < 6 {
                    picks.push(([x, y, z], draw(BLOCKS.len() as i32), draw(1 << 20)));
                }
            }
        }
    }
    for (pos, block, pick) in picks {
        let states: Vec<BlockState> = BLOCKS[block as usize].states().collect();
        cells.push((pos, states[pick as usize % states.len()]));
    }
    let mut circuit = Circuit::new(&cells);
    let cell = |(pos, state): &([i32; 3], BlockState)| {
        let [x, y, z] = pos;
        format!("{x},{y},{z},{}", state.id())
    };
    let world: Vec<String> = cells.iter().map(cell).collect();
    let mut asked = Vec::new();
    let mut answers = Vec::new();
    for _ in 0..40 {
        let action = random.next_int_bounded(10);
        let pos = if !cells.is_empty() && action < 6 {
            cells[random.next_int_bounded(cells.len() as i32) as usize].0
        } else {
            [
                random.next_int_bounded(5),
                64 + random.next_int_bounded(3),
                random.next_int_bounded(4),
            ]
        };
        let [x, y, z] = pos;
        match action {
            0..4 => {
                asked.push(format!("u,{x},{y},{z}"));
                circuit.click(pos);
            }
            4..7 => {
                let block = BLOCKS[random.next_int_bounded(BLOCKS.len() as i32) as usize];
                let new = match random.next_int_bounded(3) {
                    0 => Block::AIR.default_state(),
                    _ => any_state(&mut random, block),
                };
                asked.push(format!("s,{x},{y},{z},{}", new.id()));
                circuit.set(pos, new);
            }
            _ => {
                // Some ticks, so that what waits gets its turn.
                let ticks = 1 + random.next_int_bounded(8);
                asked.push(format!("t,{ticks}"));
                for _ in 0..ticks {
                    circuit.tick();
                }
            }
        }
        let written = circuit.chunks.take_written();
        let written: Vec<String> = written.iter().map(cell).collect();
        answers.push(written.join(";"));
    }
    format!(
        "{} {} -> {}",
        world.join(";"),
        asked.join("|"),
        answers.join("|")
    )
}

#[test]
fn circuits_as_in_vanilla() {
    let lines: Vec<String> = (0..2000).map(case).collect();
    let digests = [
        0xbae4_b0af_9e9f_aabd,
        0x860e_cd44_3c4c_bf65,
        0x2d0d_e0c3_8e64_f61b,
        0xe83c_26e5_a143_195c,
        0x5732_fd50_8baf_04a8,
        0xcf3a_3f9d_68a3_60c4,
        0xa5f9_2b45_82de_5db3,
        0xf0a4_b82b_db6c_a268,
    ];
    cases::check("redstone_circuits", &lines, 250, &digests);
}
