//! Concrete powder, which turns into concrete as soon as water touches it.

use blazerod_data::Block;

use super::context::{FULL, World, is_water_at};
use super::{Direction, Refusal};
use crate::collision::BlockView;

/// The concrete which the powder `block` hardens into, if water is beside it or above it: a
/// neighbour which holds water, unless its face towards the powder is whole. Water below never
/// does it.
pub(super) fn hardened<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    block: Block,
) -> Result<Option<Block>, Refusal> {
    use Direction::{East, North, South, Up, West};
    for towards in [Up, North, South, West, East] {
        let next = world.state(towards.from(pos))?;
        if is_water_at(next) && !world.sturdy(next, pos, towards.opposite(), FULL) {
            return concrete(block).map(Some);
        }
    }
    Ok(None)
}

/// The concrete of the colour of the powder `block`.
pub(super) fn concrete(block: Block) -> Result<Block, Refusal> {
    let name = block.name().strip_suffix("_powder");
    name.and_then(Block::from_name).ok_or(Refusal::Unsupported)
}

#[cfg(test)]
mod tests;
