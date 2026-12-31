//! Circuits run through the server's own entry points. The digests of `circuits_as_in_vanilla`
//! come from vanilla 26.4.1: its blocks on a fake level with its `CollectingNeighborUpdater` and
//! `LevelTicks`, given the cases this test writes (`block/cases.rs`).

use blazerod_data::{Block, BlockState, properties, properties::Side};
use blazerod_world::ChunkPos;
use blazerod_world::ticks::NORMAL_PRIORITY;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::block::{cases, used};
use crate::collision::BlockView;
use crate::fluid::tests::{chunks_to, put};
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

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
        if self.chunks.use_redstone(pos) {
        } else if let Some(used) = used(self.state(pos), 0.0) {
            self.chunks.write_used(pos, &used);
        }
    }

    fn set(&mut self, pos: [i32; 3], state: BlockState) {
        self.chunks.change_block(pos, state, UPDATE_ALL);
    }

    fn tick(&mut self) {
        self.time += 1;
        self.chunks.time = self.time;
        self.chunks.handling_tick = true;
        for (at, tick) in self.chunks.due_ticks(self.time, |_| true, |_| true) {
            self.chunks.tick_block(at, tick);
        }
        // `runBlockEvents`: in order, an equal event once, then the block entities.
        let mut queue = Vec::new();
        for asked in std::mem::take(&mut self.chunks.asked_events) {
            if !queue.contains(&asked) {
                queue.push(asked);
            }
        }
        while let Some(&(pos, block, action, parameter)) = queue.first() {
            if self.state(pos).block() == block {
                self.chunks.piston_event(pos, action, parameter);
            }
            queue.remove(0);
            for asked in std::mem::take(&mut self.chunks.asked_events) {
                if !queue.contains(&asked) {
                    queue.push(asked);
                }
            }
        }
        self.chunks.handling_tick = false;
        self.chunks.tick_pistons(|_| true);
    }

    fn lit(&self, pos: [i32; 3]) -> bool {
        self.state(pos).get(properties::LIT) == Some(true)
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

/// Wire on stone from `x = 0` to `end`, not included.
fn line(end: i32) -> Vec<([i32; 3], BlockState)> {
    let dust = Block::REDSTONE_WIRE.default_state();
    let dust = dust.with_property("west", "side").expect("a side");
    let dust = dust.with_property("east", "side").expect("a side");
    let cell = |x| {
        [
            ([x, 63, 0], Block::STONE.default_state()),
            ([x, 64, 0], dust),
        ]
    };
    (0..end).flat_map(cell).collect()
}

fn power(circuit: &Circuit, pos: [i32; 3]) -> u8 {
    let power = circuit.state(pos).get(blazerod_data::properties::POWER);
    power.expect("wire")
}

#[test]
fn wire_loses_one_of_its_power_at_each_block() {
    let mut circuit = Circuit::new(&line(20));
    circuit.set([-1, 64, 0], Block::REDSTONE_BLOCK.default_state());
    for x in 0..20 {
        let expected = 15_u8.saturating_sub(x as u8);
        assert_eq!(power(&circuit, [x, 64, 0]), expected, "at {x}");
    }
    circuit.set([-1, 64, 0], Block::AIR.default_state());
    assert!((0..20).all(|x| power(&circuit, [x, 64, 0]) == 0));
}

#[test]
fn wire_whose_support_goes_drops() {
    let mut circuit = Circuit::new(&line(1));
    circuit.set([0, 63, 0], Block::AIR.default_state());
    assert!(circuit.state([0, 64, 0]).air());
}

#[test]
fn wire_alone_turns_between_a_cross_and_a_dot_under_the_hand() {
    let stone = stone_under(LEVER_AT);
    let mut circuit = Circuit::new(&[stone]);
    circuit.set(LEVER_AT, super::wire::placed(&circuit.chunks, LEVER_AT));
    let cross = circuit.state(LEVER_AT);
    circuit.click(LEVER_AT);
    let dot = circuit.state(LEVER_AT);
    assert_eq!(dot, Block::REDSTONE_WIRE.default_state());
    circuit.click(LEVER_AT);
    assert_eq!(circuit.state(LEVER_AT), cross);
}

/// A torch on the side of a stone, a lever on top of the stone.
fn inverter() -> Circuit {
    let torch = state(Block::REDSTONE_WALL_TORCH, &[("facing", "east")]);
    let stone = ([0, 64, 0], Block::STONE.default_state());
    let lever = ([0, 65, 0], lever());
    Circuit::new(&[stone, lever, ([1, 64, 0], torch)])
}

#[test]
fn a_torch_goes_out_two_ticks_after_its_support_is_powered() {
    let mut circuit = inverter();
    for powered in [true, false] {
        circuit.click([0, 65, 0]);
        circuit.tick();
        assert_eq!(circuit.lit([1, 64, 0]), powered);
        circuit.tick();
        assert_eq!(circuit.lit([1, 64, 0]), !powered);
    }
}

#[test]
fn a_torch_toggled_eight_times_in_sixty_ticks_burns_out_and_comes_back() {
    let mut circuit = inverter();
    let toggle = |circuit: &mut Circuit| {
        circuit.click([0, 65, 0]);
        circuit.tick();
        circuit.tick();
    };
    // Out seven times and lit again: the eighth time out is the last.
    for _ in 0..15 {
        toggle(&mut circuit);
    }
    assert!(!circuit.lit([1, 64, 0]));
    toggle(&mut circuit);
    assert!(!circuit.lit([1, 64, 0]), "burnt out");
    assert_eq!(circuit.chunks.level_events, [([1, 64, 0], 1502, 0)]);
    for _ in 0..170 {
        circuit.tick();
    }
    assert!(circuit.lit([1, 64, 0]), "came back");
}

const TORCH_AT: [i32; 3] = [1, 64, 0];
const SWITCH_AT: [i32; 3] = [0, 65, 0];

fn run(circuit: &mut Circuit, ticks: i64) {
    for _ in 0..ticks {
        circuit.tick();
    }
}

#[test]
fn a_torch_remembers_its_toggles_for_sixty_ticks() {
    // The torch goes out every other toggle: the eighth time `wait` ticks after the first.
    for (wait, burns) in [(60, true), (61, false)] {
        let mut circuit = inverter();
        circuit.click(SWITCH_AT);
        run(&mut circuit, 2);
        let first = circuit.time;
        for _ in 0..6 {
            circuit.click(SWITCH_AT);
            run(&mut circuit, 2);
            circuit.click(SWITCH_AT);
            run(&mut circuit, 2);
        }
        circuit.click(SWITCH_AT);
        run(&mut circuit, 2);
        let now = circuit.time;
        run(&mut circuit, first + wait - 2 - now);
        circuit.click(SWITCH_AT);
        run(&mut circuit, 2);
        assert_eq!(!circuit.chunks.level_events.is_empty(), burns, "{wait}");
    }
}

#[test]
fn a_burnt_out_torch_waits_a_hundred_and_sixty_ticks() {
    let mut circuit = inverter();
    for _ in 0..7 {
        circuit.click(SWITCH_AT);
        run(&mut circuit, 2);
        circuit.click(SWITCH_AT);
        run(&mut circuit, 2);
    }
    circuit.click(SWITCH_AT);
    run(&mut circuit, 2);
    // Unpowered at once: nothing but the long wait lights it.
    circuit.click(SWITCH_AT);
    run(&mut circuit, 159);
    assert!(!circuit.lit(TORCH_AT));
    run(&mut circuit, 1);
    assert!(circuit.lit(TORCH_AT));
}

#[test]
fn each_torch_counts_its_own_toggles() {
    let mut circuit = inverter();
    let other = [-1, 64, 0];
    circuit.set(
        other,
        state(Block::REDSTONE_WALL_TORCH, &[("facing", "west")]),
    );
    for _ in 0..7 {
        circuit.click(SWITCH_AT);
        run(&mut circuit, 2);
        circuit.click(SWITCH_AT);
        run(&mut circuit, 2);
    }
    assert!(circuit.lit(TORCH_AT) && circuit.lit(other));
}

#[test]
fn a_torch_which_powers_itself_goes_on_until_it_burns_out() {
    let torch = state(Block::REDSTONE_WALL_TORCH, &[("facing", "east")]);
    let stone = Block::STONE.default_state();
    let cells = [([0, 64, 0], stone), (TORCH_AT, torch), ([1, 65, 0], stone)];
    let mut circuit = Circuit::new(&cells);
    let wire = super::wire::placed(&circuit.chunks, SWITCH_AT);
    circuit.set(SWITCH_AT, wire);
    run(&mut circuit, 40);
    assert!(!circuit.lit(TORCH_AT));
    assert_eq!(circuit.chunks.level_events, [(TORCH_AT, 1502, 0)]);
}

#[test]
fn a_torch_about_to_tick_asks_for_no_other_tick() {
    let mut circuit = inverter();
    circuit.click(SWITCH_AT);
    circuit.tick();
    let due = circuit.chunks.due_ticks(2, |_| true, |_| true);
    assert_eq!(due.len(), 1);
    // Told again before its turn that its support is powered while it is lit.
    circuit.chunks.update_neighbors([0, 64, 0], Block::STONE);
    let block = Block::REDSTONE_WALL_TORCH;
    assert!(!circuit.chunks.awaits_tick(TORCH_AT, block));
}

/// The blocks of the random circuits, wire twice as often as the others.
const BLOCKS: [Block; 25] = [
    Block::REDSTONE_TORCH,
    Block::REDSTONE_WALL_TORCH,
    Block::REDSTONE_WIRE,
    Block::REDSTONE_WIRE,
    Block::STONE,
    Block::GLASS,
    Block::REDSTONE_BLOCK,
    Block::LEVER,
    Block::STONE_BUTTON,
    Block::REDSTONE_LAMP,
    Block::OAK_TRAPDOOR,
    Block::OAK_FENCE_GATE,
    Block::STONE_PRESSURE_PLATE,
    Block::LIGHT_WEIGHTED_PRESSURE_PLATE,
    Block::REPEATER,
    Block::REPEATER,
    Block::REPEATER,
    Block::COMPARATOR,
    Block::COMPARATOR,
    Block::COMPARATOR,
    Block::COMPOSTER,
    Block::WATER_CAULDRON,
    Block::OBSERVER,
    Block::OBSERVER,
    Block::OBSERVER,
];

/// The states of `block` out of water, which is not part of these circuits.
fn dry_states(block: Block) -> Vec<BlockState> {
    let dry = |state: &BlockState| state.get(properties::WATERLOGGED) != Some(true);
    // A composter at 7 fills by itself a second later, which is not part of them either.
    let filling = |state: &BlockState| {
        state.block() == Block::COMPOSTER && state.get(properties::LEVEL) == Some(7)
    };
    block.states().filter(|s| dry(s) && !filling(s)).collect()
}

fn any_state(random: &mut LegacyRandom, block: Block) -> BlockState {
    let states = dry_states(block);
    states[random.next_int_bounded(states.len() as i32) as usize]
}

/// A random circuit and what is done to it, then every block written by each action.
fn case(seed: u64) -> String {
    let mut random = LegacyRandom::new(seed as i64);
    let mut draw = |bound: i32| random.next_int_bounded(bound);
    // A floor for wire to stand on.
    let floor = Block::STONE.default_state();
    let mut cells: Vec<([i32; 3], BlockState)> = (0..5)
        .flat_map(|x| (0..4).map(move |z| ([x, 63, z], floor)))
        .collect();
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
        let states = dry_states(BLOCKS[block as usize]);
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
        0x9471_4ea7_94e8_ce25,
        0x3289_46fa_9a89_0abb,
        0xe591_ab37_5593_fc9e,
        0x2f76_6148_7bb5_6465,
        0x8d25_e5ad_62c4_960e,
        0x38c0_384f_6766_a342,
        0x11a4_9222_84dd_bba6,
        0x6de0_eb93_6389_1cbe,
    ];
    cases::check("redstone_circuits", &lines, 250, &digests);
}

