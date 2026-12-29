//! The furnaces of the world, ticked as block entities are.

use blazerod_data::properties;
use blazerod_protocol::BlockPos;

use super::Game;
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::BlockView;
use crate::world_change::UPDATE_ALL;

impl Game {
    /// `Level.tickBlockEntities`, of which furnaces are the only ones which tick: those of the
    /// chunks which tick blocks.
    pub(super) fn tick_block_entities(&mut self) {
        let tickets = &self.tickets;
        let ticking = |at| {
            let levels = tickets.levels(at);
            levels.loading <= BLOCK_TICKING_LEVEL && levels.simulation <= BLOCK_TICKING_LEVEL
        };
        let news = self.chunks.tick_furnaces(ticking);
        for (pos, ticked) in news {
            let [x, y, z] = pos;
            if let Some(lit) = ticked.lit
                && let Some(state) = self.chunks.block_state(x, y, z)
                && let Some(new) = state.set(properties::LIT, lit)
            {
                self.chunks.change_block(pos, new, UPDATE_ALL);
            }
            if let Some(stack) = ticked.dropped {
                self.scatter(pos.map(f64::from), &stack);
            }
            let at = BlockPos { x, y, z };
            self.show_to_viewers([Some(at), None], None);
        }
        self.send_furnace_data();
    }
}

#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod tests;
