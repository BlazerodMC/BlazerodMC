//! The blocks which ask for a tick when a neighbour changes (`updateShape`), and what they do
//! with it (`tick`).

use std::ops::RangeInclusive;

use blazerod_data::{Block, BlockState, SoundEvent, properties};

use super::bubble;
use super::context::{World, has_tag};
use super::coral;
use super::growing;
use super::redstone;
use super::scaffolding;
use super::speleothem;
use super::{Direction, Refusal, attach};
use crate::collision::BlockView;

/// What a block does with its tick.
pub(crate) enum Ticked {
    /// No rule here: the tick is for a server which has one.
    Unhandled,
    Nothing,
    Destroyed,
    Becomes(BlockState),
    /// Changed with a sound.
    Heard(BlockState, i32),
    /// A button coming up, and its click.
    Released(BlockState, i32),
    /// Written for the watchers alone, without neighbour updates.
    Seen(BlockState),
    /// Leaving the cell as a falling block, in this state.
    Fell(BlockState),
}

/// Whether `state`, told that its neighbour `towards` is now `next`, asks for a tick on the
/// next game tick.
pub(crate) fn asks_tick(
    view: &impl BlockView,
    heights: RangeInclusive<i32>,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> bool {
    if state.block() == Block::WATER {
        return towards == Direction::Down
            && bubble::is_source(state)
            && bubble::starts_column(next.block());
    }
    if state.block() == Block::BUBBLE_COLUMN {
        let [x, y, z] = pos;
        let below = view.block_state(x, y - 1, z);
        return below.is_some_and(|below| !bubble::holds_column(below.block()))
            || towards == Direction::Down
            || towards == Direction::Up
                && next.block() != Block::BUBBLE_COLUMN
                && bubble::can_occupy(next);
    }
    match state.block().shape_update() {
        "ScaffoldingBlock" | "FallingBlock" | "ConcretePowderBlock" => true,
        "ObserverBlock" => {
            state.get(properties::FACING).map(Direction::of) == Some(towards)
                && state.get(properties::POWERED) == Some(false)
        }
        "GrowingPlantHeadBlock" | "GrowingPlantBodyBlock" => {
            growing::holder(state.block()) == Some(towards)
                && attach::survives(&World { view, heights }, pos, state) == Ok(false)
        }
        "SpeleothemBlock" => {
            speleothem::tip_direction(state).map(Direction::opposite) == Some(towards)
                && attach::survives(&World { view, heights }, pos, state) == Ok(false)
        }
        "ChorusFlowerBlock" if towards == Direction::Up => false,
        "ChorusFlowerBlock" | "ChorusPlantBlock" => {
            attach::survives(&World { view, heights }, pos, state) == Ok(false)
        }
        "LeavesBlock" => state.get(properties::DISTANCE) != Some(distance_from(next) + 1),
        "HangingMossBlock" => attach::survives(&World { view, heights }, pos, state) == Ok(false),
        // A stem which lost the plant below or above goes at its tick.
        "BigDripleafStemBlock" => {
            matches!(towards, Direction::Down | Direction::Up)
                && attach::survives(&World { view, heights }, pos, state) == Ok(false)
        }
        // These two only listen to what is above them.
        "FarmlandBlock" | "PathBlock" if towards != Direction::Up => false,
        "CactusBlock" | "SugarCaneBlock" | "BambooStalkBlock" | "FarmlandBlock" | "PathBlock" => {
            attach::survives(&World { view, heights }, pos, state) == Ok(false)
        }
        _ => false,
    }
}

/// Whether `state` is a speleothem which hangs.
pub(crate) fn is_stalactite(state: BlockState) -> bool {
    speleothem::tip_direction(state) == Some(Direction::Down)
}

/// The delay of the tick asked for: a stalactite hangs on a moment longer.
pub(crate) fn tick_delay(state: BlockState) -> i32 {
    if state.block() == Block::WATER {
        return bubble::RISE_DELAY;
    }
    if state.block() == Block::BUBBLE_COLUMN {
        return bubble::CHECK_DELAY;
    }
    if redstone::is_observer(state) {
        return redstone::PULSE;
    }
    if crate::falling::falls(state.block()) {
        return crate::falling::delay(state.block());
    }
    match speleothem::tip_direction(state) {
        Some(Direction::Down) => 2,
        _ => 1,
    }
}

pub(crate) fn tick(
    view: &impl BlockView,
    heights: RangeInclusive<i32>,
    pos: [i32; 3],
    state: BlockState,
) -> Ticked {
    let world = World { view, heights };
    if state.block().interaction() == "ButtonBlock" {
        return released(state).unwrap_or(Ticked::Nothing);
    }
    if state.block().class() == "RedstoneLampBlock" {
        return redstone::lamp_tick(view, pos, state).map_or(Ticked::Nothing, Ticked::Seen);
    }
    if state.block() == Block::TARGET {
        let quiet = state.set(properties::POWER, 0);
        return match quiet {
            Some(quiet) if quiet != state => Ticked::Becomes(quiet),
            _ => Ticked::Nothing,
        };
    }
    // Air does nothing with its tick: a lake asks for one where it has dug.
    if state.air() {
        return Ticked::Nothing;
    }
    if state.block() == Block::COMPOSTER {
        return ripened(state).unwrap_or(Ticked::Nothing);
    }
    match state.block().shape_update() {
        "FarmlandBlock" => match attach::survives(&world, pos, state) {
            Ok(false) => Ticked::Becomes(Block::DIRT.default_state()),
            _ => Ticked::Nothing,
        },
        // Whatever is above it by then.
        "PathBlock" => Ticked::Becomes(Block::DIRT.default_state()),
        "CactusBlock"
        | "SugarCaneBlock"
        | "BambooStalkBlock"
        | "ChorusFlowerBlock"
        | "ChorusPlantBlock"
        | "GrowingPlantHeadBlock"
        | "GrowingPlantBodyBlock"
        | "HangingMossBlock"
        | "BigDripleafStemBlock" => match attach::survives(&world, pos, state) {
            Ok(false) => Ticked::Destroyed,
            _ => Ticked::Nothing,
        },
        // A stalactite which was told to fall goes even if it holds again. There is no
        // falling entity: each piece breaks in turn.
        "SpeleothemBlock" => match speleothem::tip_direction(state) {
            Some(Direction::Down) => Ticked::Destroyed,
            _ if attach::survives(&world, pos, state) == Ok(false) => Ticked::Destroyed,
            _ => Ticked::Nothing,
        },
        "ScaffoldingBlock" => scaffolding(&world, pos, state).unwrap_or(Ticked::Nothing),
        "LeavesBlock" => leaves(&world, pos, state).unwrap_or(Ticked::Nothing),
        "CoralBlock" | "CoralPlantBlock" | "CoralFanBlock" | "CoralWallFanBlock" => {
            coral::tick(view, pos, state).unwrap_or(Ticked::Nothing)
        }
        _ => Ticked::Unhandled,
    }
}

/// `ComposterBlock.tick`: a full one ripens.
fn ripened(state: BlockState) -> Option<Ticked> {
    let full = state.get(properties::LEVEL) == Some(7);
    let ripe = state.set(properties::LEVEL, 8)?;
    let sound = i32::from(SoundEvent::BLOCK_COMPOSTER_READY.id());
    full.then_some(Ticked::Heard(ripe, sound))
}

/// `ButtonBlock.checkPressed`. The game asks first whether an arrow holds the button down.
fn released(state: BlockState) -> Option<Ticked> {
    let opening = state.block().opening()?;
    let up = state.set(properties::POWERED, false)?;
    state
        .get(properties::POWERED)?
        .then_some(Ticked::Released(up, opening.close))
}

/// `LeavesBlock.getDistanceAt`: 0 for a log, the distance of leaves, 7 for anything else.
fn distance_from(state: BlockState) -> u8 {
    if has_tag(state.block(), "minecraft:prevents_nearby_leaf_decay") {
        return 0;
    }
    // Scaffolding has a "distance" too, which is not that of leaves.
    let leaves = state.block().placement() == "LeavesBlock";
    let distance = state.get(properties::DISTANCE).filter(|_| leaves);
    distance.unwrap_or(7)
}

/// `LeavesBlock.updateDistance`: the distance to the closest log, 7 at most, of leaves at `pos`.
pub(super) fn leaf_distance<V: BlockView>(world: &World<V>, pos: [i32; 3]) -> Result<u8, Refusal> {
    let mut distance = 7;
    for towards in Direction::ALL {
        distance = distance.min(distance_from(world.state(towards.from(pos))?) + 1);
    }
    Ok(distance)
}

/// `LeavesBlock.tick`.
fn leaves<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<Ticked, Refusal> {
    let distance = leaf_distance(world, pos)?;
    let new = state
        .set(properties::DISTANCE, distance)
        .ok_or(Refusal::Unsupported)?;
    Ok(match new != state {
        true => Ticked::Becomes(new),
        false => Ticked::Nothing,
    })
}

fn scaffolding<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<Ticked, Refusal> {
    let new = scaffolding::settled(world, pos, state)?;
    let was = state.get(properties::DISTANCE);
    Ok(match new.get(properties::DISTANCE) {
        // One which was not held already falls, the others break.
        Some(scaffolding::UNSUPPORTED) if was == Some(scaffolding::UNSUPPORTED) => {
            Ticked::Fell(new)
        }
        Some(scaffolding::UNSUPPORTED) => Ticked::Destroyed,
        _ if new != state => Ticked::Becomes(new),
        _ => Ticked::Nothing,
    })
}
