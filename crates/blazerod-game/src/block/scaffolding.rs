//! Scaffolding (`ScaffoldingBlock`, `ScaffoldingBlockItem`): how far it is from what holds it,
//! and where one goes when it is put against more of it.

use blazerod_data::{Block, BlockState, Fluid, properties};

use super::context::FULL;
use super::context::{Context, World};
use super::{Direction, Refusal};
use crate::collision::BlockView;

/// The distance from a support at which scaffolding no longer holds (`getDistance`).
pub(super) const UNSUPPORTED: u8 = 7;

/// `getDistance`: nothing on a sturdy face, that of the scaffolding below, or one more than the
/// nearest beside.
pub(super) fn distance<V: BlockView>(world: &World<V>, pos: [i32; 3]) -> Result<u8, Refusal> {
    let under = Direction::Down.from(pos);
    let below = world.state(under)?;
    let of = |state: BlockState| {
        let scaffolding = state.block() == Block::SCAFFOLDING;
        state.get(properties::DISTANCE).filter(|_| scaffolding)
    };
    let mut distance = of(below).unwrap_or(UNSUPPORTED);
    if below.block() != Block::SCAFFOLDING && world.sturdy(below, under, Direction::Up, FULL) {
        return Ok(0);
    }
    for side in [
        Direction::North,
        Direction::South,
        Direction::West,
        Direction::East,
    ] {
        if let Some(beside) = of(world.state(side.from(pos))?) {
            distance = distance.min(beside.saturating_add(1));
        }
    }
    Ok(distance)
}

/// `state` at `pos` with its distance and its `bottom`: held from the side, over no scaffolding.
pub(super) fn settled<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<BlockState, Refusal> {
    let distance = distance(world, pos)?;
    let below = world.state(Direction::Down.from(pos))?;
    let bottom = distance > 0 && below.block() != Block::SCAFFOLDING;
    state
        .set(properties::DISTANCE, distance)
        .and_then(|state| state.set(properties::BOTTOM, bottom))
        .ok_or(Refusal::Unsupported)
}

/// `updatePlacementContext`: against scaffolding, the block goes to the end of what stands that
/// way: up, ahead of a click on top, or out of the face while sneaking. Elsewhere it needs to
/// hold where it is put.
pub(super) fn aim<V: BlockView>(context: &mut Context<V>) -> Result<(), Refusal> {
    let pos = context.pos;
    if context.state(pos)?.block() != Block::SCAFFOLDING {
        return match distance(&context.world, pos)? {
            UNSUPPORTED => Err(Refusal::Denied),
            _ => Ok(()),
        };
    }
    let used = context.used;
    let towards = match (used.sneaking, used.face) {
        (true, face) => face,
        (false, Direction::Up) => context.horizontal(),
        (false, _) => Direction::Up,
    };
    let level = !matches!(towards, Direction::Down | Direction::Up);
    let mut at = towards.from(pos);
    let mut across = 0;
    while across < UNSUPPORTED && used.heights.contains(&at[1]) {
        if context.state(at)?.block() != Block::SCAFFOLDING {
            if !context.replaceable(at)? {
                break;
            }
            context.pos = at;
            return Ok(());
        }
        at = towards.from(at);
        across += u8::from(level);
    }
    Err(Refusal::Denied)
}

/// Water which may be kept: that of a source, not what flows or falls.
pub(crate) fn still_water(state: BlockState) -> bool {
    state.fluid() == Fluid::WATER && state.fluid_amount() == 8 && !state.fluid_falling()
}

/// `getStateForPlacement`, in water only over a source.
pub(super) fn placed<V: BlockView>(context: &Context<V>) -> Result<BlockState, Refusal> {
    let base = Block::SCAFFOLDING.default_state();
    let full = still_water(context.state(context.pos)?);
    let state = base
        .set(properties::WATERLOGGED, full)
        .ok_or(Refusal::Unsupported)?;
    settled(&context.world, context.pos, state)
}
