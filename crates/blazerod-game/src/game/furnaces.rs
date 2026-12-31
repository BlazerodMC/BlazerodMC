//! The block entities which tick: the furnaces, brewing stands and campfires of the world.

use blazerod_data::properties;
use blazerod_protocol::BlockPos;

use super::Game;
use crate::brewing;
use crate::chunk_levels::BLOCK_TICKING_LEVEL;
use crate::collision::BlockView;
use crate::loaded_chunks::News;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

/// The level event of a brew which ends (`SOUND_BREWING_STAND_BREW`).
const BREWED_EVENT: i32 = 1035;

impl Game {
    /// `Level.tickBlockEntities`: the furnaces, brewing stands and campfires of the chunks which
    /// tick blocks.
    pub(super) fn tick_block_entities(&mut self) {
        // Vanilla ticks moving pistons and furnaces from one list; here the pistons go first.
        self.tick_pistons();
        let tickets = &self.tickets;
        let ticking = |at| {
            let levels = tickets.levels(at);
            levels.loading <= BLOCK_TICKING_LEVEL && levels.simulation <= BLOCK_TICKING_LEVEL
        };
        for (pos, news) in self.chunks.tick_containers(ticking) {
            let [x, y, z] = pos;
            match news {
                News::Furnace(ticked) => {
                    if let Some(lit) = ticked.lit
                        && let Some(state) = self.chunks.block_state(x, y, z)
                        && let Some(new) = state.set(properties::LIT, lit)
                    {
                        self.chunks.change_block(pos, new, UPDATE_ALL);
                    }
                    if let Some(stack) = ticked.dropped {
                        self.scatter(pos.map(f64::from), &stack);
                    }
                }
                News::Brewing(ticked) => self.brewing_news(pos, ticked),
                News::Campfire(done) => {
                    for stack in done {
                        self.scatter(pos.map(f64::from), &stack);
                    }
                    // Nobody has it open.
                    continue;
                }
            }
            let at = BlockPos { x, y, z };
            self.show_to_viewers([Some(at), None], None);
        }
        // Vanilla ticks hoppers from the same list as furnaces; here they go after.
        self.draw_compared_loot();
        self.tick_hoppers();
        self.tick_spawners();
        self.tick_workers();
        self.tick_detectors();
        self.send_container_data();
    }

    /// What the tick of the brewing stand at `pos` did to the world.
    fn brewing_news(&mut self, pos: [i32; 3], ticked: brewing::Ticked) {
        let [x, y, z] = pos;
        for stack in ticked.dropped {
            self.scatter(pos.map(f64::from), &stack);
        }
        if ticked.brewed {
            self.level_event(BREWED_EVENT, pos, 0);
        }
        let Some(bottles) = ticked.bottles else {
            return;
        };
        let Some(mut state) = self.chunks.block_state(x, y, z) else {
            return;
        };
        let shown = [
            properties::HAS_BOTTLE_0,
            properties::HAS_BOTTLE_1,
            properties::HAS_BOTTLE_2,
        ];
        for (property, bottle) in shown.into_iter().zip(bottles) {
            state = state.set(property, bottle).unwrap_or(state);
        }
        self.chunks.change_block(pos, state, UPDATE_CLIENTS);
    }
}

#[cfg(test)]
mod brewing_menu_tests;
#[cfg(test)]
mod brewing_tests;
#[cfg(test)]
mod menu_tests;
#[cfg(test)]
mod tests;
