//! The anvil in the world: its window, what a taking costs and how it wears the block.

use blazerod_data::{Block, BlockState};
use blazerod_protocol::BlockPos;
use blazerod_text::Text;
use blazerod_worldgen::random::RandomSource;

use super::Open;
use crate::collision::BlockView as _;
use crate::game::Game;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

/// The ID of its menu type (`MenuType.ANVIL`).
const MENU: i32 = 9;
/// `levelEvent`: the anvil breaks, or is used.
const BROKEN_EVENT: i32 = 1029;
const USED_EVENT: i32 = 1030;
/// How often a taking wears the block.
const WEAR_CHANCE: f32 = 0.12;

/// The tag `#minecraft:anvil`.
pub(in crate::game) fn is_anvil(block: Block) -> bool {
    matches!(
        block,
        Block::ANVIL | Block::CHIPPED_ANVIL | Block::DAMAGED_ANVIL
    )
}

/// `AnvilBlock.damage`: the next state of wear, facing the same way; `None` when it breaks.
pub(in crate::game) fn worn(state: BlockState) -> Option<BlockState> {
    let next = match state.block() {
        Block::ANVIL => Block::CHIPPED_ANVIL,
        Block::CHIPPED_ANVIL => Block::DAMAGED_ANVIL,
        _ => return None,
    };
    Some(next.default_state().with_properties_of(state))
}

impl Game {
    /// `openMenu` of the anvil at `pos` (`AnvilBlock.useWithoutItem`).
    pub(in crate::game) fn open_anvil(&mut self, id: i32, pos: BlockPos) {
        let title = Text::translatable("container.repair");
        self.open_menu(id, MENU, &title, Open::Anvil(pos), &mut []);
    }

    /// `AnvilMenu.onTake`, once the inputs are used: the levels, then the wear and its sound.
    pub(super) fn forged(&mut self, id: i32, pos: BlockPos, levels: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.player.give_levels(-levels);
        let creative = playing.player.abilities.instabuild;
        let at = [pos.x, pos.y, pos.z];
        let state = self.chunks.block_state(pos.x, pos.y, pos.z);
        let state = state.filter(|state| is_anvil(state.block()));
        let mut event = USED_EVENT;
        if let Some(state) = state
            && !creative
            && self.entities.random.next_float() < WEAR_CHANCE
        {
            match worn(state) {
                Some(next) => self.chunks.change_block(at, next, UPDATE_CLIENTS),
                None => {
                    event = BROKEN_EVENT;
                    let air = Block::AIR.default_state();
                    self.chunks.change_block(at, air, UPDATE_ALL)
                }
            };
        }
        self.level_event(event, at, 0);
    }
}
