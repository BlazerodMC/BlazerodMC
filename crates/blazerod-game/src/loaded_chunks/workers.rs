//! The vaults, trial spawners, jukeboxes and beacons of the loaded chunks, which work by themselves. What they keep
//! stays in their block entities: only where they are is held, with a time of each.

use std::sync::Arc;

use blazerod_data::Block;
use blazerod_nbt::Compound;
use blazerod_world::ChunkPos;

use super::containers::chunk_of;
use super::{LoadedChunks, touch};
use crate::block_entity;
use crate::collision::BlockView;

pub(super) fn works(block: Block) -> bool {
    matches!(
        block,
        Block::VAULT | Block::TRIAL_SPAWNER | Block::JUKEBOX | Block::BEACON
    )
}

impl LoadedChunks {
    /// Takes those of a chunk which has arrived.
    pub(super) fn hold_workers(&mut self, chunk: ChunkPos) {
        let Some(saved) = self.get(chunk).and_then(|loaded| loaded.saved()) else {
            return;
        };
        let found: Vec<[i32; 3]> = saved
            .block_entities()
            .filter_map(|entity| {
                let get = |key| crate::player::number(entity.get(key)?).map(|c| c as i32);
                let (x, z) = (get("x")? & 15, get("z")? & 15);
                Some([chunk.x * 16 + x, get("y")?, chunk.z * 16 + z])
            })
            .collect();
        for pos in found {
            self.hold_worker(pos);
        }
    }

    pub(super) fn hold_worker(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let there = self.block_state(x, y, z);
        if there.is_some_and(|state| works(state.block())) {
            self.workers.entry(pos).or_insert(0);
        }
    }

    pub(super) fn forget_workers(&mut self, at: ChunkPos) {
        self.workers.retain(|&pos, _| chunk_of(pos) != at);
    }

    pub(crate) fn forget_worker(&mut self, pos: [i32; 3]) {
        self.workers.remove(&pos);
    }

    pub(crate) fn workers(&self) -> impl Iterator<Item = [i32; 3]> {
        self.workers.keys().copied()
    }

    /// The game time the vault at `pos` last refused what was put in it.
    pub(crate) fn worker_time(&mut self, pos: [i32; 3]) -> Option<&mut i64> {
        self.workers.get_mut(&pos)
    }

    /// The entry of the block entity at `pos`.
    pub(crate) fn worker_entry(&self, pos @ [x, y, z]: [i32; 3]) -> Option<&Compound> {
        self.get(chunk_of(pos))?.saved()?.block_entity(x, y, z)
    }

    /// Changes the entry of the block entity at `pos`, which is made if there is none; those who see
    /// it are told at the end of the tick if `shown`.
    pub(crate) fn write_worker(
        &mut self,
        pos @ [x, y, z]: [i32; 3],
        shown: bool,
        edit: impl FnOnce(&mut Compound),
    ) {
        let at = chunk_of(pos);
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&at) else {
            return;
        };
        let there = chunk.chunk.block(x, y, z).block();
        let Some(kind) = block_entity::kind(there) else {
            return;
        };
        touch(chunk);
        let saved = Arc::make_mut(chunk).saved_mut();
        let entry = saved.block_entity(x, y, z);
        let mut entry = entry.map_or_else(|| block_entity::entity(kind, pos), Compound::clone);
        edit(&mut entry);
        saved.set_block_entity(entry);
        self.mark_changed(at);
        if shown {
            self.block_changes.push(pos);
        }
    }
}
