//! What clings to the faces around it (`MultifaceBlock`): glow lichen, sculk veins and resin.

use blazerod_data::{Block, BlockState, properties};
use blazerod_worldgen::feature::can_attach_to;

use super::context::{Context, World};
use super::family::with;
use super::{Direction, Refusal, chorus};
use crate::collision::BlockView;

/// Whether `state` has its face towards `towards`.
fn has(state: BlockState, towards: Direction) -> Result<bool, Refusal> {
    Ok(state.get(chorus::arm(towards)?) == Some(true))
}

/// Whether it can take one more of itself.
pub(super) fn vacant(state: BlockState) -> Result<bool, Refusal> {
    for towards in Direction::ALL {
        if !has(state, towards)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the block beside `pos` offers its face which looks back.
fn offered<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    towards: Direction,
) -> Result<bool, Refusal> {
    let next = world.state(towards.from(pos))?;
    Ok(can_attach_to(next, towards.opposite() as usize))
}

/// `getStateForPlacement`: the first face, in the order the player looks, which would hold and
/// is not there yet. In a source of water it is waterlogged.
pub(super) fn placement<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    let there = context.state(context.pos)?;
    let own = (there.block() == block).then_some(there);
    for towards in context.directions() {
        let taken = match own {
            Some(state) => has(state, towards)?,
            None => false,
        };
        if taken || !offered(&context.world, context.pos, towards)? {
            continue;
        }
        let state = match own {
            Some(state) => state,
            None => with(
                block.default_state(),
                properties::WATERLOGGED,
                context.water(context.pos)?,
            )?,
        };
        return with(state, chorus::arm(towards)?, true);
    }
    Err(Refusal::Denied)
}

/// `canSurvive`: it has a face, and each is held.
pub(super) fn survives<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<bool, Refusal> {
    let mut any = false;
    for towards in Direction::ALL {
        if has(state, towards)? {
            if !offered(world, pos, towards)? {
                return Ok(false);
            }
            any = true;
        }
    }
    Ok(any)
}

/// `updateShape`: a face whose hold went goes with it, and the block with its last face.
pub(super) fn shape(
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> Result<BlockState, Refusal> {
    if !has(state, towards)? || can_attach_to(next, towards.opposite() as usize) {
        return Ok(state);
    }
    let state = with(state, chorus::arm(towards)?, false)?;
    for other in Direction::ALL {
        if has(state, other)? {
            return Ok(state);
        }
    }
    Ok(Block::AIR.default_state())
}
