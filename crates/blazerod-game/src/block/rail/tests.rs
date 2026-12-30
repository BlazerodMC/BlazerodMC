use blazerod_data::{Block, BlockState, properties};
use blazerod_world::ticks::NORMAL_PRIORITY;

use super::Shape;
use crate::block::redstone::{has_neighbor_signal, unknown_reaches};
use crate::collision::BlockView;
use crate::fluid::tests::{chunks_to, put};
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_ALL;

/// The cells of `x,y,z,state;...`, around `centre`.
fn cells(text: &str, centre: [i32; 3]) -> Vec<([i32; 3], BlockState)> {
    let cell = |cell: &str| {
        let mut parts = cell.split(',').map(|part| part.parse::<i32>().unwrap());
        let mut next = || parts.next().unwrap();
        let pos = [centre[0] + next(), centre[1] + next(), centre[2] + next()];
        let state = BlockState::from_id(u16::try_from(next()).unwrap()).unwrap();
        (pos, state)
    };
    text.split(';')
        .filter(|&text| text != "-")
        .map(cell)
        .collect()
}

#[test]
fn rails_take_the_shapes_and_the_power_of_vanilla() {
    let centre = [8, 80, 8];
    let lines = include_str!("vectors.txt").lines();
    for (number, line) in lines.enumerate().filter(|(_, l)| !l.starts_with('#')) {
        let mut parts = line.split('|');
        let mut next = || parts.next().unwrap();
        let (what, before, written) = (next(), cells(next(), centre), cells(next(), centre));
        let mut chunks = chunks_to(2);
        for &(pos, state) in &before {
            put(&mut chunks, pos, state);
        }
        // Only what the two methods write themselves, as in the vectors.
        chunks.max_chained = Some(0);
        let state = at(&chunks, centre);
        match what {
            "place" => _ = chunks.settle_rail(centre, state, true),
            _ => chunks.power_rail(centre, state, Shape::of(state).unwrap()),
        }
        for &(pos, state) in &before {
            let expected = written.iter().find(|cell| cell.0 == pos);
            let expected = expected.map_or(state, |cell| cell.1);
            assert_eq!(at(&chunks, pos), expected, "line {}, {pos:?}", number + 1);
        }
    }
}

fn at(chunks: &LoadedChunks, [x, y, z]: [i32; 3]) -> BlockState {
    chunks.block_state(x, y, z).unwrap()
}

fn state(block: Block, properties: &[(&str, &str)]) -> BlockState {
    properties
        .iter()
        .fold(block.default_state(), |state, &(name, value)| {
            state.with_property(name, value).unwrap()
        })
}

/// A world with stone under each of `under`.
fn floored(under: &[[i32; 3]]) -> LoadedChunks {
    let mut chunks = chunks_to(2);
    for &[x, y, z] in under {
        put(&mut chunks, [x, y - 1, z], Block::STONE.default_state());
    }
    chunks
}

fn set(chunks: &mut LoadedChunks, pos: [i32; 3], state: BlockState) {
    chunks.change_block(pos, state, UPDATE_ALL);
}

fn lay(chunks: &mut LoadedChunks, pos: [i32; 3], block: Block) {
    set(chunks, pos, block.default_state());
}

fn shape(chunks: &LoadedChunks, pos: [i32; 3]) -> Shape {
    Shape::of(at(chunks, pos)).unwrap()
}

fn powered(chunks: &LoadedChunks, pos: [i32; 3]) -> bool {
    at(chunks, pos).get(properties::POWERED).unwrap()
}

fn air() -> BlockState {
    Block::AIR.default_state()
}

#[test]
fn rails_laid_one_after_another_turn_and_climb_to_meet() {
    let (a, b, c) = ([0, 80, 0], [1, 80, 0], [1, 81, 1]);
    let mut chunks = floored(&[a, b, c]);
    lay(&mut chunks, a, Block::RAIL);
    assert_eq!(shape(&chunks, a), Shape::NorthSouth);
    lay(&mut chunks, b, Block::RAIL);
    assert_eq!(shape(&chunks, a), Shape::EastWest);
    assert_eq!(shape(&chunks, b), Shape::EastWest);
    lay(&mut chunks, c, Block::RAIL);
    assert_eq!(shape(&chunks, b), Shape::SouthWest);
    assert_eq!(shape(&chunks, c), Shape::NorthSouth);
    // A straight rail only climbs.
    let (low, high) = ([4, 80, 0], [4, 81, -1]);
    let mut chunks = floored(&[low, high]);
    lay(&mut chunks, low, Block::POWERED_RAIL);
    lay(&mut chunks, high, Block::ACTIVATOR_RAIL);
    assert_eq!(shape(&chunks, low), Shape::AscendingNorth);
}