/// How dust at [`LEVER_AT`], on stone and beside a block of redstone to the north, joins east,
/// where `others` are.
fn east_arm(others: &[([i32; 3], BlockState)]) -> Option<Side> {
    let power = ([0, 64, -1], Block::REDSTONE_BLOCK.default_state());
    let mut cells = vec![stone_under(LEVER_AT), power];
    cells.extend_from_slice(others);
    let circuit = Circuit::new(&cells);
    let dust = super::wire::placed(&circuit.chunks, LEVER_AT);
    dust.get(properties::EAST_SIDE)
}

#[test]
fn dust_joins_a_repeater_at_its_ends_and_an_observer_at_its_back() {
    for (block, facing, joined) in [
        (Block::REPEATER, "east", Side::Side),
        (Block::REPEATER, "west", Side::Side),
        (Block::REPEATER, "north", Side::None),
        (Block::OBSERVER, "east", Side::Side),
        (Block::OBSERVER, "west", Side::None),
        (Block::OBSERVER, "north", Side::None),
    ] {
        let beside = ([1, 64, 0], state(block, &[("facing", facing)]));
        assert_eq!(east_arm(&[beside]), Some(joined), "{block:?} {facing}");
    }
}

#[test]
fn dust_climbs_a_step_and_lies_flat_against_one_without_a_full_side() {
    let dust = ([1, 65, 0], Block::REDSTONE_WIRE.default_state());
    for (step, arm) in [
        (Block::STONE.default_state(), Side::Up),
        (state(Block::OAK_SLAB, &[("type", "top")]), Side::Side),
        (Block::OAK_TRAPDOOR.default_state(), Side::Side),
        // Nothing to stand on: no step.
        (Block::OAK_SLAB.default_state(), Side::None),
    ] {
        assert_eq!(east_arm(&[([1, 64, 0], step), dust]), Some(arm), "{step:?}");
    }
}

