//! The suspicious blocks being brushed. What they hold stays in their block entities; how far
//! the brushing is lasts only as long as the chunk is loaded, as vanilla saves none of it.

use std::sync::Arc;

use blazerod_data::{Block, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ticks::NORMAL_PRIORITY;

use super::containers::chunk_of;
use super::{LoadedChunks, touch};
use crate::block::Direction;
use crate::block_entity;
use crate::collision::BlockView;
use crate::world_change::UPDATE_ALL;

/// Ticks between two strokes which count, and without one before the dust comes back.
const COOLDOWN: i64 = 10;
const FADES_AFTER: i64 = 40;
/// Ticks between two steps back, and the strokes each takes.
const FADE_EVERY: i64 = 4;
const FADE: u8 = 2;
/// The strokes which free what is inside.
const STROKES: u8 = 10;

/// Takes `keys` out of `entry`.
pub(crate) fn take_out(entry: &mut Compound, keys: &[&str]) {
    let mut kept = Compound::new();
    for (name, value) in entry.iter() {
        if !keys.contains(&&*name.to_string_lossy()) {
            kept.insert(name.clone(), value.clone());
        }
    }
    *entry = kept;
}

/// Suspicious sand or gravel.
pub(crate) fn brushable(block: Block) -> bool {
    block.shape_update() == "BrushableBlock"
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Brushed {
    strokes: u8,
    fades_at: i64,
    counts_again_at: i64,
}

/// What a stroke is worth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stroke {
    /// Too soon after the last one which counted.
    TooSoon,
    Counted,
    /// The block has had its last.
    Last,
}

/// The `dusted` of a block with that many strokes.
fn dusted(strokes: u8) -> u8 {
    match strokes {
        0 => 0,
        1..=2 => 1,
        3..=5 => 2,
        _ => 3,
    }
}

impl LoadedChunks {
    /// `BrushableBlockEntity.brush`, on the face `face`, up to the loot: see
    /// [`Self::brush_dust`] for what follows one which counts.
    pub(crate) fn brush_stroke(&mut self, pos: [i32; 3], face: Direction) -> Stroke {
        let first = !self.brushed.contains_key(&pos);
        let now = self.time;
        let brushed = self.brushed.entry(pos).or_default();
        brushed.fades_at = now + FADES_AFTER;
        let counts = now >= brushed.counts_again_at;
        if counts {
            brushed.counts_again_at = now + COOLDOWN;
            brushed.strokes += 1;
        }
        let strokes = brushed.strokes;
        if first {
            self.write_brushable(pos, |entry| {
                entry.insert("hit_direction", Tag::Byte(face as i8));
            });
        }
        match counts {
            false => Stroke::TooSoon,
            true if strokes >= STROKES => Stroke::Last,
            true => Stroke::Counted,
        }
    }

    /// Shows how far the brushing of `pos` is, and has it looked at again.
    pub(crate) fn brush_dust(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let (Some(state), Some(brushed)) = (self.block_state(x, y, z), self.brushed.get(&pos))
        else {
            return;
        };
        let strokes = brushed.strokes;
        // With no dust left there is nothing to come back to.
        if strokes != 0 {
            self.schedule_tick(pos, state.block(), 2, NORMAL_PRIORITY);
        }
        if let Some(new) = state.set(properties::DUSTED, dusted(strokes)) {
            self.change_block(pos, new, UPDATE_ALL);
        }
    }

    /// `checkReset`, at a scheduled tick of the block: the dust comes back over what nobody
    /// brushes.
    pub(crate) fn brush_fades(&mut self, pos: [i32; 3]) {
        let now = self.time;
        let Some(brushed) = self.brushed.get_mut(&pos) else {
            return;
        };
        if brushed.strokes != 0 && now >= brushed.fades_at {
            brushed.strokes = brushed.strokes.saturating_sub(FADE);
            brushed.fades_at = now + FADE_EVERY;
        }
        let strokes = brushed.strokes;
        self.brush_dust(pos);
        if strokes == 0 {
            self.brushed.remove(&pos);
            self.write_brushable(pos, |entry| {
                take_out(entry, &["hit_direction"]);
            });
        }
    }

    #[cfg(test)]
    pub(crate) fn is_brushed(&self, pos: [i32; 3]) -> bool {
        self.brushed.contains_key(&pos)
    }

    pub(super) fn forget_brushed(&mut self, pos: [i32; 3]) {
        self.brushed.remove(&pos);
    }

    pub(super) fn forget_brushed_of(&mut self, at: blazerod_world::ChunkPos) {
        self.brushed.retain(|&pos, _| chunk_of(pos) != at);
    }

    /// Changes the entry of the suspicious block at `pos`, which is made if there is none.
    pub(crate) fn write_brushable(
        &mut self,
        pos @ [x, y, z]: [i32; 3],
        edit: impl FnOnce(&mut Compound),
    ) {
        let at = chunk_of(pos);
        let kind = self.block_state(x, y, z);
        let Some(kind) = kind.and_then(|state| block_entity::kind(state.block())) else {
            return;
        };
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&at) else {
            return;
        };
        touch(chunk);
        let saved = Arc::make_mut(chunk).saved_mut();
        let entry = saved.block_entity(x, y, z);
        let mut entry = entry.map_or_else(|| block_entity::entity(kind, pos), Compound::clone);
        edit(&mut entry);
        saved.set_block_entity(entry);
        self.mark_changed(at);
    }
}
