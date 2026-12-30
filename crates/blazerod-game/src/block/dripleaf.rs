//! Big dripleaf (`BigDripleafBlock`, `BigDripleafStemBlock`): a leaf on a column of stems.

use blazerod_data::{Block, BlockState, properties};

use super::context::{Context, World, has_tag};
use super::family::with;
use super::{Direction, Refusal};
use crate::collision::BlockView;

const SOIL: &str = "minecraft:supports_big_dripleaf";

fn is_part(block: Block) -> bool {
    block == Block::BIG_DRIPLEAF || block == Block::BIG_DRIPLEAF_STEM
}

/// `getStateForPlacement`: it faces as the dripleaf below does, else the player.
pub(super) fn placement<V: BlockView>(context: &Context<V>) -> Result<BlockState, Refusal> {
    let below = context.state(Direction::Down.from(context.pos))?;
    let facing = match below.get(properties::FACING) {
        Some(facing) if is_part(below.block()) => facing,
        _ => context.horizontal().opposite().facing(),
    };
    let state = with(
        Block::BIG_DRIPLEAF.default_state(),
        properties::FACING,
        facing,
    )?;
    with(state, properties::WATERLOGGED, context.water(context.pos)?)
}

/// `canSurvive`: a stem stands under a leaf or a stem, both on more of the plant or on its soil.
pub(super) fn survives<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<bool, Refusal> {
    let stem = state.block() == Block::BIG_DRIPLEAF_STEM;
    let below = world.state(Direction::Down.from(pos))?.block();
    let stands = has_tag(below, SOIL)
        || below == Block::BIG_DRIPLEAF_STEM
        || (!stem && below == Block::BIG_DRIPLEAF);
    Ok(stands && (!stem || is_part(world.state(Direction::Up.from(pos))?.block())))
}

/// `updateShape` of the leaf: it goes with what it stands on, and under another leaf it is a
/// stem.
pub(super) fn shape<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> Result<BlockState, Refusal> {
    if towards == Direction::Down && !survives(world, pos, state)? {
        return Ok(Block::AIR.default_state());
    }
    if towards != Direction::Up || next.block() != Block::BIG_DRIPLEAF {
        return Ok(state);
    }
    let stem = Block::BIG_DRIPLEAF_STEM.default_state();
    let facing = state.get(properties::FACING).ok_or(Refusal::Unsupported)?;
    let water = state.get(properties::WATERLOGGED);
    let water = water.ok_or(Refusal::Unsupported)?;
    with(
        with(stem, properties::FACING, facing)?,
        properties::WATERLOGGED,
        water,
    )
}
