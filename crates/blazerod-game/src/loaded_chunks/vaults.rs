//! The vaults of the loaded chunks, which work by themselves. What they keep stays in their
//! block entities: only where they are is held, with when each last refused what was put in.

use std::sync::Arc;

use blazerod_data::Block;
use blazerod_nbt::Compound;
use blazerod_world::ChunkPos;

use super::containers::chunk_of;
use super::{LoadedChunks, touch};
use crate::block_entity;
use crate::collision::BlockView;

impl LoadedChunks {
    /// Takes the vaults of a chunk which has arrived.
    pub(super) fn hold_vaults(&mut self, chunk: ChunkPos) {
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
            self.hold_vault(pos);
        }
    }

    pub(super) fn hold_vault(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let there = self.block_state(x, y, z);
        if there.is_some_and(|state| state.block() == Block::VAULT) {
            self.vaults.entry(pos).or_insert(0);
        }
    }

    pub(super) fn forget_vaults(&mut self, at: ChunkPos) {
        self.vaults.retain(|&pos, _| chunk_of(pos) != at);
    }

    pub(crate) fn forget_vault(&mut self, pos: [i32; 3]) {
        self.vaults.remove(&pos);
    }

    pub(crate) fn vaults(&self) -> impl Iterator<Item = [i32; 3]> {
        self.vaults.keys().copied()
    }

    /// The game time the vault at `pos` last refused what was put in it.
    pub(crate) fn vault_refused(&mut self, pos: [i32; 3]) -> Option<&mut i64> {
        self.vaults.get_mut(&pos)
    }

    /// The entry of the vault at `pos`.
    pub(crate) fn vault_entry(&self, pos @ [x, y, z]: [i32; 3]) -> Option<&Compound> {
        self.get(chunk_of(pos))?.saved()?.block_entity(x, y, z)
    }

    /// Changes the entry of the vault at `pos`, which is made if there is none; those who see
    /// it are told at the end of the tick if `shown`.
    pub(crate) fn write_vault(
        &mut self,
        pos @ [x, y, z]: [i32; 3],
        shown: bool,
        edit: impl FnOnce(&mut Compound),
    ) {
        let at = chunk_of(pos);
        let Some(Some((Ok(chunk), _))) = self.chunks.get_mut(&at) else {
            return;
        };
        let Some(kind) = block_entity::kind(Block::VAULT) else {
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