#[test]
fn a_rail_which_loses_its_support_drops() {
    let pos = [0, 80, 0];
    let mut chunks = floored(&[pos]);
    lay(&mut chunks, pos, Block::RAIL);
    set(&mut chunks, [0, 79, 0], air());
    assert_eq!(at(&chunks, pos), air());
    assert_eq!(chunks.soaked, [(pos, Block::RAIL.default_state())]);
    // And the one of the side it climbs to.
    for (side, climbing) in [
        ([1, 80, 0], "ascending_east"),
        ([-1, 80, 0], "ascending_west"),
        ([0, 80, -1], "ascending_north"),
        ([0, 80, 1], "ascending_south"),
    ] {
        let mut chunks = floored(&[pos]);
        put(&mut chunks, side, Block::STONE.default_state());
        let rail = state(Block::RAIL, &[("shape", climbing)]);
        put(&mut chunks, pos, rail);
        chunks.neighbor_changed_at(pos, Block::STONE);
        assert_eq!(at(&chunks, pos), rail, "{climbing}");
        set(&mut chunks, side, air());
        chunks.neighbor_changed_at(pos, Block::STONE);
        assert_eq!(at(&chunks, pos), air(), "{climbing}");
    }
    // Under water, the water stays.
    let mut chunks = floored(&[pos]);
    set(
        &mut chunks,
        pos,
        state(Block::RAIL, &[("waterlogged", "true")]),
    );
    set(&mut chunks, [0, 79, 0], air());
    assert_eq!(at(&chunks, pos).block(), Block::WATER);
    // Set down on nothing, a plain rail waits for an update, a straight one does not.
    let mut chunks = chunks_to(2);
    lay(&mut chunks, pos, Block::RAIL);
    assert_eq!(at(&chunks, pos).block(), Block::RAIL);
    for straight in [Block::POWERED_RAIL, Block::DETECTOR_RAIL] {
        lay(&mut chunks, [4, 80, 0], straight);
        assert_eq!(at(&chunks, [4, 80, 0]), air());
    }
}

/// Lays powered rails at each of `line`, on stone, in order.
fn powered_line(line: &[[i32; 3]]) -> LoadedChunks {
    let mut chunks = floored(line);
    for &pos in line {
        lay(&mut chunks, pos, Block::POWERED_RAIL);
    }
    chunks
}

#[test]
fn power_runs_eight_rails_from_its_source_and_leaves_with_it() {
    let line: Vec<[i32; 3]> = (0..10).map(|x| [x, 80, 0]).collect();
    let mut chunks = powered_line(&line);
    let source = [0, 80, 1];
    lay(&mut chunks, source, Block::REDSTONE_BLOCK);
    let lit = |chunks: &LoadedChunks| line.iter().filter(|&&p| powered(chunks, p)).count();
    assert_eq!(lit(&chunks), 9);
    assert!(powered(&chunks, line[8]) && !powered(&chunks, line[9]));
    set(&mut chunks, source, air());
    assert_eq!(lit(&chunks), 0);
}

/// Up and down a step the next rail is no neighbour: it is told through the block above or
/// below.
#[test]
fn power_and_its_loss_pass_up_and_down_steps() {
    for step in [1, -1] {
        let line = [[0, 80, 0], [1, 80, 0], [2, 80 + step, 0], [3, 80 + step, 0]];
        for order in [[0, 1, 2, 3], [3, 2, 1, 0]] {
            let mut chunks = powered_line(&order.map(|i| line[i]));
            let source = [line[order[3]][0], line[order[3]][1], 1];
            lay(&mut chunks, source, Block::REDSTONE_BLOCK);
            assert!(
                line.iter().all(|&p| powered(&chunks, p)),
                "{step} {order:?}"
            );
            set(&mut chunks, source, air());
            assert!(
                !line.iter().any(|&p| powered(&chunks, p)),
                "{step} {order:?}"
            );
        }
    }
}

/// Taking a rail away tells those which were powered through it.
#[test]
fn a_rail_taken_away_is_told_to_the_rails_it_led_to() {
    for step in [0, 1, -1] {
        let line = [[0, 80, 0], [1, 80, 0], [2, 80 + step, 0]];
        let mut chunks = powered_line(&line);
        lay(&mut chunks, [0, 80, 1], Block::REDSTONE_BLOCK);
        assert!(powered(&chunks, line[2]), "{step}");
        set(&mut chunks, line[1], air());
        assert!(!powered(&chunks, line[2]), "{step}");
    }
}

