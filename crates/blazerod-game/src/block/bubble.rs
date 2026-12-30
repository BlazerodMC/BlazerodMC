//! Bubble columns (`BubbleColumnBlock`, and what `LiquidBlock` does for them): the water
//! over soul sand or magma turns into one, from the bottom up.

use blazerod_data::{Block, BlockState, properties};

use super::context::has_tag;
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_CLIENTS;

/// The delay of the tick which water over one of these blocks asks for.
pub(crate) const RISE_DELAY: i32 = 20;
/// That of a column which may have to change.
pub(crate) const CHECK_DELAY: i32 = 5;

/// Whether water over `below` turns into a column.
pub(crate) fn starts_column(below: Block) -> bool {
    has_tag(below, "minecraft:enables_bubble_column_push_up")
        || has_tag(below, "minecraft:enables_bubble_column_drag_down")
}

/// Whether a column stands on `below` (`BubbleColumnBlock.canSurvive`).
pub(crate) fn holds_column(below: Block) -> bool {
    below == Block::BUBBLE_COLUMN || starts_column(below)
}

/// A block of water which is a source, not one holding water.
pub(crate) fn is_source(state: BlockState) -> bool {
    state == Block::WATER.default_state()
}

/// Whether a column can take the place of `state`.
pub(crate) fn can_occupy(state: BlockState) -> bool {
    state.block() == Block::BUBBLE_COLUMN || is_source(state)
}

/// What takes the place of `state`, over `below`.
fn column_state(below: BlockState, state: BlockState) -> BlockState {
    let column = Block::BUBBLE_COLUMN.default_state();
    if below.block() == Block::BUBBLE_COLUMN {
        below
    } else if has_tag(below.block(), "minecraft:enables_bubble_column_push_up") {
        column.set(properties::DRAG, false).unwrap_or(column)
    } else if has_tag(below.block(), "minecraft:enables_bubble_column_drag_down") {
        column
    } else if state.block() == Block::BUBBLE_COLUMN {
        Block::WATER.default_state()
    } else {
        state
    }
}

impl LoadedChunks {
    /// `BubbleColumnBlock.updateColumn`: the water or column at `pos` and above it becomes
    /// what the block below `pos` makes of it, up to where it no longer changes.
    pub(crate) fn update_bubble_column(&mut self, pos: [i32; 3]) {
        let [x, mut y, z] = pos;
        let Some(state) = self.block_state(x, y, z).filter(|&state| can_occupy(state)) else {
            return;
        };
        let below = self.block_state(x, y - 1, z);
        let column = column_state(below.unwrap_or(Block::AIR.default_state()), state);
        self.change_block(pos, column, UPDATE_CLIENTS);
        loop {
            y += 1;
            let above = self.block_state(x, y, z);
            if !above.is_some_and(can_occupy)
                || !self.change_block([x, y, z], column, UPDATE_CLIENTS)
            {
                return;
            }
        }
    }
}