/// A door on [`LEVER_AT`]'s floor, two blocks high.
fn door_at(block: Block, x: i32) -> [([i32; 3], BlockState); 3] {
    [
        stone_under([x, 64, 0]),
        ([x, 64, 0], state(block, &[("half", "lower")])),
        ([x, 65, 0], state(block, &[("half", "upper")])),
    ]
}

/// Whether the block at `pos` is open and powered.
fn opened(circuit: &Circuit, pos: [i32; 3]) -> (bool, bool) {
    let state = circuit.state(pos);
    let on = |property| state.get(property) == Some(true);
    (on(properties::OPEN), on(properties::POWERED))
}

#[test]
fn power_on_either_half_opens_a_door_and_its_loss_closes_it() {
    for y in [64, 65] {
        let mut circuit = Circuit::new(&door_at(Block::IRON_DOOR, 1));
        let beside = [0, y, 0];
        circuit.set(beside, Block::REDSTONE_BLOCK.default_state());
        for half in [[1, 64, 0], [1, 65, 0]] {
            assert_eq!(opened(&circuit, half), (true, true), "{y} {half:?}");
        }
        circuit.set(beside, Block::AIR.default_state());
        for half in [[1, 64, 0], [1, 65, 0]] {
            assert_eq!(opened(&circuit, half), (false, false), "{y} {half:?}");
        }
    }
}

