//! Templates placed while a chunk is made: their blocks join with the rules of a running
//! world, which `blazerod-worldgen` does not hold.

use blazerod_data::BlockState;
use blazerod_worldgen::feature::Level as _;
use blazerod_worldgen::region::Region;

use crate::block::{Direction, update_shape};
use crate::collision::BlockView;

/// The region being made, as the rules of blocks see a world.
struct Made<'a, 'b>(&'a Region<'b>);

impl BlockView for Made<'_, '_> {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.can_write([x, y, z]).then(|| self.0.block([x, y, z]))
    }
}

/// The `Connect` of a template.
#[must_use]
pub fn connect(
    region: &Region<'_>,
    pos: [i32; 3],
    state: BlockState,
    towards: usize,
    neighbour: BlockState,
) -> BlockState {
    let heights = region.min_y()..=region.max_y();
    let towards = Direction::ALL[towards];
    update_shape(&Made(region), heights, pos, state, towards, neighbour)
}
