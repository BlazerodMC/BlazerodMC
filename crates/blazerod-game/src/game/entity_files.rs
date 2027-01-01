//! Which entities the files of each chunk hold, and when they are read and written
//! (`PersistentEntitySectionManager`, `EntityStorage`). The files are another thread's: the game
//! queues [`EntityJob`]s for it, to be done in order, and is given what it read.
//!
//! Where vanilla reads a chunk back before writing entities that moved into it unread, the job
//! says that they join what is stored.

use std::collections::{HashMap, HashSet};

use blazerod_nbt::Compound;
use blazerod_world::ChunkPos;
use blazerod_world::saved_chunk::SavedChunk;

use super::Game;
use super::entities::Entities;
use crate::entities::Entity;
use crate::game::sitters;
use crate::item_entity::nbt::is_ghost;

#[derive(Debug, Clone, PartialEq)]
pub enum EntityJob {
    /// To be answered with [`Game::entities_read`].
    Read { pos: ChunkPos, request: u64 },
    /// `whole`: these are all the entities of the chunk. Otherwise they join those stored,
    /// replacing those of the same UUID.
    Write {
        pos: ChunkPos,
        entities: Vec<Compound>,
        whole: bool,
    },
}

#[derive(Debug)]
enum Chunk {
    /// Asked for. It stays so if it cannot be read: its file is then left as it is.
    Reading(u64),
    Read {
        /// What is not of a kind we can hold, written back as it was.
        others: Vec<Compound>,
        /// The file may hold entities of this chunk.
        stored: bool,
    },
}

#[derive(Debug, Default)]
pub(super) struct Files {
    chunks: HashMap<ChunkPos, Chunk>,
    jobs: Vec<EntityJob>,
    requests: u64,
}

impl Game {
    /// Follows the chunks asked for and released.
    pub(super) fn follow_entities(&mut self, requests: &[(ChunkPos, bool)]) {
        let mut released = HashSet::new();
        for &(pos, wanted) in requests {
            if !wanted {
                released.insert(pos);
                continue;
            }
            // Released then asked again: written before it is read again.
            if released.remove(&pos) {
                self.store_entities(|at, _| at == pos, false);
            }
            let files = &mut self.entities.files;
            files.chunks.entry(pos).or_insert_with(|| {
                files.requests += 1;
                let request = files.requests;
                files.jobs.push(EntityJob::Read { pos, request });
                Chunk::Reading(request)
            });
        }
        if !released.is_empty() {
            self.store_entities(|pos, _| released.contains(&pos), false);
        }
    }

    /// What is to be read and written, in this order.
    pub fn take_entity_jobs(&mut self) -> Vec<EntityJob> {
        std::mem::take(&mut self.entities.files.jobs)
    }

    /// The entities stored for a chunk. They enter the world, except those whose UUID is
    /// already in it, as vanilla does.
    pub fn entities_read(&mut self, pos: ChunkPos, request: u64, entities: Vec<Compound>) {
        match self.entities.files.chunks.get(&pos) {
            Some(&Chunk::Reading(expected)) if expected == request => {}
            // The chunk was released meanwhile.
            _ => return,
        }
        let stored = !entities.is_empty();
        let mut others = Vec::new();
        // Of a file only: what a command makes with no health lies until it is harmed.
        let entities = entities.into_iter().filter(|data| !is_ghost(data));
        others.extend(entities.filter_map(|data| self.enter(data)));
        let read = Chunk::Read { others, stored };
        self.entities.files.chunks.insert(pos, read);
    }

    /// Whether what the file of the chunk at `pos` holds is in the world.
    pub(super) fn entities_are_read(&self, pos: ChunkPos) -> bool {
        matches!(
            self.entities.files.chunks.get(&pos),
            Some(Chunk::Read { .. })
        )
    }

    /// Keeps entries which we cannot hold with the chunk at `position`.
    pub(super) fn keep_unheld(&mut self, position: [f64; 3], entries: Vec<Compound>) {
        let [x, _, z] = position.map(|c| (c.floor() as i32) >> 4);
        let pos = ChunkPos { x, z };
        match self.entities.files.chunks.get_mut(&pos) {
            Some(Chunk::Read { others, .. }) => others.extend(entries),
            // Its file has not been read: they join it.
            _ => self.entities.files.jobs.push(EntityJob::Write {
                pos,
                entities: entries,
                whole: false,
            }),
        }
    }

    /// One saved entity into the world. Given back if it is of a kind we cannot hold.
    pub(super) fn enter(&mut self, data: Compound) -> Option<Compound> {
        if sitters::carries(&data) {
            return self.enter_vehicle(data);
        }
        let spare = self.random_uuid();
        let id = self.last_entity_id + 1;
        let Some(entity) = Entity::load(id, &data, spare) else {
            return Some(data);
        };
        let uuid = entity.uuid();
        if self.entities.store.holds(uuid) {
            log::warn!("UUID of added entity already exists: {uuid:032x}");
            return None;
        }
        self.last_entity_id += 1;
        self.add_entity(entity);
        None
    }

