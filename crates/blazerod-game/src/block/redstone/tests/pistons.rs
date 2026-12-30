//! Pistons: random builds against vanilla's classes, then what a move must never do.

use std::time::Instant;

use blazerod_data::{Block, BlockState, properties};
use blazerod_world::ChunkPos;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::{Circuit, dry_states, run, state, stone_under};
use crate::block::Direction;
use crate::block::cases;
use crate::block::piston::{self, DROP, RETRACT};

const BLOCKS: [Block; 14] = [
    Block::STONE,
    Block::STONE,
    Block::GLASS,
    Block::SLIME_BLOCK,
    Block::HONEY_BLOCK,
    Block::OBSIDIAN,
    Block::REDSTONE_BLOCK,
    Block::REDSTONE_BLOCK,
    Block::LEVER,
    Block::REDSTONE_WIRE,
    Block::REDSTONE_TORCH,
    Block::REDSTONE_LAMP,
    Block::OBSERVER,
    Block::OAK_TRAPDOOR,
];

/// A dozen blocks and two pistons, then what is done to them, and every block written by each
/// action.
fn case(seed: u64) -> String {
    let mut random = LegacyRandom::new(seed as i64);
    let floor = Block::STONE.default_state();
    let mut cells: Vec<([i32; 3], BlockState)> = (0..5)
        .flat_map(|x| (0..4).map(move |z| ([x, 63, z], floor)))
        .collect();
    let spot = |random: &mut LegacyRandom| {
        [
            random.next_int_bounded(5),
            64 + random.next_int_bounded(3),
            random.next_int_bounded(4),
        ]
    };
    let piston = |random: &mut LegacyRandom| {
        let block = [Block::PISTON, Block::STICKY_PISTON][random.next_int_bounded(2) as usize];
        let retracted: Vec<_> = block
            .states()
            .filter(|s| s.get(properties::EXTENDED) == Some(false))
            .collect();
        retracted[random.next_int_bounded(retracted.len() as i32) as usize]
    };
    let block = |random: &mut LegacyRandom| {
        let block = BLOCKS[random.next_int_bounded(BLOCKS.len() as i32) as usize];
        let states = dry_states(block);
        states[random.next_int_bounded(states.len() as i32) as usize]
    };
    let mut pistons = Vec::new();
    for at in 0..14 {
        let pos = spot(&mut random);
        if cells.iter().any(|&(taken, _)| taken == pos) {
            continue;
        }
        let state = if at < 3 {
            pistons.push(pos);
            piston(&mut random)
        } else {
            block(&mut random)
        };
        cells.push((pos, state));
    }
    let mut acts = Vec::new();
    for _ in 0..40 {
        let action = random.next_int_bounded(10);
        match action {
            0 | 1 => {
                let pos = cells[random.next_int_bounded(cells.len() as i32) as usize].0;
                acts.push(Act::Use(pos));
            }
            2..7 => {
                // By a piston most of the time, to power it or to stand in its way.
                let mut pos = spot(&mut random);
                if let Some(&near) = pistons.first()
                    && action < 6
                {
                    let near = pistons
                        .get(random.next_int_bounded(pistons.len() as i32) as usize)
                        .copied()
                        .unwrap_or(near);
                    let side = crate::block::Direction::ALL[random.next_int_bounded(6) as usize];
                    pos = side.from(near);
                    pos[1] = pos[1].clamp(64, 66);
                }
                let new = match random.next_int_bounded(5) {
                    0 => Block::AIR.default_state(),
                    1 => Block::REDSTONE_BLOCK.default_state(),
                    2 => piston(&mut random),
                    _ => block(&mut random),
                };
                acts.push(Act::Set(pos, new));
            }
            _ => {
                // One or two most of the time: pulses shorter than a move.
                let ticks = 1 + random.next_int_bounded(if action == 9 { 6 } else { 2 });
                acts.push(Act::Tick(ticks));
            }
        }
    }
    play(&cells, &acts)
}

enum Act {
    Use([i32; 3]),
    Set([i32; 3], BlockState),
    Tick(i32),
}

