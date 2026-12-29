//! `BoneMealItem.useOn`, its `growCrop` half: what grows underwater is not placed yet.

use blazerod_protocol::BlockPos;

use super::Game;
use super::place::Click;
use crate::block;
use crate::collision::BlockView;
use crate::crafting;

/// The level event of the green particles, and how many of them.
const PARTICLES: i32 = 1505;
const AMOUNT: i32 = 15;

impl Game {
    /// Uses the bone meal in `slot` on the clicked block. False if it does nothing to it.
    pub(super) fn bone_meal(&mut self, id: i32, click: Click, slot: usize) -> bool {
        let pos @ BlockPos { x, y, z } = click.pos;
        let (Some(state), Some(heights)) = (
            self.chunks.block_state(x, y, z),
            self.chunks.heights([x, y, z]),
        ) else {
            return false;
        };
        let random = &mut self.loot.level;
        let Some(grown) = block::bonemeal(&self.chunks, heights, [x, y, z], state, random) else {
            return false;
        };
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        // A slot which may not change gives nothing, or it would grow for ever.
        if !playing.player.abilities.instabuild && !playing.player.inventory_mut().take_one(slot) {
            return false;
        }
        for (at, new, flags) in grown.writes {
            self.chunks.change_block(at, new, flags);
        }
        // `Block.popResource` gives nothing under the game rule `block_drops`.
        if let Some(item) = grown.pops.filter(|_| self.block_drops()) {
            self.pop_resource(pos, crafting::stack(item, 1, None));
        }
        self.level_event(PARTICLES, [x, y, z], AMOUNT);
        true
    }
}