    /// The entities which the generation of a chunk kept in it enter the world, after those
    /// of its file (`ChunkMap`: `addWorldGenChunkEntities`). False: that file is not read
    /// yet, and they wait.
    pub(super) fn enter_generated(&mut self, pos: ChunkPos) -> bool {
        let loaded = self.chunks.get(pos).and_then(|chunk| chunk.saved());
        if !loaded.is_some_and(SavedChunk::keeps_entities) {
            return true;
        }
        if !matches!(
            self.entities.files.chunks.get(&pos),
            Some(Chunk::Read { .. })
        ) {
            return false;
        }
        let entities = self.chunks.take_entities(pos);
        let entities = entities.into_iter().filter_map(|data| self.enter(data));
        let new: Vec<_> = entities.collect();
        if let Some(Chunk::Read { others, .. }) = self.entities.files.chunks.get_mut(&pos) {
            for data in new {
                // Its file has it already if the chunk was not written after the last time.
                let uuid = data.get("UUID");
                if uuid.is_none() || others.iter().all(|other| other.get("UUID") != uuid) {
                    others.push(data);
                }
            }
        }
        true
    }

    /// The autosave: the chunks read are written and keep their entities. Those never asked for
    /// hand over theirs.
    pub fn save_entities(&mut self) {
        self.store_entities(|_, chunk| chunk.is_none(), true);
    }

    /// Whether an entity is in a chunk whose file has not been read, which
    /// [`Self::save_entities`] passes over.
    pub fn entities_held_back(&self) -> bool {
        let chunks = &self.entities.files.chunks;
        let mut held = self.entities.store.chunks();
        held.any(|[x, z]| matches!(chunks.get(&ChunkPos { x, z }), Some(Chunk::Reading(_))))
    }

    /// Whether the file of the chunk `pos` was asked for and is not read yet
    /// (`areEntitiesLoaded`).
    pub(super) fn entities_awaited(&self, pos: ChunkPos) -> bool {
        let chunk = self.entities.files.chunks.get(&pos);
        matches!(chunk, Some(Chunk::Reading(_)))
    }

    /// The stop: all entities are written and leave the world.
    pub fn release_entities(&mut self) {
        self.store_entities(|_, _| true, false);
    }

    /// Writes the chunks that `leaves` accepts, whose entities leave the world. With `others`,
    /// also the other chunks which have been read.
    fn store_entities(&mut self, leaves: impl Fn(ChunkPos, Option<&Chunk>) -> bool, others: bool) {
        // A packet since the last tick may have destroyed some: none of them is written.
        self.remove_marked();
        let Entities { store, files, .. } = &mut self.entities;
        let chunks = &files.chunks;
        // The chunks with a file, and those never asked for which hold entities.
        let asked = chunks.iter().map(|(&pos, chunk)| (pos, Some(chunk)));
        let unasked = store.chunks().map(|[x, z]| ChunkPos { x, z });
        let unasked = unasked.filter(|pos| !chunks.contains_key(pos));
        let all = asked.chain(unasked.map(|pos| (pos, None)));
        let mut written: Vec<ChunkPos> = all
            .filter(|&(pos, chunk)| {
                leaves(pos, chunk) || (others && matches!(chunk, Some(Chunk::Read { .. })))
            })
            .map(|(pos, _)| pos)
            .collect();
        written.sort_unstable_by_key(|pos| (pos.x, pos.z));
        let mut gone = Vec::new();
        for pos in written {
            let leaving = leaves(pos, files.chunks.get(&pos));
            let mut entities = Vec::new();
            for at in store.in_chunk([pos.x, pos.z]) {
                let entity = &store.entry(at).entity;
                // Who sits is written with what they sit in, and goes with it.
                if matches!(entity, Entity::Mob(mob) if mob.vehicle.is_some()) {
                    continue;
                }
                // `noSave`: a bolt is of this run alone.
                if !matches!(entity, Entity::Bolt(_) | Entity::Bobber(_)) {
                    entities.push(sitters::save_with_riders(store, entity));
                }
                if leaving {
                    gone.push(entity.id());
                    gone.extend(sitters::mob_riders(store, entity));
                }
            }
            let chunk = if leaving {
                files.chunks.remove(&pos)
            } else {
                None
            };
            let chunk = chunk.as_ref().or_else(|| files.chunks.get(&pos));
            let (whole, stored) = match chunk {
                Some(Chunk::Read { others, stored }) => {
                    entities.extend(others.iter().cloned());
                    (true, *stored)
                }
                _ => (false, false),
            };
            let empty = entities.is_empty();
            if !empty || stored {
                files.jobs.push(EntityJob::Write {
                    pos,
                    entities,
                    whole,
                });
            }
            if let Some(Chunk::Read { stored, .. }) = files.chunks.get_mut(&pos) {
                *stored = !empty;
            }
        }
        self.unload_entities(&gone);
    }
}

#[cfg(test)]
mod tests;
