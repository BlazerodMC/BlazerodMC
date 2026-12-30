//! A click on a campfire (`CampfireBlock.useItemOn`, and `ShovelItem.useOn` of a sneaking
//! player), and what is sent of what lies on it.

use blazerod_data::{BlockState, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_protocol::play::{BlockEntityData, Clientbound};
use blazerod_world::save::GameType;

use super::place::Click;
use super::{Game, Out, SHIFT, encoded};
use crate::collision::BlockView;
use crate::inventory::{OFFHAND, Slot, item_tagged};
use crate::world_change::UPDATE_ALL;
use crate::{block_entity, campfire};

/// The level event of a fire which is put out (`SOUND_EXTINGUISH_FIRE`).
const EXTINGUISHED_EVENT: i32 = 1009;

impl Game {
    /// Lays food on a campfire, or puts it out. False if the click does neither, and goes on.
    pub(super) fn use_campfire(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let pos = [x, y, z];
        let (Some(playing), Some(state)) =
            (self.players.get(&id), self.chunks.block_state(x, y, z))
        else {
            return false;
        };
        let mode = playing.player.game_mode;
        if !campfire::is_campfire(state.block()) || mode == GameType::Spectator {
            return false;
        }
        let selected = usize::from(playing.player.selected_slot);
        let inventory = playing.player.inventory();
        let slot = if click.offhand { OFFHAND } else { selected };
        let held = &inventory.slots[slot];
        let Slot::Stack(stack) = held else {
            return false;
        };
        // Sneaking with something in a hand, as this one is, leaves the block alone.
        let sneaking = playing.body.data.flag(SHIFT);
        if !sneaking && campfire::recipe(held).is_some() {
            let stack = stack.clone();
            let kept = playing.player.abilities.instabuild;
            // With no room it takes the click all the same (`CONSUME`).
            if self.chunks.place_food(pos, &stack) {
                if !kept && let Some(playing) = self.players.get_mut(&id) {
                    playing.player.inventory_mut().take_one(slot);
                }
                self.swing_arm_of_all(id, click.offhand);
            }
            return true;
        }
        // The shovel itself puts it out too, though not from below.
        let by_item = sneaking && (mode == GameType::Adventure || click.face == Face::Down);
        if by_item || !item_tagged(stack.kind.item, "minecraft:douses_campfires") {
            return false;
        }
        let Some(out) = doused(state) else {
            return false;
        };
        self.level_event(EXTINGUISHED_EVENT, pos, 0);
        self.chunks.change_block(pos, out, UPDATE_ALL);
        self.damage_item(id, slot, 1);
        true
    }

    /// What a client is sent of the campfire at `at`, if there is one.
    pub(super) fn campfire_data(&self, at @ [x, y, z]: [i32; 3]) -> Option<Out> {
        let block = self.chunks.block_state(x, y, z)?.block();
        if !campfire::is_campfire(block) {
            return None;
        }
        let kind = block_entity::kind(block)?;
        let tag = block_entity::update_tag(kind, self.chunks.block_entity(at)?);
        let position = BlockPos { x, y, z };
        let data = BlockEntityData {
            position,
            kind,
            tag,
        };
        encoded(&Clientbound::BlockEntityData(data)).ok()
    }
}

/// A lit one, put out.
fn doused(state: BlockState) -> Option<BlockState> {
    let lit = state.get(properties::LIT) == Some(true);
    lit.then(|| state.set(properties::LIT, false)).flatten()
}

#[cfg(test)]
mod tests;
