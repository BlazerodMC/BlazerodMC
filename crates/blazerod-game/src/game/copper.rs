//! Honeycomb and axes on copper chests (`HoneycombItem.useOn`, `BlockTransformer`).

use blazerod_data::synced::TAGS;
use blazerod_data::{BlockState, Item, SoundEvent};
use blazerod_protocol::BlockPos;
use blazerod_world::save::GameType;

use super::Game;
use super::place::{BLOCKS_SOURCE, Click};
use super::wear::worn;
use crate::block::{connected, copper};
use crate::collision::BlockView;
use crate::inventory::Slot;
use crate::world_change::UPDATE_ALL;

/// `LevelEvent.PARTICLES_AND_SOUND_WAX_ON`, `PARTICLES_WAX_OFF` and `PARTICLES_SCRAPE`.
const WAX_ON: i32 = 3003;
const WAX_OFF: i32 = 3004;
const SCRAPE: i32 = 3005;

pub(super) fn is_axe(item: Item) -> bool {
    let tags = TAGS.iter().find(|t| t.registry == "minecraft:item");
    let axes = tags.and_then(|t| t.tags.iter().find(|t| t.0 == "minecraft:axes"));
    axes.is_some_and(|t| t.1.contains(&item.id()))
}

/// The other half of a double chest at `pos`.
fn other_half(pos: [i32; 3], state: BlockState) -> Option<[i32; 3]> {
    let (kind, towards) = connected(state)?;
    (kind != blazerod_data::properties::Type::Single).then(|| towards.from(pos))
}

impl Game {
    /// The honeycomb or the axe in `slot` on the block clicked: false if it does nothing to it,
    /// which all but the copper chests are so far. The client has played it all already.
    pub(super) fn work_copper(&mut self, id: i32, click: Click, slot: usize, item: Item) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let pos = [x, y, z];
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return false;
        };
        let comb = item == Item::HONEYCOMB;
        let found = if comb {
            let block = copper::waxed(state.block());
            block.map(|block| (block, WAX_ON, SoundEvent::ITEM_HONEYCOMB_WAX_ON))
        } else {
            copper::scraped(state.block()).map(|(block, wax)| match wax {
                true => (block, WAX_OFF, SoundEvent::ITEM_AXE_WAX_OFF),
                false => (block, SCRAPE, SoundEvent::ITEM_AXE_SCRAPE),
            })
        };
        let other = other_half(pos, state);
        let (Some((block, event, sound)), Some(playing)) = (found, self.players.get_mut(&id))
        else {
            return false;
        };
        if playing.player.game_mode != GameType::Creative {
            let inventory = playing.player.inventory_mut();
            if comb {
                inventory.take_one(slot);
            } else if let Slot::Stack(stack) = &inventory.slots[slot] {
                let left = worn(stack, 1, &mut self.loot.level);
                inventory.slots[slot] = left.map_or(Slot::Empty, Slot::Stack);
            }
            playing.send_slots(&[slot]);
        }
        // The other half follows by itself, as its neighbour changed.
        self.chunks
            .change_block(pos, copper::as_block(state, block), UPDATE_ALL);
        let centre = pos.map(|c| f64::from(c) + 0.5);
        let sound = i32::from(sound.id());
        self.play_sound(Some(id), centre, sound, BLOCKS_SOURCE, 1.0, 1.0);
        self.level_event_except(Some(id), event, pos, 0);
        if let Some(other) = other {
            self.level_event_except(Some(id), event, other, 0);
            // The honeycomb is heard once for each half, both times at the one clicked.
            if comb {
                self.play_sound(Some(id), centre, sound, BLOCKS_SOURCE, 1.0, 1.0);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
