//! The shelf mushroom (`ShelfMushroomBlock`), which grows out of a wall.

use blazerod_data::{Block, BlockState, properties};

use super::context::{Context, FULL, World};
use super::family::with;
use super::{Direction, Refusal};
use crate::collision::BlockView;

/// `canSurvive`: a sturdy face behind it.
pub(super) fn survives<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<bool, Refusal> {
    let facing = state.get(properties::FACING).ok_or(Refusal::Unsupported)?;
    let facing = Direction::of(facing);
    let at = facing.opposite().from(pos);
    Ok(world.sturdy(world.state(at)?, at, facing, FULL))
}

/// `getStateForPlacement`: out of the first wall, in the order the player looks, which holds it.
pub(super) fn placement<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    for towards in context.directions() {
        if matches!(towards, Direction::Up | Direction::Down) {
            continue;
        }
        let out = towards.opposite().facing();
        let state = with(block.default_state(), properties::FACING, out)?;
        if survives(&context.world, context.pos, state)? {
            return Ok(state);
        }
    }
    Err(Refusal::Denied)
}

/// `updateShape`: it goes with the wall behind it.
pub(super) fn shape<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
) -> Result<BlockState, Refusal> {
    let facing = state.get(properties::FACING).ok_or(Refusal::Unsupported)?;
    if towards == Direction::of(facing).opposite() && !survives(world, pos, state)? {
        return Ok(Block::AIR.default_state());
    }
    Ok(state)
}
