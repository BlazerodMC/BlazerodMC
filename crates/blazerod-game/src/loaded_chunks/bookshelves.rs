//! Chiseled bookshelves. Their six books are held as the items of a container; what follows
//! each change of one is here (`ChiseledBookShelfBlockEntity.updateState`).

use blazerod_data::{Block, properties};
use blazerod_nbt::Tag;

use super::LoadedChunks;
use crate::collision::BlockView;
use crate::inventory::Slot;
use crate::world_change::UPDATE_ALL;

/// The last slot which changed, which a comparator reads.
const LAST: &str = "last_interacted_slot";

impl LoadedChunks {
    /// The slot `slot` of the bookshelf at `pos` has changed: it is remembered, and the state
    /// shows which slots are taken.
    pub(super) fn book_moved(&mut self, pos @ [x, y, z]: [i32; 3], slot: usize) {
        let Some(mut state) = self.block_state(x, y, z) else {
            return;
        };
        if state.block() != Block::CHISELED_BOOKSHELF {
            return;
        }
        let last = i32::try_from(slot).unwrap_or(0);
        self.write_worker(pos, false, |entry| {
            entry.insert(LAST, Tag::Int(last));
        });
        let Some(books) = self.container(pos).map(<[Slot]>::to_vec) else {
            return;
        };
        let shown = [
            properties::SLOT_0_OCCUPIED,
            properties::SLOT_1_OCCUPIED,
            properties::SLOT_2_OCCUPIED,
            properties::SLOT_3_OCCUPIED,
            properties::SLOT_4_OCCUPIED,
            properties::SLOT_5_OCCUPIED,
        ];
        for (property, book) in shown.into_iter().zip(&books) {
            let taken = *book != Slot::Empty;
            state = state.set(property, taken).unwrap_or(state);
        }
        self.change_block(pos, state, UPDATE_ALL);
    }

    /// What a comparator reads: one more than the last slot which changed, 0 before any.
    pub(crate) fn bookshelf_signal(&self, pos: [i32; 3]) -> u8 {
        let last = self.block_entity(pos).and_then(|entry| entry.get(LAST));
        let last = last.and_then(crate::player::number).unwrap_or(-1.0);
        (last as i32).saturating_add(1).clamp(0, 15) as u8
    }
}