#[test]
fn a_door_does_not_listen_to_a_door_of_its_own_kind() {
    let door = [1, 64, 0];
    for (teller, opens) in [(Block::OAK_DOOR, false), (Block::IRON_DOOR, true)] {
        let mut cells = door_at(Block::OAK_DOOR, 1).to_vec();
        // Power it has not heard of yet.
        cells.push(([2, 64, 0], Block::REDSTONE_BLOCK.default_state()));
        let mut circuit = Circuit::new(&cells);
        circuit.chunks.update_neighbors([0, 64, 0], teller);
        assert_eq!(opened(&circuit, door), (opens, opens), "{teller:?}");
    }
}

#[test]
fn what_opens_by_power_is_heard_once_each_time_it_turns() {
    for block in [Block::OAK_DOOR, Block::OAK_TRAPDOOR, Block::OAK_FENCE_GATE] {
        let at = [1, 64, 0];
        let mut cells = vec![stone_under(at), (at, block.default_state())];
        if block == Block::OAK_DOOR {
            cells = door_at(block, 1).to_vec();
        }
        let mut circuit = Circuit::new(&cells);
        let sounds = block.opening().expect("it opens");
        let beside = [0, 64, 0];
        for (power, sound) in [
            (Block::REDSTONE_BLOCK, sounds.open),
            (Block::AIR, sounds.close),
        ] {
            circuit.set(beside, power.default_state());
            let heard = std::mem::take(&mut circuit.chunks.sounds);
            assert_eq!(heard, [(at, sound)], "{block:?}");
        }
        // Opened by hand, power which comes turns nothing and says nothing.
        circuit.click(at);
        circuit.set(beside, Block::REDSTONE_BLOCK.default_state());
        assert_eq!(circuit.chunks.sounds, [], "{block:?}");
        assert_eq!(opened(&circuit, at), (true, true), "{block:?}");
    }
}

