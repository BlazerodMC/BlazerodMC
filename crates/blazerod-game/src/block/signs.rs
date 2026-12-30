//! How the four kinds of sign are placed (`getStateForPlacement`) and what they hold on.

use blazerod_data::{Block, BlockState, properties};

use super::context::{Context, FULL, World, covers, face_of, has_tag};
use super::family::with;
use super::{Direction, Refusal};
use crate::collision::BlockView;

/// `RotationSegment.convertToSegment`: the nearest of the sixteen turns of a sign, 0 for
/// one turned to the south (the yaw 0).
fn segment(degrees: f32) -> u8 {
    // `Math.round`, then the low bits.
    let turns = (f64::from(degrees * (16.0 / 360.0)) + 0.5).floor() as i32;
    (turns & 15) as u8
}

fn level(direction: Direction) -> bool {
    !matches!(direction, Direction::Down | Direction::Up)
}

/// The segment of a level direction.
fn segment_of(direction: Direction) -> u8 {
    match direction {
        Direction::West => 4,
        Direction::North => 8,
        Direction::East => 12,
        _ => 0,
    }
}

/// Turned to the player, on the ground.
pub(super) fn standing<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    let turn = segment(context.used.yaw + 180.0);
    let state = with(block.default_state(), properties::ROTATION, turn)?;
    watered(context, state)
}

/// Full of the water it is placed in, if it is a block which holds any: a banner does not.
fn watered<V: BlockView>(context: &Context<V>, state: BlockState) -> Result<BlockState, Refusal> {
    if state.get(properties::WATERLOGGED).is_none() {
        return Ok(state);
    }
    with(state, properties::WATERLOGGED, context.water(context.pos)?)
}

/// On the first wall looked at which holds it.
pub(super) fn on_wall<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    for towards in context.directions().into_iter().filter(|&d| level(d)) {
        let facing = towards.opposite().facing();
        let state = with(block.default_state(), properties::FACING, facing)?;
        if wall_holds(context, context.pos, state)? {
            return watered(context, state);
        }
    }
    Err(Refusal::Denied)
}

/// `WallSignBlock.canSurvive`: a solid block behind.
pub(super) fn wall_holds<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<bool, Refusal> {
    let facing = state.get(properties::FACING).ok_or(Refusal::Unsupported)?;
    let behind = Direction::of(facing).opposite().from(pos);
    Ok(world.state(behind)?.legacy_solid())
}

/// A hanging sign under a block: from its two chains to a face which is full, else from
/// one in the middle. Under another hanging sign it lines up with it, unless sneaking.
pub(super) fn ceiling<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    let above_at = Direction::Up.from(context.pos);
    let above = context.state(above_at)?;
    let looking = context.horizontal();
    let shape = face_of(above.collision_shape(), above, above_at, Direction::Down);
    let full = covers(&shape, (0.0, 1.0), (0.0, 1.0));
    let sneaking = context.used.sneaking;
    let mut middle = !full || sneaking;
    if has_tag(above.block(), "minecraft:all_hanging_signs") && !sneaking {
        // The one above: a wall hanging sign faces a side, the other has a turn, of
        // which only the four quarters count.
        let faced = match above.get(properties::FACING) {
            Some(facing) => Some(Direction::of(facing)),
            None => match above.get(properties::ROTATION) {
                Some(0) => Some(Direction::North),
                Some(4) => Some(Direction::East),
                Some(8) => Some(Direction::South),
                Some(12) => Some(Direction::West),
                _ => None,
            },
        };
        if faced.is_some_and(|faced| faced.axis() == looking.axis()) {
            middle = false;
        }
    }
    let turn = if middle {
        segment(context.used.yaw + 180.0)
    } else {
        segment_of(looking.opposite())
    };
    let state = with(block.default_state(), properties::ATTACHED, middle)?;
    let state = with(state, properties::ROTATION, turn)?;
    with(state, properties::WATERLOGGED, context.water(context.pos)?)
}

/// A hanging sign beside a block: its plank goes across the clicked face, from a wall or
/// another plank in line with it.
pub(super) fn wall_hanging<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    let clicked = context.used.face.axis();
    let across = |d: &Direction| level(*d) && d.axis() != clicked;
    for towards in context.directions().into_iter().filter(across) {
        let facing = towards.opposite();
        let state = with(block.default_state(), properties::FACING, facing.facing())?;
        for side in [facing.clockwise(), facing.counter_clockwise()] {
            let at = side.from(context.pos);
            let next = context.state(at)?;
            let holds = if has_tag(next.block(), "minecraft:wall_hanging_signs") {
                let other = next.get(properties::FACING).map(Direction::of);
                other.is_some_and(|other| other.axis() == facing.axis())
            } else {
                context.sturdy(next, at, side.opposite(), FULL)
            };
            if holds {
                return with(state, properties::WATERLOGGED, context.water(context.pos)?);
            }
        }
    }
    Err(Refusal::Denied)
}

#[cfg(test)]
mod tests;
