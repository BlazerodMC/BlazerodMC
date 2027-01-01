//! `BoneMealItem.useOn`, its `growCrop` half: what grows underwater is not placed yet.

use blazerod_protocol::BlockPos;
use blazerod_worldgen::random::RandomSource;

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
        self.grow(click.pos, |game| {
            let Some(playing) = game.players.get_mut(&id) else {
                return false;
            };
            // A slot which may not change gives nothing, or it would grow for ever.
            playing.player.abilities.instabuild || playing.player.inventory_mut().take_one(slot)
        })
    }

    /// Grows what stands at `pos`, if bone meal does anything to it and `spend` gives one.
    pub(super) fn grow(&mut self, pos: BlockPos, spend: impl FnOnce(&mut Self) -> bool) -> bool {
        let BlockPos { x, y, z } = pos;
        let (Some(state), Some(heights)) = (
            self.chunks.block_state(x, y, z),
            self.chunks.heights([x, y, z]),
        ) else {
            return false;
        };
        if super::nether_growth::takes(state) {
            let grew = self.grow_in_nether([x, y, z], state, spend);
            if grew {
                self.level_event(PARTICLES, [x, y, z], AMOUNT);
            }
            return grew;
        }
        // A tree is built by the game, the rest is a list of writes.
        let grown = match self.tree_takes_bone_meal([x, y, z], state) {
            Some(false) => return false,
            Some(true) => None,
            None => {
                let random = &mut self.loot.level;
                match block::bonemeal(&self.chunks, heights, [x, y, z], state, random) {
                    Some(grown) => Some(grown),
                    None => return false,
                }
            }
        };
        if !spend(self) {
            return false;
        }
        if let Some(grown) = grown {
            for (at, new, flags) in grown.writes {
                self.chunks.change_block(at, new, flags);
            }
            // `Block.popResource` gives nothing under the game rule `block_drops`.
            if let Some(item) = grown.pops.filter(|_| self.block_drops()) {
                self.pop_resource(pos, crafting::stack(item, 1, None));
            }
        } else if self.loot.level.next_float() < 0.45 {
            // `isBonemealSuccess`: the bone meal is spent either way.
            self.advance_sapling([x, y, z], state);
        }
        self.level_event(PARTICLES, [x, y, z], AMOUNT);
        true
    }
}