#[test]
fn a_waterlogged_trapdoor_which_turns_asks_for_its_water_tick() {
    let at = [1, 64, 0];
    let wet = state(Block::OAK_TRAPDOOR, &[("waterlogged", "true")]);
    let source = ([0, 64, 0], Block::REDSTONE_BLOCK.default_state());
    let mut circuit = Circuit::new(&[(at, wet), source]);
    let asked = |circuit: &Circuit| {
        let saved = circuit.chunks.fluid_ticks.saved(ChunkPos { x: 0, z: 0 });
        saved.iter().any(|tick| tick.pos == at)
    };
    assert!(!asked(&circuit));
    // Told of the power without a change of shape beside it, which would ask for the tick too.
    circuit
        .chunks
        .update_neighbors(source.0, Block::REDSTONE_BLOCK);
    assert_eq!(opened(&circuit, at), (true, true));
    assert!(asked(&circuit));
}

#[test]
fn every_toggle_older_than_sixty_ticks_is_forgotten_at_once() {
    let mut circuit = inverter();
    // Another torch, whose one toggle is older than all of the first one's.
    let other = state(Block::REDSTONE_WALL_TORCH, &[("facing", "east")]);
    circuit.set([3, 64, 0], Block::STONE.default_state());
    circuit.set([4, 64, 0], other);
    circuit.set([3, 65, 0], lever());
    circuit.click([3, 65, 0]);
    run(&mut circuit, 2);
    for _ in 0..15 {
        circuit.click(SWITCH_AT);
        run(&mut circuit, 2);
    }
    circuit.click(SWITCH_AT);
    run(&mut circuit, 170);
    assert!(circuit.lit(TORCH_AT));
}

#[test]
fn a_door_is_not_closed_under_a_source_whose_signal_is_not_known() {
    for (source, left) in [
        (Block::TRAPPED_CHEST.default_state(), true),
        // A plate nothing stands on gives nothing: the door closes.
        (Block::STONE_PRESSURE_PLATE.default_state(), false),
        // Nor does a detector of power 0, or a jukebox without a record.
        (Block::DAYLIGHT_DETECTOR.default_state(), false),
        (Block::JUKEBOX.default_state(), false),
        (state(Block::JUKEBOX, &[("has_record", "true")]), true),
    ] {
        let mut cells = door_at(Block::OAK_DOOR, 1).to_vec();
        let open = [("open", "true"), ("powered", "true"), ("half", "lower")];
        cells[1].1 = state(Block::OAK_DOOR, &open);
        cells.push(([2, 64, 0], source));
        let mut circuit = Circuit::new(&cells);
        circuit.chunks.update_neighbors([0, 64, 0], Block::STONE);
        assert_eq!(opened(&circuit, [1, 64, 0]), (left, left), "{source:?}");
    }
}

#[test]
fn a_write_which_left_the_neighbours_to_do_tells_them_the_block_which_is_there_now() {
    let (pos, door) = ([1, 64, 0], [2, 64, 0]);
    let oak = door_at(Block::OAK_DOOR, 2);
    let redstone = Block::REDSTONE_BLOCK.default_state();
    // A door gives way to a source: the door beside hears it, and opens.
    let mut cells = door_at(Block::OAK_DOOR, 1).to_vec();
    cells.extend(oak);
    let mut circuit = Circuit::new(&cells);
    let old = circuit.state(pos);
    circuit.chunks.change_block(pos, redstone, UPDATE_CLIENTS);
    circuit.chunks.update_neighbors_on_set(pos, old);
    assert_eq!(opened(&circuit, door), (true, true));
    // A source gives way to a door: the door it powered does not listen.
    let mut circuit = Circuit::new(&oak);
    circuit.set(pos, redstone);
    let new = state(Block::OAK_DOOR, &[("half", "lower")]);
    circuit.chunks.change_block(pos, new, UPDATE_CLIENTS);
    circuit.chunks.update_neighbors_on_set(pos, redstone);
    assert_eq!(opened(&circuit, door), (true, true));
}

/// Where the repeater of these tests is; it looks west and gives east, to [`LAMP_AT`].
const REPEATER_AT: [i32; 3] = [0, 64, 0];
const INPUT_AT: [i32; 3] = [-1, 64, 0];

