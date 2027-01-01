//! A click on a full hive (`BeehiveBlock.useItemOn`): shears take its combs, a glass bottle its
//! honey. No bee is made yet: those saved in it stay there, whatever smoke there is below.

use blazerod_data::{Block, Item, SoundEvent, properties};
use blazerod_protocol::BlockPos;
use blazerod_world::save::GameType;

use super::place::{BLOCKS_SOURCE, Click};
use super::{Game, SHIFT};
use crate::collision::BlockView;
use crate::inventory::{OFFHAND, Slot, Stack};

impl Game {
    /// Whether the clicked block is a full hive and the hand holds what empties it.
    pub(super) fn use_hive(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let (Some(playing), Some(state)) =
            (self.players.get(&id), self.chunks.block_state(x, y, z))
        else {
            return false;
        };
        let hive = matches!(state.block(), Block::BEEHIVE | Block::BEE_NEST);
        let full = state.get(properties::HONEY_LEVEL) >= Some(5);
        // Sneaking with something in a hand, as this one is, leaves the block alone.
        if !hive
            || !full
            || playing.player.game_mode == GameType::Spectator
            || playing.body.data.flag(SHIFT)
        {
            return false;
        }
        let selected = usize::from(playing.player.selected_slot);
        let slot = if click.offhand { OFFHAND } else { selected };
        let Slot::Stack(held) = &playing.player.inventory().slots[slot] else {
            return false;
        };
        let at = playing.player.position;
        match held.kind.item {
            Item::SHEARS => {
                let shears = held.clone();
                self.drop_honeycombs(click.pos, state, &shears);
                let sound = i32::from(SoundEvent::BLOCK_BEEHIVE_SHEAR.id());
                self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, 1.0);
                self.damage_item(id, slot, 1);
            }
            Item::GLASS_BOTTLE => {
                // The click predicted the sound.
                let sound = i32::from(SoundEvent::ITEM_BOTTLE_FILL.id());
                self.play_sound(Some(id), at, sound, BLOCKS_SOURCE, 1.0, 1.0);
                self.bottle_honey(id, slot);
            }
            _ => return false,
        }
        self.empty_hive([x, y, z], state);
        self.swing_arm(id, click.offhand);
        true
    }

    /// A bottle of the stack in `slot`, in creative mode too, becomes a bottle of honey.
    fn bottle_honey(&mut self, id: i32, slot: usize) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let inventory = playing.player.inventory_mut();
        let honey = Stack::plain(Item::HONEY_BOTTLE, 1);
        inventory.take_one(slot);
        let emptied = inventory.slots[slot] == Slot::Empty;
        if emptied {
            inventory.slots[slot] = Slot::Stack(honey.clone());
        }
        playing.send_slots(&[slot]);
        if !emptied {
            self.give_or_drop(id, honey);
        }
    }
}

#[cfg(test)]
mod tests;
