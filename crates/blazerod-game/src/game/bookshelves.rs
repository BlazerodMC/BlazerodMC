//! A hand on the front of a chiseled bookshelf: the book of the slot clicked put in or taken
//! out (`ChiseledBookShelfBlock`).

use blazerod_data::{Block, Item, SoundEvent};
use blazerod_protocol::BlockPos;
use blazerod_world::save::GameType;

use super::Game;
use super::place::{BLOCKS_SOURCE, Click, asks_the_block, clicks_the_block};
use super::shelves::front_hit;
use crate::collision::BlockView;
use crate::inventory::{OFFHAND, Slot, item_tagged};

/// Which of the six slots the click points at, three to a row from the top left as seen; `None`
/// on another face than the front.
fn slot_hit(state: blazerod_data::BlockState, click: Click) -> Option<usize> {
    let [across, up] = front_hit(state, click)?;
    let section = |at: f32, parts: usize| {
        let section = (at * 16.0 / (16.0 / parts as f32)).floor();
        (section as usize).min(parts - 1)
    };
    Some(section(across, 3) + section(1.0 - up, 2) * 3)
}

impl Game {
    /// False if the click is not for the bookshelf, and goes on.
    pub(super) fn use_bookshelf(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let pos = [x, y, z];
        let state = self.chunks.block_state(x, y, z);
        let Some(state) = state.filter(|state| state.block() == Block::CHISELED_BOOKSHELF) else {
            return false;
        };
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        if playing.player.game_mode == GameType::Spectator || !asks_the_block(playing, click) {
            return false;
        }
        let Some(slot) = slot_hit(state, click) else {
            return false;
        };
        let selected = usize::from(playing.player.selected_slot);
        let hand = if click.offhand { OFFHAND } else { selected };
        let kept = playing.player.abilities.instabuild;
        let held = match &playing.player.inventory().slots[hand] {
            Slot::Stack(stack) if item_tagged(stack.kind.item, "minecraft:bookshelf_books") => {
                Some(stack.clone())
            }
            _ => None,
        };
        let Some(books) = self.chunks.container(pos) else {
            return true;
        };
        match (books[slot].clone(), held) {
            (Slot::Empty, Some(book)) => {
                let sound = match book.kind.item {
                    Item::ENCHANTED_BOOK => SoundEvent::BLOCK_CHISELED_BOOKSHELF_INSERT_ENCHANTED,
                    _ => SoundEvent::BLOCK_CHISELED_BOOKSHELF_INSERT,
                };
                self.set_slot((pos, slot), Slot::Stack(book.with_count(1)));
                if !kept && let Some(playing) = self.players.get_mut(&id) {
                    playing.player.inventory_mut().take_one(hand);
                    playing.send_slots(&[hand]);
                }
                self.bookshelf_sound(pos, sound);
                self.swing_arm(id, click.offhand);
                true
            }
            // Only the main hand takes a book out, whatever it holds.
            (Slot::Stack(book), _) if clicks_the_block(playing, click) => {
                let sound = match book.kind.item {
                    Item::ENCHANTED_BOOK => SoundEvent::BLOCK_CHISELED_BOOKSHELF_PICKUP_ENCHANTED,
                    _ => SoundEvent::BLOCK_CHISELED_BOOKSHELF_PICKUP,
                };
                self.set_slot((pos, slot), Slot::Empty);
                self.give_or_drop(id, book);
                self.bookshelf_sound(pos, sound);
                self.swing_arm(id, false);
                true
            }
            // The main hand on an empty slot takes the click and nothing else.
            _ => clicks_the_block(playing, click),
        }
    }

    fn bookshelf_sound(&mut self, pos: [i32; 3], sound: SoundEvent) {
        let at = pos.map(|c| f64::from(c) + 0.5);
        self.play_sound(None, at, sound.id().into(), BLOCKS_SOURCE, 1.0, 1.0);
    }
}

#[cfg(test)]
mod tests;