fn repeater(facing: &str) -> BlockState {
    state(Block::REPEATER, &[("facing", facing)])
}

fn repeater_with_lamp(delay: &str) -> Circuit {
    let repeater = state(Block::REPEATER, &[("facing", "west"), ("delay", delay)]);
    let wire = [2, 64, 0];
    Circuit::new(&[
        stone_under(REPEATER_AT),
        stone_under(wire),
        (REPEATER_AT, repeater),
        (LAMP_AT, Block::REDSTONE_LAMP.default_state()),
    ])
}

fn on(circuit: &Circuit, pos: [i32; 3]) -> bool {
    circuit.state(pos).get(properties::POWERED) == Some(true)
}

#[test]
fn a_repeater_follows_after_two_ticks_for_each_step_of_its_delay() {
    for delay in 1..=4 {
        let mut circuit = repeater_with_lamp(&delay.to_string());
        for (input, lit) in [(Block::REDSTONE_BLOCK, true), (Block::AIR, false)] {
            circuit.set(INPUT_AT, input.default_state());
            run(&mut circuit, delay * 2 - 1);
            assert_eq!(on(&circuit, REPEATER_AT), !lit, "delay {delay}");
            run(&mut circuit, 1);
            assert_eq!(on(&circuit, REPEATER_AT), lit, "delay {delay}");
            // The lamp beside lights at once and goes out four ticks later.
            run(&mut circuit, if lit { 0 } else { 4 });
            assert_eq!(circuit.lit(LAMP_AT), lit);
        }
    }
}

#[test]
fn a_hand_turns_the_delay_round_its_four_steps() {
    let mut circuit = repeater_with_lamp("1");
    for delay in [2, 3, 4, 1] {
        circuit.click(REPEATER_AT);
        let state = circuit.state(REPEATER_AT);
        assert_eq!(state.get(properties::DELAY), Some(delay));
    }
}

#[test]
fn a_pulse_shorter_than_the_delay_comes_out_as_long_as_the_delay() {
    let mut circuit = repeater_with_lamp("4");
    circuit.set(INPUT_AT, Block::REDSTONE_BLOCK.default_state());
    run(&mut circuit, 1);
    circuit.set(INPUT_AT, Block::AIR.default_state());
    for tick in 2..=17 {
        run(&mut circuit, 1);
        let expected = (8..16).contains(&tick);
        assert_eq!(on(&circuit, REPEATER_AT), expected, "tick {tick}");
    }
}

#[test]
fn a_powered_repeater_at_its_side_holds_a_repeater_as_it_is() {
    let mut circuit = repeater_with_lamp("1");
    let side = [0, 64, 1];
    let feed = [0, 64, 2];
    circuit.set(stone_under(side).0, Block::STONE.default_state());
    circuit.set(side, repeater("south"));
    circuit.set(feed, Block::REDSTONE_BLOCK.default_state());
    run(&mut circuit, 2);
    let locked = |c: &Circuit| c.state(REPEATER_AT).get(properties::LOCKED) == Some(true);
    assert!(locked(&circuit));
    circuit.set(INPUT_AT, Block::REDSTONE_BLOCK.default_state());
    run(&mut circuit, 10);
    assert!(!on(&circuit, REPEATER_AT), "held off");
    circuit.set(feed, Block::AIR.default_state());
    run(&mut circuit, 4);
    assert!(!locked(&circuit) && on(&circuit, REPEATER_AT));
}

#[test]
fn a_repeater_gives_fifteen_to_the_wire_ahead_and_nothing_behind() {
    let mut circuit = repeater_with_lamp("1");
    let ahead = [1, 64, 0];
    let behind = [-2, 64, 0];
    for pos in [ahead, INPUT_AT, behind] {
        circuit.set(stone_under(pos).0, Block::STONE.default_state());
    }
    circuit.set(ahead, Block::REDSTONE_WIRE.default_state());
    circuit.set(INPUT_AT, Block::REDSTONE_WIRE.default_state());
    let power = |c: &Circuit, at| c.state(at).get(properties::POWER);
    circuit.set(behind, Block::REDSTONE_BLOCK.default_state());
    run(&mut circuit, 2);
    assert_eq!(power(&circuit, ahead), Some(15));
    assert_eq!(power(&circuit, INPUT_AT), Some(15));
    circuit.set(behind, Block::AIR.default_state());
    run(&mut circuit, 2);
    assert_eq!(
        (power(&circuit, ahead), power(&circuit, INPUT_AT)),
        (Some(0), Some(0))
    );
}

