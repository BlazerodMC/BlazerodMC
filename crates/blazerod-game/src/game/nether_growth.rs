//! Bone meal on the nylium and the fungi of the Nether (`NyliumBlock`, `NetherFungusBlock`):
//! both grow a feature of vanilla's data, as a sapling grows its tree.

use blazerod_data::{Block, BlockState};
use blazerod_worldgen::random::RandomSource;

use super::Game;
use crate::block::has_tag;
use crate::collision::BlockView;

/// `isBonemealSuccess` of a fungus.
const GROWS: f32 = 0.4;

/// Whether bone meal on `state` is for here.
pub(super) fn takes(state: BlockState) -> bool {
    has_tag(state.block(), "minecraft:nylium")
        || matches!(state.block(), Block::CRIMSON_FUNGUS | Block::WARPED_FUNGUS)
}

impl Game {
    /// Bone meal on the nylium or the fungus `state` at `pos`: false if it takes none, or
    /// `spend` gives none.
    pub(super) fn grow_in_nether(
        &mut self,
        pos @ [x, y, z]: [i32; 3],
        state: BlockState,
        spend: impl FnOnce(&mut Self) -> bool,
    ) -> bool {
        let above = [x, y + 1, z];
        let inside = |[_, at, _]: [i32; 3]| {
            let heights = self.chunks.heights(pos);
            heights.is_some_and(|heights| heights.contains(&at))
        };
        let on = |ground: Block| {
            let below = self.chunks.block_state(x, y - 1, z);
            below.is_some_and(|below| below.block() == ground)
        };
        // The feature, where it starts, and the chance it has.
        let (feature, at, chance) = match state.block() {
            Block::CRIMSON_FUNGUS if on(Block::CRIMSON_NYLIUM) && inside(above) => {
                ("minecraft:crimson_fungus_planted", pos, Some(GROWS))
            }
            Block::WARPED_FUNGUS if on(Block::WARPED_NYLIUM) && inside(above) => {
                ("minecraft:warped_fungus_planted", pos, Some(GROWS))
            }
            block if has_tag(block, "minecraft:nylium") => {
                let open = self.chunks.block_state(x, y + 1, z);
                if !(inside(above) && open.is_some_and(BlockState::air)) {
                    return false;
                }
                ("minecraft:nylium_bonemeal", above, None)
            }
            _ => return false,
        };
        if !spend(self) {
            return false;
        }
        if chance.is_none_or(|chance| self.loot.level.next_float() < chance)
            && let Some(feature) = self.tree(feature, at)
        {
            self.build(&feature, at);
        }
        true
    }
}

#[cfg(test)]
mod tests;
