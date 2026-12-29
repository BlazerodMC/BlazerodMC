//! `vines` (`VinesFeature`): one vine against the first side which holds it.

use blazerod_data::Block;

use super::{Level, offset_by, survival::can_attach_to};
use crate::region::Region;

/// The sides a vine hangs on, in the order of `Direction`: its property, where the
/// neighbour is and the face of the neighbour it is stuck to.
const SIDES: [(&str, [i32; 3], usize); 5] = [
    ("up", [0, 1, 0], 0),
    ("north", [0, 0, -1], 3),
    ("south", [0, 0, 1], 2),
    ("west", [-1, 0, 0], 5),
    ("east", [1, 0, 0], 4),
];

pub(super) fn place(region: &mut Region<'_>, origin: [i32; 3]) -> bool {
    if !region.block(origin).air() {
        return false;
    }
    for (side, offset, face) in SIDES {
        if can_attach_to(region.block(offset_by(origin, offset)), face) {
            let vine = Block::VINE.default_state();
            let vine = vine.with_property(side, "true").unwrap_or(vine);
            region.set_block(origin, vine, 2);
            return true;
        }
    }
    false
}
