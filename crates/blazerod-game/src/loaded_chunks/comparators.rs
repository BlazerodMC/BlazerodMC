//! The block entities of the comparators (`ComparatorBlockEntity`): the signal each gives,
//! held by position while its chunk is here, so that reading one costs the same however many
//! there are, and written into the chunk when it is saved.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;

use super::containers::chunk_of;
use super::{LoadedChunk, LoadedChunks};
use crate::player::number;

const ID: &str = "minecraft:comparator";

#[derive(Debug, Default)]
pub(crate) struct Comparators {
    outputs: HashMap<[i32; 3], i32>,
    /// Those whose entry in the chunk is not up to date.
    changed: HashSet<[i32; 3]>,
}

fn entity([x, y, z]: [i32; 3]) -> Compound {
    let mut entity = Compound::new();
    entity.insert("id", Tag::String(ID.into()));
    for (key, value) in [("x", x), ("y", y), ("z", z)] {
        entity.insert(key, Tag::Int(value));
    }
    entity.insert("keepPacked", Tag::Byte(0));
    entity
}

impl LoadedChunks {
    /// What the comparator at `pos` was last left giving, 0 for none.
    pub(crate) fn output_of(&self, pos: [i32; 3]) -> i32 {
        let held = self.comparators.get(&chunk_of(pos));
        held.and_then(|held| held.outputs.get(&pos))
            .map_or(0, |&o| o)
    }

    /// `ComparatorBlockEntity.setOutputSignal`.
    pub(crate) fn set_output(&mut self, pos: [i32; 3], output: i32) {
        if self.output_of(pos) == output {
            return;
        }
        let chunk = chunk_of(pos);
        let held = self.comparators.entry(chunk).or_default();
        held.outputs.insert(pos, output);
        held.changed.insert(pos);
        self.changed_container(chunk);
    }

    /// A comparator has just been written where there was none.
    pub(super) fn create_comparator(&mut self, pos: [i32; 3]) {
        let held = self.comparators.entry(chunk_of(pos)).or_default();
        held.outputs.insert(pos, 0);
        held.changed.insert(pos);
    }

    pub(super) fn forget_comparator(&mut self, pos: [i32; 3]) {
        if let Some(held) = self.comparators.get_mut(&chunk_of(pos)) {
            held.outputs.remove(&pos);
            held.changed.remove(&pos);
        }
    }

    /// An entry read elsewhere has been put at the comparator at `pos`: it gives what that one
    /// gave.
    pub(super) fn restore_comparator(&mut self, pos: [i32; 3], entity: &Compound) {
        self.set_output(pos, signal_in(entity));
    }

    /// Reads those of a chunk which arrives, in one pass over its entries.
    pub(crate) fn hold_comparators(&mut self, chunk: ChunkPos) {
        let Some(loaded) = self.get(chunk) else {
            return;
        };
        let Some(saved) = loaded.saved() else {
            return;
        };
        let height = loaded.chunk.sections().len() as i32 * 16;
        let min = loaded.chunk.min_y();
        let mut held = Comparators::default();
        for entity in saved.block_entities() {
            let get = |key| number(entity.get(key)?).map(|c| c as i32);
            let (Some(x), Some(y), Some(z)) = (get("x"), get("y"), get("z")) else {
                continue;
            };
            if !(min..min + height).contains(&y)
                || loaded.chunk.block(x, y, z).block() != Block::COMPARATOR
            {
                continue;
            }
            let pos = [chunk.x * 16 + (x & 15), y, chunk.z * 16 + (z & 15)];
            held.outputs.insert(pos, signal_in(entity));
        }
        if !held.outputs.is_empty() {
            self.comparators.insert(chunk, held);
        }
    }

    /// Puts in the entries of the chunk at `chunk` what its comparators give.
    pub(super) fn sync_comparators(&mut self, chunk: ChunkPos) {
        if let (Some(held), Some(Some((Ok(loaded), _)))) = (
            self.comparators.get_mut(&chunk),
            self.chunks.get_mut(&chunk),
        ) {
            store(held, loaded);
        }
    }
}

/// What the entry of a comparator says it gives.
fn signal_in(entity: &Compound) -> i32 {
    let found = entity.get("OutputSignal").and_then(number);
    found.map_or(0, |signal| signal as i32)
}

/// Writes into the entries of `chunk` those of its comparators `held` which changed.
pub(super) fn store(held: &mut Comparators, chunk: &mut Arc<LoadedChunk>) {
    if held.changed.is_empty() {
        return;
    }
    let mut changed: Vec<([i32; 3], i32)> = held
        .changed
        .drain()
        .filter_map(|pos| Some((pos, *held.outputs.get(&pos)?)))
        .collect();
    changed.sort_unstable();
    Arc::make_mut(chunk)
        .saved_mut()
        .change_block_entities(&changed, entity, |entity, &output| {
            entity.insert("OutputSignal", Tag::Int(output));
        });
}