#[test]
fn a_source_of_signal_turns_a_junction_of_three_and_stone_does_not() {
    let (centre, west, east, south) = ([0, 80, 0], [-1, 80, 0], [1, 80, 0], [0, 80, 1]);
    let mut chunks = floored(&[centre, west, east, south]);
    for pos in [west, east, south, centre] {
        lay(&mut chunks, pos, Block::RAIL);
    }
    let before = shape(&chunks, centre);
    assert_eq!(before, Shape::SouthEast);
    let beside = [0, 80, -1];
    put(&mut chunks, beside, Block::REDSTONE_BLOCK.default_state());
    chunks.neighbor_changed_at(centre, Block::STONE);
    assert_eq!(shape(&chunks, centre), before);
    chunks.neighbor_changed_at(centre, Block::REDSTONE_BLOCK);
    assert_eq!(shape(&chunks, centre), Shape::SouthWest);
    // Taken away, the block is the one which tells: no longer powered, it turns back.
    set(&mut chunks, beside, air());
    assert_eq!(shape(&chunks, centre), Shape::SouthEast);
}

/// A pressed one is only met in a world vanilla saved: it powers all around, and fully the
/// block below.
#[test]
fn a_pressed_detector_rail_is_a_source() {
    let pos = [0, 80, 0];
    let below = [0, 79, 0];
    let mut chunks = floored(&[pos]);
    let beside = [1, 80, 0];
    for pressed in ["true", "false"] {
        put(
            &mut chunks,
            pos,
            state(Block::DETECTOR_RAIL, &[("powered", pressed)]),
        );
        let on = pressed == "true";
        assert_eq!(has_neighbor_signal(&chunks, beside), on);
        // Two down, through the stone it lies on.
        assert_eq!(has_neighbor_signal(&chunks, [0, 78, 0]), on);
        // Not through a block at its side.
        put(&mut chunks, beside, Block::STONE.default_state());
        assert!(!has_neighbor_signal(&chunks, [2, 80, 0]));
        put(&mut chunks, beside, air());
    }
    assert_eq!(at(&chunks, below), Block::STONE.default_state());
}

#[test]
fn a_detector_rail_with_no_cart_lets_go() {
    let pos = [0, 80, 0];
    let pressed = state(Block::DETECTOR_RAIL, &[("powered", "true")]);
    let mut chunks = floored(&[pos]);
    set(&mut chunks, pos, pressed);
    assert!(!powered(&chunks, pos));
    // One which a world was saved with, at its tick.
    put(&mut chunks, pos, pressed);
    chunks.release_detector(pos);
    assert!(!powered(&chunks, pos));
    // Not a powered rail.
    let lit = state(Block::POWERED_RAIL, &[("powered", "true")]);
    put(&mut chunks, pos, lit);
    chunks.release_detector(pos);
    assert_eq!(at(&chunks, pos), lit);
}

/// Puts `cells` as they are, telling nobody.
fn laid(chunks: &mut LoadedChunks, cells: &[([i32; 3], &str)]) {
    for &(pos, shape) in cells {
        put(chunks, pos, state(Block::RAIL, &[("shape", shape)]));
    }
}

#[test]
fn only_three_rails_make_a_junction_and_those_of_a_step_count() {
    let centre = [0, 80, 0];
    let under = [centre, [-1, 80, 0], [1, 80, 0], [0, 80, 1]];
    for (third, turned) in [
        (None, false),
        (Some([0, 80, 1]), true),
        (Some([0, 81, 1]), true),
        (Some([0, 79, 1]), true),
    ] {
        let mut chunks = floored(&under);
        put(
            &mut chunks,
            [0, 80, -1],
            Block::REDSTONE_BLOCK.default_state(),
        );
        laid(
            &mut chunks,
            &[
                (centre, "north_south"),
                ([-1, 80, 0], "east_west"),
                ([1, 80, 0], "east_west"),
            ],
        );
        if let Some(third) = third {
            laid(&mut chunks, &[(third, "north_south")]);
        }
        chunks.neighbor_changed_at(centre, Block::REDSTONE_BLOCK);
        let now = shape(&chunks, centre);
        assert_eq!(now != Shape::NorthSouth, turned, "{third:?}: {now:?}");
    }
}

/// A junction which stays as it is leaves the rails around as they are.
#[test]
fn a_junction_which_does_not_change_turns_nobody() {
    let (centre, west, east, south) = ([0, 80, 0], [-1, 80, 0], [1, 80, 0], [0, 80, 1]);
    let mut chunks = floored(&[centre, west, east, south]);
    laid(
        &mut chunks,
        &[
            (centre, "south_east"),
            (west, "east_west"),
            (east, "north_south"),
            (south, "north_south"),
        ],
    );
    chunks.neighbor_changed_at(centre, Block::REDSTONE_BLOCK);
    assert_eq!(shape(&chunks, centre), Shape::SouthEast);
    assert_eq!(shape(&chunks, east), Shape::NorthSouth);
}

