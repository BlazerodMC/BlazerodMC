//! The spawners of the loaded chunks: their counters are held beside the chunks, and written
//! back into their block entities before the chunk is written.

use std::sync::Arc;

use blazerod_data::Block;
use blazerod_world::ChunkPos;

use super::containers::chunk_of;
use super::{LoadedChunk, LoadedChunks};
use crate::player::number;
use crate::spawner::Spawner;

#[derive(Debug)]
pub(crate) struct Placed {
    pub(crate) pos: [i32; 3],
    pub(crate) spawner: Spawner,
    /// Its entry does not say what is held.
    pub(crate) dirty: bool,
}

/// Writes into the entries of `chunk` those of its spawners which changed.
pub(super) fn store(all: &mut [Placed], at: ChunkPos, chunk: &mut Arc<LoadedChunk>) {
    for placed in all {
        if placed.dirty && chunk_of(placed.pos) == at {
            placed.dirty = false;
            let [x, y, z] = placed.pos;
            let saved = Arc::make_mut(chunk).saved_mut();
            if let Some(mut entry) = saved.block_entity(x, y, z).cloned() {
                placed.spawner.write(&mut entry);
                saved.set_block_entity(entry);
            }
        }
    }
}

impl LoadedChunks {
    /// Takes the spawners of a chunk which has arrived.
    pub(super) fn hold_spawners(&mut self, chunk: ChunkPos) {
        let Some(saved) = self.get(chunk).and_then(|loaded| loaded.saved()) else {
            return;
        };
        let found: Vec<[i32; 3]> = saved
            .block_entities()
            .filter_map(|entity| {
                let get = |key| number(entity.get(key)?).map(|c| c as i32);
                let (x, z) = (get("x")? & 15, get("z")? & 15);
                Some([chunk.x * 16 + x, get("y")?, chunk.z * 16 + z])
            })
            .collect();
        for pos in found {
            self.hold_spawner(pos);
        }
    }

    /// Reads the spawner at `pos`, if there is one, in place of what was held.
    pub(crate) fn hold_spawner(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let Some(loaded) = self.get(chunk_of(pos)) else {
            return;
        };
        let height = loaded.chunk.sections().len() as i32 * 16;
        let min = loaded.chunk.min_y();
        if !(min..min + height).contains(&y)
            || loaded.chunk.block(x, y, z).block() != Block::SPAWNER
        {
            return;
        }
        let Some(entity) = loaded.saved().and_then(|saved| saved.block_entity(x, y, z)) else {
            return;
        };
        let spawner = Spawner::read(entity);
        match self.spawners.iter_mut().find(|placed| placed.pos == pos) {
            Some(placed) => (placed.spawner, placed.dirty) = (spawner, false),
            None => self.spawners.push(Placed {
                pos,
                spawner,
                dirty: false,
            }),
        }
    }

    pub(crate) fn forget_spawner(&mut self, pos: [i32; 3]) {
        self.spawners.retain(|placed| placed.pos != pos);
    }

    /// Writes the spawners of a chunk into its entries.
    pub(crate) fn sync_spawners(&mut self, at: ChunkPos) {
        if let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&at) {
            store(&mut self.spawners, at, chunk);
        }
    }

    pub(super) fn forget_spawners(&mut self, at: ChunkPos) {
        self.spawners.retain(|placed| chunk_of(placed.pos) != at);
    }

    /// Where the spawners are, in the order they came.
    pub(crate) fn spawners(&self) -> &[Placed] {
        &self.spawners
    }

    pub(crate) fn spawner_mut(&mut self, at: usize) -> Option<&mut Placed> {
        self.spawners.get_mut(at)
    }
}