#[test]
fn a_repeater_whose_support_goes_is_dropped() {
    let mut circuit = repeater_with_lamp("1");
    circuit.set(stone_under(REPEATER_AT).0, Block::AIR.default_state());
    assert_eq!(circuit.state(REPEATER_AT).block(), Block::AIR);
    assert_eq!(circuit.chunks.soaked.len(), 1);
}

/// `cargo test --release -p blazerod-game --lib cost_of_repeaters -- --ignored --nocapture`.
///
/// 1,024 repeaters fed together, all due in the same tick.
#[test]
#[ignore = "benchmark"]
fn cost_of_repeaters() {
    // Four floors of 16 by 16, in the chunks which tick.
    let cells: Vec<[i32; 3]> = (0..1024)
        .map(|at| [at % 16 * 2 - 16, 64 + at / 256 * 2, at / 16 % 16 - 8])
        .collect();
    let repeater = repeater("west");
    let under = cells.iter().map(|&pos| stone_under(pos));
    let placed: Vec<_> = under
        .chain(cells.iter().map(|&pos| (pos, repeater)))
        .collect();
    let mut circuit = Circuit::new(&placed);
    for input in [Block::REDSTONE_BLOCK, Block::AIR] {
        let start = std::time::Instant::now();
        for &[x, y, z] in &cells {
            circuit.set([x - 1, y, z], input.default_state());
        }
        let writes = start.elapsed();
        circuit.tick();
        let start = std::time::Instant::now();
        circuit.tick();
        let tick = start.elapsed();
        let wanted = input == Block::REDSTONE_BLOCK;
        assert!(cells.iter().all(|&at| on(&circuit, at) == wanted));
        println!("{input:?}: the inputs {writes:?}, the tick which follows {tick:?}");
    }
}

mod comparators;
mod pistons;

const OBSERVER_AT: [i32; 3] = [0, 64, 0];

/// An observer which watches the block west of it and gives to [`LAMP_AT`], east.
fn observer_with_lamp() -> Circuit {
    let observer = state(Block::OBSERVER, &[("facing", "west")]);
    let lamp = Block::REDSTONE_LAMP.default_state();
    Circuit::new(&[(OBSERVER_AT, observer), (LAMP_AT, lamp)])
}

#[test]
fn an_observer_pulses_for_two_ticks_two_ticks_after_what_it_watches_changes() {
    let mut circuit = observer_with_lamp();
    let mut pulses = Vec::new();
    circuit.set(INPUT_AT, Block::STONE.default_state());
    for tick in 1..=8 {
        run(&mut circuit, 1);
        if on(&circuit, OBSERVER_AT) {
            pulses.push(tick);
        }
    }
    assert_eq!(pulses, [2, 3]);
}

#[test]
fn an_observer_does_not_see_what_changes_beside_it() {
    let mut circuit = observer_with_lamp();
    circuit.set([0, 64, 1], Block::STONE.default_state());
    circuit.set([0, 65, 0], Block::STONE.default_state());
    run(&mut circuit, 4);
    assert!(!on(&circuit, OBSERVER_AT) && !circuit.lit(LAMP_AT));
}

#[test]
fn an_observer_placed_powered_goes_out_at_once() {
    let mut circuit = Circuit::new(&[]);
    let observer = state(Block::OBSERVER, &[("powered", "true")]);
    circuit.set(OBSERVER_AT, observer);
    assert!(!on(&circuit, OBSERVER_AT));
}

#[test]
fn an_observer_placed_powered_where_a_tick_waits_is_left_to_it() {
    let mut circuit = Circuit::new(&[]);
    circuit
        .chunks
        .schedule_tick(OBSERVER_AT, Block::OBSERVER, 2, NORMAL_PRIORITY);
    circuit.set(OBSERVER_AT, state(Block::OBSERVER, &[("powered", "true")]));
    assert!(on(&circuit, OBSERVER_AT));
    run(&mut circuit, 2);
    assert!(!on(&circuit, OBSERVER_AT));
}

