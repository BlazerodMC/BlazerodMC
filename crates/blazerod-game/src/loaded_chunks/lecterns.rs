//! The lecterns: the book and the page are in their block entities.

use blazerod_data::{Block, BlockState, properties};
use blazerod_nbt::{Compound, Tag};

use super::LoadedChunks;
use crate::collision::BlockView;
use crate::world_change::UPDATE_ALL;

/// The level event of a turned page.
const PAGE_TURNED: i32 = 1043;
/// Ticks a turned page gives its signal.
const PULSE: i32 = 2;

/// The `components` of the book of a lectern.
fn components(entry: &Compound) -> Option<&Compound> {
    let Some(Tag::Compound(book)) = entry.get("Book") else {
        return None;
    };
    match book.get("components") {
        Some(Tag::Compound(components)) => Some(components),
        _ => None,
    }
}

/// The content of the book, written or not.
fn content(entry: &Compound) -> Option<&Compound> {
    let components = components(entry)?;
    let written = components.get("minecraft:written_book_content");
    match written.or_else(|| components.get("minecraft:writable_book_content")) {
        Some(Tag::Compound(content)) => Some(content),
        _ => None,
    }
}

pub(crate) fn page_count(entry: &Compound) -> i32 {
    match content(entry).and_then(|content| content.get("pages")) {
        Some(Tag::List(pages)) => i32::try_from(pages.len()).unwrap_or(i32::MAX),
        _ => 0,
    }
}

/// The page open, within the book.
pub(crate) fn page(entry: &Compound) -> i32 {
    let kept = entry.get("Page").and_then(crate::player::number);
    (kept.unwrap_or(0.0) as i32).clamp(0, (page_count(entry) - 1).max(0))
}

/// `LecternBlockEntity.hasBook`: a book and quill has its content by itself, a written book
/// only the one it was given.
fn has_book(entry: &Compound) -> bool {
    let Some(Tag::Compound(book)) = entry.get("Book") else {
        return false;
    };
    let id = book.get("id");
    matches!(id, Some(Tag::String(id)) if id.to_string_lossy() == "minecraft:writable_book")
        || content(entry).is_some()
}

impl LoadedChunks {
    /// `getRedstoneSignal`: up to 14 for how far the book is read, and one for the book.
    pub(crate) fn lectern_signal(&self, pos: [i32; 3]) -> u8 {
        // Asked of one whose state says it has a book: without a page to read, it is at its end.
        let Some(entry) = self.block_entity(pos) else {
            return 14;
        };
        let count = page_count(entry);
        let read = match count > 1 {
            true => page(entry) as f32 / (count as f32 - 1.0),
            false => 1.0,
        };
        (read * 14.0).floor() as u8 + u8::from(has_book(entry))
    }

    /// `resetBookState` and `changePowered`: writes the state of the lectern at `pos`, and
    /// tells around the block under it, which it powers.
    pub(crate) fn write_lectern(&mut self, pos @ [x, y, z]: [i32; 3], powered: bool, book: bool) {
        let state = self.block_state(x, y, z);
        let Some(state) = state.filter(|state| state.block() == Block::LECTERN) else {
            return;
        };
        let new = state.set(properties::POWERED, powered);
        let new = new.and_then(|new| new.set(properties::HAS_BOOK, book));
        if let Some(new) = new {
            self.change_block(pos, new, UPDATE_ALL);
            self.update_neighbors([x, y - 1, z], Block::LECTERN);
        }
    }

    /// The scheduled tick which ends the pulse of a page.
    pub(crate) fn lectern_tick(&mut self, pos: [i32; 3], state: BlockState) {
        let book = state.get(properties::HAS_BOOK) == Some(true);
        self.write_lectern(pos, false, book);
    }

    /// `signalPageChange`.
    pub(crate) fn page_turned(&mut self, pos: [i32; 3]) {
        self.write_lectern(pos, true, true);
        let priority = blazerod_world::ticks::NORMAL_PRIORITY;
        self.schedule_tick(pos, Block::LECTERN, PULSE, priority);
        self.level_events.push((pos, PAGE_TURNED, 0));
    }
}
