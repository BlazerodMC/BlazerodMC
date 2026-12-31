//! `LecternBlock` under a hand, and `LecternMenu`.

use blazerod_data::{Block, SoundEvent, properties};
use blazerod_nbt::Tag;
use blazerod_protocol::BlockPos;
use blazerod_text::Text;
use blazerod_world::save::GameType;

use super::Game;
use super::place::Click;
use crate::collision::BlockView;
use crate::entity_data::SHIFT;
use crate::inventory::{OFFHAND, Slot, Stack, item_tagged, read_slot};
use crate::loaded_chunks::{page, page_count, take_out};

/// `LecternMenu.BUTTON_*`: a button from the last on turns to the page it is beyond it.
const PREVIOUS: i32 = 1;
const NEXT: i32 = 2;
const TAKE: i32 = 3;
const JUMP: i32 = 100;

impl Game {
    /// `useItemOn`, then `useWithoutItem`, of the lectern clicked. False if neither does
    /// anything.
    pub(super) fn use_lectern(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let pos = [x, y, z];
        let state = self.chunks.block_state(x, y, z);
        let Some(state) = state.filter(|state| state.block() == Block::LECTERN) else {
            return false;
        };
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let selected = usize::from(playing.player.selected_slot);
        let inventory = playing.player.inventory();
        let full = |slot: usize| inventory.slots[slot] != Slot::Empty;
        // Sneaking with something in a hand skips what the block does.
        if playing.body.data.flag(SHIFT) && (full(selected) || full(OFFHAND)) {
            return false;
        }
        let slot = if click.offhand { OFFHAND } else { selected };
        let spectator = playing.player.game_mode == GameType::Spectator;
        if state.get(properties::HAS_BOOK) == Some(true) {
            if click.offhand {
                return false;
            }
            self.swing_arm(id, false);
            self.open_lectern(id, click.pos);
            return true;
        }
        if spectator {
            return false;
        }
        let book = match &inventory.slots[slot] {
            Slot::Stack(stack) if item_tagged(stack.kind.item, "minecraft:lectern_books") => {
                Some(stack.with_count(1))
            }
            // An empty main hand passes, so that the other may put its book down, and what the
            // other holds is used on the lectern as on any block.
            Slot::Empty if !click.offhand => return false,
            _ if click.offhand => return false,
            // Anything else keeps the click from the hand which holds it.
            _ => None,
        };
        if let Some(book) = book {
            self.put_book(id, pos, slot, book);
        }
        true
    }

    /// `tryPlaceBook`.
    fn put_book(&mut self, id: i32, pos: [i32; 3], slot: usize, book: Stack) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if !playing.player.abilities.instabuild && !playing.player.inventory_mut().take_one(slot) {
            return;
        }
        playing.send_slots(&[slot]);
        self.chunks.write_worker(pos, false, |entry| {
            entry.insert("Book", Tag::Compound(Stack::entry(&book)));
            entry.insert("Page", Tag::Int(0));
        });
        self.chunks.write_lectern(pos, false, true);
        let at = pos.map(|c| f64::from(c) + 0.5);
        let sound = SoundEvent::ITEM_BOOK_PUT.id().into();
        self.play_sound(None, at, sound, super::place::BLOCKS_SOURCE, 1.0, 1.0);
        self.swing_arm(id, slot == OFFHAND);
    }

    /// `LecternMenu.clickMenuButton`, of the lectern at `pos` which `id` reads.
    pub(super) fn lectern_button(&mut self, id: i32, pos: BlockPos, button: i32) {
        let at = [pos.x, pos.y, pos.z];
        let Some(entry) = self.chunks.block_entity(at) else {
            return;
        };
        let (open, count) = (page(entry), page_count(entry));
        let wanted = match button {
            PREVIOUS => open - 1,
            NEXT => open + 1,
            TAKE => return self.take_book(id, at),
            button if button >= JUMP => button - JUMP,
            _ => return,
        };
        let wanted = wanted.clamp(0, (count - 1).max(0));
        if wanted == open {
            return;
        }
        self.chunks.write_worker(at, false, |entry| {
            entry.insert("Page", Tag::Int(wanted));
        });
        self.chunks.page_turned(at);
        self.show_page(pos, wanted);
    }

    fn take_book(&mut self, id: i32, pos: [i32; 3]) {
        let Some(entry) = self.chunks.block_entity(pos) else {
            return;
        };
        let book = entry.get("Book").map(read_slot);
        let Some(Slot::Stack(book)) = book else {
            return;
        };
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        if !playing.player.abilities.may_build {
            return;
        }
        self.chunks.write_worker(pos, false, |entry| {
            take_out(entry, &["Book", "Page"]);
        });
        self.chunks.write_lectern(pos, false, false);
        self.give_or_drop(id, book);
    }

    /// `Inventory.add`, what finds no room being thrown.
    pub(super) fn give_or_drop(&mut self, id: i32, mut stack: Stack) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let selected = usize::from(playing.player.selected_slot);
        let infinite = playing.player.abilities.instabuild;
        let inventory = playing.player.inventory_mut();
        if let Some(changed) = inventory.add(&mut stack, selected, infinite) {
            playing.send_slots(&changed);
        }
        if stack.count > 0 {
            playing.drop_item(stack, false);
        }
        self.spawn_tosses(id);
    }

    /// The page of the lectern at `pos`, to those who read it.
    fn show_page(&mut self, pos: BlockPos, page: i32) {
        for playing in self.players.values_mut() {
            if let Some((window, at)) = playing.reading()
                && at == pos
            {
                playing.send_page(window, page);
            }
        }
    }

    /// `openMenu` of the lectern at `pos`.
    fn open_lectern(&mut self, id: i32, pos: BlockPos) {
        let entry = self.chunks.block_entity([pos.x, pos.y, pos.z]);
        let Some(entry) = entry else {
            return;
        };
        let book = entry.get("Book").map(read_slot).unwrap_or_default();
        let page = page(entry);
        let title = Text::translatable("container.lectern");
        if let Some(playing) = self.players.get_mut(&id) {
            playing.open_reader(pos, &title, &book, page);
        }
        self.settle_openers(id);
        self.spawn_tosses(id);
    }
}

#[cfg(test)]
mod tests;