/// What is asked of a build, and every block written by each action.
fn play(cells: &[([i32; 3], BlockState)], acts: &[Act]) -> String {
    let mut circuit = Circuit::new(cells);
    let cell = |(pos, state): &([i32; 3], BlockState)| {
        let [x, y, z] = pos;
        format!("{x},{y},{z},{}", state.id())
    };
    let world: Vec<String> = cells.iter().map(cell).collect();
    let mut asked = Vec::new();
    let mut answers = Vec::new();
    for act in acts {
        match *act {
            Act::Use(pos) => {
                let [x, y, z] = pos;
                asked.push(format!("u,{x},{y},{z}"));
                circuit.click(pos);
            }
            Act::Set(pos, new) => {
                let [x, y, z] = pos;
                asked.push(format!("s,{x},{y},{z},{}", new.id()));
                circuit.set(pos, new);
            }
            Act::Tick(ticks) => {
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

/// Slime at these, stone at those: two columns of the move run into each other.
const MEETING: ([[i32; 3]; 5], [[i32; 3]; 2]) = (
    [[1, 64, 0], [1, 64, 1], [1, 65, 1], [2, 65, 0], [3, 64, 0]],
    [[1, 65, 0], [2, 65, 1]],
);

fn meeting() -> Vec<([i32; 3], BlockState)> {
    let piston = state(Block::PISTON, &[("facing", "east")]);
    let mut cells = vec![stone_under(PISTON), (PISTON, piston)];
    let (slime, stone) = MEETING;
    let slime = slime.map(|p| (p, Block::SLIME_BLOCK.default_state()));
    cells.extend(slime);
    cells.extend(stone.map(|p| (p, Block::STONE.default_state())));
    cells
}

/// One piston before a box packed with slime, honey and stone, pushed out and drawn back.
fn colliding_case(seed: u64) -> String {
    let mut random = LegacyRandom::new(seed as i64);
    let kinds = [
        Block::SLIME_BLOCK,
        Block::SLIME_BLOCK,
        Block::SLIME_BLOCK,
        Block::HONEY_BLOCK,
        Block::HONEY_BLOCK,
        Block::STONE,
        Block::STONE,
        Block::GLASS,
    ];
    let block = [Block::PISTON, Block::STICKY_PISTON][random.next_int_bounded(2) as usize];
    let base = [0, 64, random.next_int_bounded(3)];
    let power = [-1, 64, base[2]];
    let mut cells = vec![(base, state(block, &[("facing", "east")]))];
    for x in 1..4 {
        for y in 64..66 {
            for z in 0..3 {
                // The block in front and the one above it are always there: two columns to run
                // into each other.
                let front = x == 1 && z == base[2];
                if front || random.next_int_bounded(4) < 3 {
                    let kind = kinds[random.next_int_bounded(kinds.len() as i32) as usize];
                    cells.push(([x, y, z], kind.default_state()));
                }
            }
        }
    }
    play(&cells, &strokes(power))
}

fn strokes(power: [i32; 3]) -> Vec<Act> {
    let on = Block::REDSTONE_BLOCK.default_state();
    let off = Block::AIR.default_state();
    let once = |state| [Act::Set(power, state), Act::Tick(3)];
    [on, off, on, off].into_iter().flat_map(once).collect()
}

#[test]
fn two_columns_which_run_into_each_other_are_ordered_as_in_vanilla() {
    let circuit = Circuit::new(&meeting());
    let moves = circuit.chunks.resolve(PISTON, Direction::East, true);
    let moves = moves.expect("they move");
    let order = [
        [1, 64, 0],
        [1, 65, 0],
        [2, 65, 0],
        [1, 64, 1],
        [1, 65, 1],
        [2, 65, 1],
    ];
    assert_eq!(moves.push, order);
    assert_eq!(moves.destroy, [] as [[i32; 3]; 0]);
}

/// Fewer than these, and the comparison has stopped seeing what it is there for.
const MET: u32 = 100;
const ADDED: u32 = 15;

#[test]
fn colliding_columns_as_in_vanilla() {
    piston::MET.set(0);
    piston::ADDED.set(0);
    let mut lines = vec![play(&meeting(), &strokes(POWER))];
    lines.extend((1..2000).map(colliding_case));
    let (met, added) = (piston::MET.get(), piston::ADDED.get());
    assert!(met >= MET && added >= ADDED, "{met} {added}");
    let digests = [
        0x4a22_5617_fa1b_ae0e,
        0x3785_c2de_983a_2906,
        0xb5d1_eb5e_4981_c760,
        0x7790_e1b5_5a75_d227,
        0x88a1_4dac_6ce8_b4c4,
        0x027a_2452_2386_7b72,
        0xb8a7_55db_8201_b831,
        0x41b5_7f4b_38f4_f7c0,
    ];
    cases::check("piston_collisions", &lines, 250, &digests);
}

#[test]
fn pistons_as_in_vanilla() {
    let lines: Vec<String> = (0..2000).map(case).collect();
    let digests = [
        0xf0aa_4f18_bbbe_b1cb,
        0xf7a0_8b72_1552_b716,
        0x21e1_997c_6f2d_3812,
        0xce45_6dd6_06ef_f406,
        0xc9e3_d79d_1259_1edb,
        0xbe4a_b18b_7311_3156,
        0xd9fd_7fb6_3881_7977,
        0xd627_b98a_2330_8880,
    ];
    cases::check("piston_circuits", &lines, 250, &digests);
}

const PISTON: [i32; 3] = [0, 64, 0];
const POWER: [i32; 3] = [-1, 64, 0];

/// A piston which faces east, on a floor, with `ahead` in line in front of it.
fn line(block: Block, ahead: &[Block]) -> Circuit {
    let piston = state(block, &[("facing", "east")]);
    let mut cells = vec![stone_under(PISTON), (PISTON, piston)];
    for (x, &block) in (1..).zip(ahead) {
        cells.push(([x, 64, 0], block.default_state()));
    }
    Circuit::new(&cells)
}

fn power(circuit: &mut Circuit, on: bool) {
    let block = if on {
        Block::REDSTONE_BLOCK
    } else {
        Block::AIR
    };
    circuit.set(POWER, block.default_state());
}

fn at(circuit: &Circuit, x: i32) -> Block {
    circuit.state([x, 64, 0]).block()
}

/// The blocks of `block` in the world, those still on their way included.
fn count(circuit: &Circuit, block: Block) -> usize {
    let cells = (-8..24).flat_map(|x| (-4..5).map(move |z| (x, z)));
    let cells = cells.flat_map(|(x, z)| (60..70).map(move |y| [x, y, z]));
    cells
        .filter(|&pos| {
            let moving = circuit.chunks.moving(pos);
            circuit.state(pos).block() == block
                || moving.is_some_and(|moving| moving.carried.block() == block)
        })
        .count()
}

#[test]
fn a_piston_pushes_in_three_ticks_and_draws_its_head_back() {
    let mut circuit = line(Block::PISTON, &[Block::STONE]);
    power(&mut circuit, true);
    for _ in 0..2 {
        circuit.tick();
        assert_eq!(at(&circuit, 2), Block::MOVING_PISTON);
    }
    circuit.tick();
    assert_eq!(
        [at(&circuit, 1), at(&circuit, 2)],
        [Block::PISTON_HEAD, Block::STONE]
    );
    power(&mut circuit, false);
    run(&mut circuit, 3);
    assert_eq!(
        [at(&circuit, 0), at(&circuit, 1), at(&circuit, 2)],
        [Block::PISTON, Block::AIR, Block::STONE]
    );
}

#[test]
fn twelve_blocks_move_and_thirteen_do_not() {
    for (length, moves) in [(12, true), (13, false)] {
        let mut circuit = line(Block::PISTON, &vec![Block::STONE; length]);
        power(&mut circuit, true);
        run(&mut circuit, 3);
        let end = length as i32 + 1;
        assert_eq!(at(&circuit, end) == Block::STONE, moves, "{length}");
        assert_eq!(count(&circuit, Block::STONE), length + 1);
    }
}

#[test]
fn what_holds_items_and_what_cannot_be_moved_stops_a_piston() {
    for block in [
        Block::BARREL,
        Block::CHEST,
        Block::FURNACE,
        Block::HOPPER,
        Block::SHULKER_BOX,
        Block::OBSIDIAN,
        Block::BEDROCK,
        Block::ENDER_CHEST,
    ] {
        let mut circuit = line(Block::STICKY_PISTON, &[Block::STONE, block]);
        power(&mut circuit, true);
        run(&mut circuit, 3);
        // A shulker box pops instead.
        let stays = block != Block::SHULKER_BOX;
        assert_eq!(at(&circuit, 2) == block, stays, "{block:?}");
        assert_eq!(at(&circuit, 1) == Block::STONE, stays, "{block:?}");
    }
}

#[test]
fn a_piston_breaks_what_pops_and_it_drops() {
    let mut circuit = line(Block::PISTON, &[Block::STONE, Block::TORCH]);
    circuit.set([2, 63, 0], Block::STONE.default_state());
    circuit.set([2, 64, 0], Block::TORCH.default_state());
    power(&mut circuit, true);
    run(&mut circuit, 3);
    assert_eq!(at(&circuit, 2), Block::STONE);
    let dropped: Vec<_> = circuit
        .chunks
        .soaked
        .iter()
        .map(|&(pos, s)| (pos, s.block()))
        .collect();
    assert_eq!(dropped, [([2, 64, 0], Block::TORCH)]);
}

#[test]
fn a_sticky_piston_pulls_its_block_back_and_leaves_it_after_a_short_pulse() {
    let mut circuit = line(Block::STICKY_PISTON, &[Block::STONE]);
    power(&mut circuit, true);
    run(&mut circuit, 3);
    // What clients are told: a whole stroke retracts, a short pulse drops.
    let asked = |circuit: &Circuit| {
        let events = circuit.chunks.piston_events.iter();
        events.map(|event| event.2).collect::<Vec<_>>()
    };
    power(&mut circuit, false);
    assert_eq!(asked(&circuit), [RETRACT]);
    run(&mut circuit, 3);
    assert_eq!(at(&circuit, 1), Block::STONE);
    power(&mut circuit, true);
    circuit.tick();
    power(&mut circuit, false);
    assert_eq!(asked(&circuit), [DROP]);
    run(&mut circuit, 3);
    assert_eq!(
        [at(&circuit, 1), at(&circuit, 2)],
        [Block::AIR, Block::STONE]
    );
    assert_eq!(count(&circuit, Block::STONE), 2);
}

#[test]
fn slime_drags_what_is_beside_it_but_not_honey() {
    for (beside, dragged) in [(Block::STONE, true), (Block::HONEY_BLOCK, false)] {
        let mut circuit = line(Block::PISTON, &[Block::SLIME_BLOCK]);
        circuit.set([1, 64, 1], beside.default_state());
        power(&mut circuit, true);
        run(&mut circuit, 3);
        assert_eq!(
            circuit.state([2, 64, 1]).block() == beside,
            dragged,
            "{beside:?}"
        );
    }
}

#[test]
fn power_above_reaches_a_piston_only_once_it_is_updated() {
    let mut circuit = line(Block::PISTON, &[]);
    // Above and behind: two blocks away, its updates do not reach the piston.
    circuit.set([-1, 65, 0], Block::REDSTONE_BLOCK.default_state());
    run(&mut circuit, 3);
    assert_eq!(at(&circuit, 1), Block::AIR);
    circuit.set([0, 64, 1], Block::STONE.default_state());
    run(&mut circuit, 3);
    assert_eq!(at(&circuit, 1), Block::PISTON_HEAD);
}

#[test]
fn a_head_and_its_piston_break_together() {
    for gone in [0, 1] {
        let mut circuit = line(Block::PISTON, &[]);
        power(&mut circuit, true);
        run(&mut circuit, 3);
        circuit.set([gone, 64, 0], Block::AIR.default_state());
        assert_eq!([at(&circuit, 0), at(&circuit, 1)], [Block::AIR, Block::AIR]);
    }
}

#[test]
fn two_pistons_which_want_the_same_block_neither_double_nor_lose_it() {
    let west = state(Block::PISTON, &[("facing", "west")]);
    let mut circuit = line(Block::PISTON, &[]);
    circuit.set([2, 64, 0], west);
    circuit.set([1, 64, 0], Block::STONE.default_state());
    let before = count(&circuit, Block::STONE);
    // Both powered before the block events of the tick run.
    power(&mut circuit, true);
    circuit.set([3, 64, 0], Block::REDSTONE_BLOCK.default_state());
    for _ in 0..4 {
        circuit.tick();
        assert_eq!(count(&circuit, Block::STONE), before);
    }
}

#[test]
fn nothing_is_pushed_out_of_the_loaded_world_or_past_its_border() {
    // The chunks go from -32 to 31.
    let piston = state(Block::PISTON, &[("facing", "east")]);
    let stone = Block::STONE.default_state();
    for (x, border) in [(30, None), (4, Some([-8.0, -8.0, 5.0, 8.0]))] {
        let mut circuit = Circuit::new(&[([x, 64, 0], piston), ([x + 1, 64, 0], stone)]);
        circuit.chunks.border = border;
        circuit.set([x - 1, 64, 0], Block::REDSTONE_BLOCK.default_state());
        run(&mut circuit, 3);
        assert_eq!(circuit.state([x + 1, 64, 0]), stone, "{x}");
        assert!(circuit.state([x, 64, 0]).get(properties::EXTENDED) == Some(false));
    }
}

#[test]
fn a_piston_whose_head_is_in_a_chunk_which_is_away_waits_for_it() {
    // Its head is the first block of the next chunk.
    let piston = state(Block::PISTON, &[("facing", "east")]);
    let mut circuit = Circuit::new(&[([15, 64, 0], piston)]);
    circuit.set([14, 64, 0], Block::REDSTONE_BLOCK.default_state());
    run(&mut circuit, 3);
    let next = ChunkPos { x: 1, z: 0 };
    circuit.chunks.want(next, false);
    circuit.set([14, 64, 0], Block::AIR.default_state());
    run(&mut circuit, 3);
    assert!(circuit.state([15, 64, 0]).get(properties::EXTENDED) == Some(true));
}

/// Whether the block at `pos` is an observer in its pulse.
fn pulses(circuit: &Circuit, pos: [i32; 3]) -> bool {
    let state = circuit.state(pos);
    state.block() == Block::OBSERVER && state.get(properties::POWERED) == Some(true)
}

#[test]
fn an_observer_sees_a_block_which_a_piston_moved() {
    let mut circuit = line(Block::PISTON, &[Block::STONE]);
    let above = [2, 65, 0];
    circuit.set(above, state(Block::OBSERVER, &[("facing", "down")]));
    run(&mut circuit, 4);
    assert!(!pulses(&circuit, above));
    power(&mut circuit, true);
    let pulsed: Vec<_> = (1..=7)
        .filter(|_| {
            circuit.tick();
            pulses(&circuit, above)
        })
        .collect();
    assert_eq!(pulsed.len(), 2, "{pulsed:?}");
}

#[test]
fn a_moved_observer_pulses_where_it_arrives() {
    let mut circuit = line(Block::PISTON, &[]);
    let observer = state(Block::OBSERVER, &[("facing", "up")]);
    circuit.set([1, 64, 0], observer);
    run(&mut circuit, 4);
    assert!(!pulses(&circuit, [1, 64, 0]));
    power(&mut circuit, true);
    run(&mut circuit, 3);
    assert_eq!(at(&circuit, 2), Block::OBSERVER);
    run(&mut circuit, 2);
    assert!(pulses(&circuit, [2, 64, 0]));
    run(&mut circuit, 2);
    assert!(!pulses(&circuit, [2, 64, 0]));
}

#[test]
fn a_block_arrives_without_its_water() {
    let wet = state(Block::OAK_STAIRS, &[("waterlogged", "true")]);
    let mut circuit = line(Block::PISTON, &[]);
    circuit.set([1, 64, 0], wet);
    power(&mut circuit, true);
    run(&mut circuit, 4);
    let there = circuit.state([2, 64, 0]);
    assert_eq!(there.block(), Block::OAK_STAIRS);
    assert_eq!(there.get(properties::WATERLOGGED), Some(false));
}

#[test]
fn nothing_is_pushed_out_of_the_world_below_or_above() {
    // The test world is from -64 to 319.
    for (y, step, facing) in [(-62, -1, "down"), (317, 1, "up")] {
        let piston = state(Block::PISTON, &[("facing", facing)]);
        let stone = Block::STONE.default_state();
        let block = [0, y + step, 0];
        let edge = [0, y + 2 * step, 0];
        let mut circuit = Circuit::new(&[([0, y, 0], piston), (block, stone), (edge, stone)]);
        circuit.set([1, y, 0], Block::REDSTONE_BLOCK.default_state());
        run(&mut circuit, 4);
        assert_eq!(circuit.state(block), stone, "{facing}");
        assert_eq!(circuit.state(edge), stone, "{facing}");
    }
}

#[test]
fn a_move_survives_its_chunk_being_unloaded_or_saved_and_loaded_again() {
    let chunk = ChunkPos { x: 0, z: 0 };
    for unload in [false, true] {
        let mut circuit = line(Block::PISTON, &[Block::STONE, Block::GLASS]);
        power(&mut circuit, true);
        circuit.tick();
        // What the file holds: after an unload, or in a server which stops dead here.
        let written = if unload {
            circuit.chunks.want(chunk, false);
            let unloaded = circuit.chunks.take_unloaded();
            unloaded.into_iter().find(|c| c.chunk.pos() == chunk)
        } else {
            let written = circuit.chunks.take_changed(Instant::now());
            let written = written.into_iter().find(|c| c.chunk.pos() == chunk);
            circuit.chunks.want(chunk, false);
            written
        };
        circuit.chunks.want(chunk, true);
        circuit.chunks.insert(chunk, Ok(written.expect("written")));
        run(&mut circuit, 4);
        assert_eq!(
            [at(&circuit, 1), at(&circuit, 2), at(&circuit, 3)],
            [Block::PISTON_HEAD, Block::STONE, Block::GLASS],
            "{unload}"
        );
        assert_eq!(count(&circuit, Block::GLASS), 1);
    }
}

/// `cargo test --release -p blazerod-game --lib cost_of_pistons -- --ignored --nocapture`.
///
/// 1,024 sticky pistons, each with a block, all switched on then off.
#[test]
#[ignore = "benchmark"]
fn cost_of_pistons() {
    // A power source behind each, its piston, the block, and a free cell.
    let cells: Vec<[i32; 3]> = (0..1024)
        .map(|at| [at % 8 * 4 - 16, 64 + at / 256 * 2, at / 8 % 32 - 16])
        .collect();
    let piston = state(Block::STICKY_PISTON, &[("facing", "east")]);
    let mut placed = Vec::new();
    for &[x, y, z] in &cells {
        placed.push(([x + 1, y, z], piston));
        placed.push(([x + 2, y, z], Block::STONE.default_state()));
    }
    let mut circuit = Circuit::new(&placed);
    let mut worst = [std::time::Duration::ZERO; 2];
    for turn in 0..20 {
        let power = if turn % 2 == 0 {
            Block::REDSTONE_BLOCK
        } else {
            Block::AIR
        };
        let start = Instant::now();
        for &pos in &cells {
            circuit.set(pos, power.default_state());
        }
        worst[0] = worst[0].max(start.elapsed());
        for _ in 0..3 {
            let start = Instant::now();
            circuit.tick();
            worst[1] = worst[1].max(start.elapsed());
        }
        circuit.chunks.take_written();
        circuit.chunks.block_changes.clear();
    }
    let back = cells
        .iter()
        .all(|&[x, y, z]| circuit.state([x + 2, y, z]).block() == Block::STONE);
    assert!(back);
    println!(
        "switching 1,024 pistons {:?}, the slowest tick {:?}",
        worst[0], worst[1]
    );
}
