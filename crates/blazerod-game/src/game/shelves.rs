//! The click on the front of a shelf: the stack in hand for the one of the third clicked, or,
//! with a signal, hotbar slots for the whole row (`ShelfBlock.useItemOn`).

use blazerod_data::{BlockState, SoundEvent, properties};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_world::save::GameType;

use super::Game;
use super::place::{BLOCKS_SOURCE, Click};
use crate::block::shelves;
use crate::inventory::Slot;

/// The three places of a shelf.
const PLACES: usize = 3;
/// The slots of the hotbar.
const HOTBAR: usize = 9;

/// Where on the front the click points, across from the left as seen and up, each from 0 to 1;
/// `None` on another face (`SelectableSlotContainer.getHitSlot`).
pub(super) fn front_hit(state: BlockState, click: Click) -> Option<[f32; 2]> {
    let [x, y, z] = click.cursor;
    let across = match (state.get(properties::FACING)?, click.face) {
        (properties::Facing::North, Face::North) => 1.0 - x,
        (properties::Facing::South, Face::South) => x,
        (properties::Facing::West, Face::West) => z,
        (properties::Facing::East, Face::East) => 1.0 - z,
        _ => return None,
    };
    Some([across, y])
}

/// Which of the three the click points at, the left one as seen being the first.
fn place_hit(state: BlockState, click: Click) -> Option<usize> {
    let [across, _] = front_hit(state, click)?;
    let third = (across * 16.0 / (16.0 / PLACES as f32)).floor();
    Some((third as usize).min(PLACES - 1))
}

/// An entry which cannot be read never moves: neither side would save it where it went.
fn unreadable(slot: &Slot) -> bool {
    matches!(slot, Slot::Unreadable(_))
}

impl Game {
    /// False if the click is not for the shelf, and goes on.
    pub(super) fn use_shelf(&mut self, id: i32, click: Click, state: BlockState) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let pos = [x, y, z];
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        if playing.player.game_mode == GameType::Spectator {
            return false;
        }
        let Some(place) = place_hit(state, click) else {
            return false;
        };
        if state.get(properties::POWERED) == Some(true) {
            self.swap_row(id, pos);
            return true;
        }
        self.swap_one(id, pos, place)
    }

    /// The stack in hand for the one in `place`. False with nothing on either side.
    fn swap_one(&mut self, id: i32, pos: [i32; 3], place: usize) -> bool {
        let Some(mut held) = self.chunks.container(pos).map(<[Slot]>::to_vec) else {
            return true;
        };
        let Some(playing) = self.players.get_mut(&id) else {
            return false;
        };
        let selected = usize::from(playing.player.selected_slot);
        let kept = playing.player.abilities.instabuild;
        let inventory = playing.player.inventory_mut();
        if !inventory.may_change(selected) || unreadable(&held[place]) {
            return true;
        }
        let hand = std::mem::replace(&mut inventory.slots[selected], Slot::Empty);
        let removed = std::mem::replace(&mut held[place], hand.clone());
        let (gave, took) = (hand != Slot::Empty, removed != Slot::Empty);
        if !gave && !took {
            return false;
        }
        // With infinite materials, what is put down stays in an otherwise empty hand.
        inventory.slots[selected] = if kept && !took { hand } else { removed };
        playing.send_slots(&[selected]);
        self.chunks.set_container(pos, &held);
        self.chunks.show_items(pos);
        let sound = match (took, gave) {
            (true, false) => SoundEvent::BLOCK_SHELF_TAKE_ITEM,
            (true, true) => SoundEvent::BLOCK_SHELF_SINGLE_SWAP,
            (false, _) => SoundEvent::BLOCK_SHELF_PLACE_ITEM,
        };
        self.shelf_sound(pos, sound);
        self.swing_arm_of_all(id, false);
        true
    }

    /// The right end of the hotbar for what the whole row holds, three slots a shelf.
    fn swap_row(&mut self, id: i32, pos: [i32; 3]) {
        let row = shelves::row(&self.chunks, pos);
        let mut changed = Vec::new();
        for (part, &shelf) in row.iter().enumerate() {
            let Some(mut held) = self.chunks.container(shelf).map(<[Slot]>::to_vec) else {
                continue;
            };
            let Some(playing) = self.players.get_mut(&id) else {
                return;
            };
            // States written by hand make rows of five: what has no slot left is passed over.
            let Some(first) = HOTBAR.checked_sub((row.len() - part) * PLACES) else {
                continue;
            };
            let inventory = playing.player.inventory_mut();
            for (slot, on_shelf) in (first..).zip(&mut held) {
                if !inventory.may_change(slot) || unreadable(on_shelf) {
                    continue;
                }
                if inventory.slots[slot] != Slot::Empty || *on_shelf != Slot::Empty {
                    std::mem::swap(&mut inventory.slots[slot], on_shelf);
                    changed.push(slot);
                }
            }
            self.chunks.set_container(shelf, &held);
            self.chunks.show_items(shelf);
        }
        if changed.is_empty() {
            return;
        }
        if let Some(playing) = self.players.get_mut(&id) {
            playing.send_slots(&changed);
        }
        self.shelf_sound(pos, SoundEvent::BLOCK_SHELF_MULTI_SWAP);
        self.swing_arm_of_all(id, false);
    }

    fn shelf_sound(&mut self, pos: [i32; 3], sound: SoundEvent) {
        let centre = pos.map(|c| f64::from(c) + 0.5);
        let sound = i32::from(sound.id());
        self.play_sound(None, centre, sound, BLOCKS_SOURCE, 1.0, 1.0);
    }
}

#[cfg(test)]
mod tests;
