//! Flower pots (`FlowerPotBlock`): a plant goes into an empty one, and a hand takes it back.

use blazerod_data::{Block, Item};
use blazerod_protocol::BlockPos;
use blazerod_world::save::GameType;

use super::Game;
use super::place::{Click, asks_the_block, clicks_the_block};
use crate::collision::BlockView;
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// The pot which holds `item`, if there is one.
fn potted(item: Item) -> Option<Block> {
    let name = item.name().strip_prefix("minecraft:")?;
    let name = match name {
        "azalea" => "azalea_bush",
        "flowering_azalea" => "flowering_azalea_bush",
        name => name,
    };
    Block::from_name(&format!("minecraft:potted_{name}"))
}

/// What grows in the pot `block`; none in an empty one, or in another block.
fn content(block: Block) -> Option<Item> {
    let name = block.name().strip_prefix("minecraft:potted_")?;
    let name = match name {
        "azalea_bush" => "azalea",
        "flowering_azalea_bush" => "flowering_azalea",
        name => name,
    };
    Item::from_name(&format!("minecraft:{name}"))
}

impl Game {
    /// Whether the clicked block is a flower pot which takes the click.
    pub(super) fn use_flower_pot(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let (Some(playing), Some(state)) =
            (self.players.get(&id), self.chunks.block_state(x, y, z))
        else {
            return false;
        };
        let spectator = playing.player.game_mode == GameType::Spectator;
        if state.block().interaction() != "FlowerPotBlock"
            || spectator
            || !asks_the_block(playing, click)
        {
            return false;
        }
        let selected = usize::from(playing.player.selected_slot);
        let slot = if click.offhand { OFFHAND } else { selected };
        let kept = playing.player.abilities.instabuild;
        let held = match &playing.player.inventory().slots[slot] {
            Slot::Stack(stack) => potted(stack.kind.item),
            _ => None,
        };
        let empty = state.block() == Block::FLOWER_POT;
        if let Some(pot) = held {
            // A full pot takes the click and nothing else.
            if empty {
                let pot = pot.default_state();
                self.chunks.change_block([x, y, z], pot, UPDATE_ALL);
                if !kept && let Some(playing) = self.players.get_mut(&id) {
                    playing.player.inventory_mut().take_one(slot);
                    playing.send_slots(&[slot]);
                }
                self.swing_arm(id, click.offhand);
            }
            return true;
        }
        if click.offhand || !clicks_the_block(playing, click) {
            return false;
        }
        if let Some(item) = content(state.block()) {
            self.give_plant(id, item);
            let pot = Block::FLOWER_POT.default_state();
            self.chunks.change_block([x, y, z], pot, UPDATE_ALL);
            self.swing_arm(id, false);
        }
        true
    }

    /// `addItem`, and `drop` of what does not fit.
    fn give_plant(&mut self, id: i32, item: Item) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let creative = playing.player.game_mode == GameType::Creative;
        let selected = playing.player.selected_slot.into();
        let inventory = playing.player.inventory_mut();
        let mut plant = Stack::plain(item, 1);
        inventory.built += plant.kind.weight;
        // Only stacks which share their kind combine.
        inventory.adopt(&mut plant);
        let changed = inventory.add(&mut plant, selected, creative);
        if plant.count > 0 {
            playing.drop_item(plant, false);
        }
        playing.send_slots(&changed.unwrap_or_default());
        self.spawn_tosses(id);
    }
}

#[cfg(test)]
mod tests;