#[test]
fn an_observer_taken_away_while_it_pulses_leaves_nothing_powered() {
    let mut circuit = observer_with_lamp();
    circuit.set(INPUT_AT, Block::STONE.default_state());
    run(&mut circuit, 2);
    assert!(circuit.lit(LAMP_AT));
    circuit.set(OBSERVER_AT, Block::AIR.default_state());
    run(&mut circuit, 4);
    assert!(!circuit.lit(LAMP_AT));
}

#[test]
fn two_observers_which_watch_each_other_are_a_clock() {
    let east = state(Block::OBSERVER, &[("facing", "east")]);
    let west = state(Block::OBSERVER, &[("facing", "west")]);
    let mut circuit = Circuit::new(&[(OBSERVER_AT, east)]);
    circuit.set(LAMP_AT, west);
    let mut pulses = 0;
    let mut was = false;
    for _ in 0..40 {
        run(&mut circuit, 1);
        let now = on(&circuit, OBSERVER_AT);
        pulses += usize::from(now && !was);
        was = now;
    }
    // Each pulse of one starts the next of the other, for good.
    assert!(pulses >= 5, "{pulses}");
}

/// `cargo test --release -p blazerod-game --lib cost_of_observers -- --ignored --nocapture`.
///
/// 1,024 observers whose watched blocks change together.
#[test]
#[ignore = "benchmark"]
fn cost_of_observers() {
    let cells: Vec<[i32; 3]> = (0..1024)
        .map(|at| [at % 16 * 2 - 16, 64 + at / 256 * 2, at / 16 % 16 - 8])
        .collect();
    let observer = state(Block::OBSERVER, &[("facing", "west")]);
    let placed: Vec<_> = cells.iter().map(|&pos| (pos, observer)).collect();
    let mut circuit = Circuit::new(&placed);
    let start = std::time::Instant::now();
    for &[x, y, z] in &cells {
        circuit.set([x - 1, y, z], Block::STONE.default_state());
    }
    let writes = start.elapsed();
    circuit.tick();
    let start = std::time::Instant::now();
    circuit.tick();
    let tick = start.elapsed();
    assert!(cells.iter().all(|&at| on(&circuit, at)));
    println!("the watched blocks set {writes:?}, the tick in which all pulse {tick:?}");
}

#[test]
fn an_observer_taken_away_tells_what_it_powered_through_a_block() {
    // Out of reach of the updates of its own removal: only what it tells the block it powers.
    let observer = state(Block::OBSERVER, &[("facing", "west")]);
    let lamp = Block::REDSTONE_LAMP.default_state();
    let stone = Block::STONE.default_state();
    let beyond = [2, 64, 0];
    let cells = [(OBSERVER_AT, observer), (LAMP_AT, stone), (beyond, lamp)];
    let mut circuit = Circuit::new(&cells);
    circuit.set(INPUT_AT, stone);
    run(&mut circuit, 2);
    assert!(circuit.lit(beyond));
    circuit.set(OBSERVER_AT, Block::AIR.default_state());
    run(&mut circuit, 4);
    assert!(!circuit.lit(beyond));
}

#[test]
fn every_skull_says_whether_a_signal_reaches_it_from_any_side() {
    let states = (0..).map_while(BlockState::from_id);
    let mut skulls: Vec<Block> = states
        .map(BlockState::block)
        .filter(|block| {
            let name = block.name();
            name != "minecraft:piston_head" && (name.ends_with("_head") || name.ends_with("_skull"))
        })
        .collect();
    skulls.dedup();
    // Seven kinds, on a floor or a wall.
    assert_eq!(skulls.len(), 14, "{skulls:?}");
    let at = [0, 64, 0];
    let sides = [
        [1, 64, 0],
        [-1, 64, 0],
        [0, 65, 0],
        [0, 63, 0],
        [0, 64, 1],
        [0, 64, -1],
    ];
    for skull in skulls {
        for side in sides {
            let mut circuit = Circuit::new(&[]);
            circuit.set(at, skull.default_state());
            let powered = |circuit: &Circuit| circuit.state(at).get(properties::POWERED);
            circuit.set(side, Block::REDSTONE_BLOCK.default_state());
            assert_eq!(powered(&circuit), Some(true), "{skull:?} {side:?}");
            circuit.set(side, Block::AIR.default_state());
            assert_eq!(powered(&circuit), Some(false), "{skull:?} {side:?}");
        }
    }
}