/// A rail one up only makes a slope when it can be joined.
#[test]
fn a_rail_does_not_climb_to_one_which_is_taken() {
    let high = [0, 81, -1];
    let line = [[-1, 81, -1], high, [1, 81, -1]];
    let mut chunks = floored(&line);
    for pos in line {
        lay(&mut chunks, pos, Block::RAIL);
    }
    assert_eq!(shape(&chunks, high), Shape::EastWest);
    put(&mut chunks, [0, 79, 0], Block::STONE.default_state());
    lay(&mut chunks, [0, 80, 0], Block::RAIL);
    assert_eq!(shape(&chunks, [0, 80, 0]), Shape::NorthSouth);
}

/// Past the top of a slope, the line does not go on at the level of its foot.
#[test]
fn power_does_not_come_from_under_the_top_of_a_slope() {
    let (foot, beside) = ([0, 80, 0], [1, 80, 0]);
    let mut chunks = floored(&[foot, beside]);
    let lit = |shape| {
        state(
            Block::POWERED_RAIL,
            &[("shape", shape), ("powered", "true")],
        )
    };
    put(&mut chunks, beside, lit("east_west"));
    put(
        &mut chunks,
        [1, 80, 1],
        Block::REDSTONE_BLOCK.default_state(),
    );
    put(&mut chunks, foot, lit("ascending_east"));
    // As it is asked, whatever holds the slope.
    let asked = at(&chunks, foot);
    chunks.power_rail(foot, asked, Shape::AscendingEast);
    // Unpowered, or already fallen for want of its side.
    assert_ne!(at(&chunks, foot).get(properties::POWERED), Some(true));
}

#[test]
fn a_pressed_detector_rail_gives_its_full_signal_and_is_a_known_source() {
    let pressed = state(Block::DETECTOR_RAIL, &[("powered", "true")]);
    assert_eq!(super::signal(pressed), Some(15));
    assert_eq!(super::signal(Block::DETECTOR_RAIL.default_state()), Some(0));
    assert_eq!(super::signal(Block::RAIL.default_state()), None);
    let pos = [0, 80, 0];
    let mut chunks = floored(&[pos]);
    put(&mut chunks, pos, pressed);
    assert!(!unknown_reaches(&chunks, [1, 80, 0]));
}

/// What is told as a detector rail lets go, past the blocks next to it: a lamp left lit with
/// nothing to power it asks for its tick once told.
#[test]
fn a_detector_rail_which_lets_go_tells_under_its_support_and_up_its_slope() {
    let pos = [0, 80, 0];
    let under = [0, 78, 0];
    let up = [1, 81, 0];
    let pressed = state(
        Block::DETECTOR_RAIL,
        &[("powered", "true"), ("shape", "ascending_east")],
    );
    let lit = state(Block::REDSTONE_LAMP, &[("lit", "true")]);
    let asked = |chunks: &LoadedChunks, at| chunks.awaits_tick(at, Block::REDSTONE_LAMP);
    let mut chunks = floored(&[pos]);
    let slope = ([1, 80, 0], Block::STONE.default_state());
    for (at, block) in [(pos, pressed), slope, (under, lit), (up, lit)] {
        put(&mut chunks, at, block);
    }
    // Without its support it is left alone.
    put(&mut chunks, [0, 79, 0], air());
    chunks.release_detector(pos);
    assert!(powered(&chunks, pos));
    assert!(!asked(&chunks, under) && !asked(&chunks, up));
    put(&mut chunks, [0, 79, 0], Block::STONE.default_state());
    chunks.release_detector(pos);
    assert!(!powered(&chunks, pos));
    assert!(asked(&chunks, under) && asked(&chunks, up));
}

#[test]
fn a_detector_rail_left_pressed_lets_go_at_its_tick() {
    let pos = [0, 80, 0];
    let pressed = state(Block::DETECTOR_RAIL, &[("powered", "true")]);
    let mut chunks = floored(&[pos]);
    put(&mut chunks, pos, pressed);
    chunks.schedule_tick(pos, Block::DETECTOR_RAIL, 1, NORMAL_PRIORITY);
    chunks.time += 1;
    for (at, tick) in chunks.due_ticks(chunks.time, |_| true, |_| true) {
        chunks.tick_block(at, tick);
    }
    assert!(!powered(&chunks, pos));
}

/// A removed rail tells around itself, by its own doing too: a lamp left lit with nothing to
/// power it asks for its tick once told.
#[test]
fn a_removed_rail_tells_the_blocks_around_it() {
    let pos = [0, 80, 0];
    let beside = [1, 80, 0];
    let lit = state(Block::REDSTONE_LAMP, &[("lit", "true")]);
    let mut chunks = floored(&[pos]);
    put(&mut chunks, beside, lit);
    chunks.rail_removed(pos, Block::POWERED_RAIL.default_state());
    assert!(chunks.awaits_tick(beside, Block::REDSTONE_LAMP));
}
