//! The chunks to be written as one (#599), through [`journal`]. Groups which share a chunk
//! are one group, up to [`LARGEST`] chunks; each has a journal of its own. One which the disk
//! refuses is given up: its chunks are then written one by one.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
#[cfg(test)]
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use blazerod_game::loaded_chunks::LoadedChunk;
use blazerod_world::ChunkPos;
use blazerod_world::region::RegionStorage;
use blazerod_world::region::journal::{self, Recovery};

#[cfg(test)]
use super::Saver;
use super::encode::{self, Encoded};
use super::{BATCH, Handle, Job, Writer};
use crate::chunks::{Entry, Unsaved, keep_a_copy};
use crate::storage::Written;

/// The most chunks of a group: they are all encoded in memory, and written twice, before
/// any of them shows in a region file.
pub(super) const LARGEST: usize = BATCH;

/// The groups not tried yet. No chunk is in two of them.
#[derive(Default)]
pub(super) struct Groups {
    /// The group of each chunk which is in one.
    of: HashMap<ChunkPos, u64>,
    chunks: HashMap<u64, Vec<ChunkPos>>,
    next: u64,
}

impl Groups {
    /// A new name for a journal.
    pub(super) fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// Makes one group of `chunks` and of the groups which share one of them, as far as
    /// [`LARGEST`] allows. A group which does not fit stays as it is and keeps the chunks it
    /// shares: what was to be written with them is then written apart, cut where it passes
    /// from one group to the other. `chunks` are few: those of one decoration.
    pub(super) fn merge(&mut self, chunks: &HashSet<ChunkPos>) {
        let (shared, mut merged): (Vec<_>, Vec<_>) = chunks
            .iter()
            .copied()
            .partition(|pos| self.of.contains_key(pos));
        let mut shared: Vec<_> = shared.iter().map(|pos| self.of[pos]).collect();
        shared.sort_unstable();
        shared.dedup();
        for id in shared {
            let fits = self.chunks[&id].len() + merged.len() <= LARGEST;
            if fits && let Some(others) = self.chunks.remove(&id) {
                merged.extend(others);
            }
        }
        // Nothing new: what it was to be written with is in groups which are full.
        if !merged.is_empty() {
            let id = self.id();
            self.of.extend(merged.iter().map(|&pos| (pos, id)));
            self.chunks.insert(id, merged);
        }
    }

    pub(super) fn holds(&self, pos: ChunkPos) -> bool {
        self.of.contains_key(&pos)
    }

    #[cfg(test)]
    pub(super) fn sizes(&self) -> Vec<usize> {
        self.chunks.values().map(Vec::len).collect()
    }

    /// Takes out the group which holds `pos`.
    fn take(&mut self, pos: ChunkPos) -> Option<(u64, Vec<ChunkPos>)> {
        let id = *self.of.get(&pos)?;
        let chunks = self.chunks.remove(&id)?;
        for pos in &chunks {
            self.of.remove(pos);
        }
        Some((id, chunks))
    }
}

type Entries = Vec<(ChunkPos, Entry)>;

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Finishes the groups which a kill left half written, the newest first: a journal of
/// merged groups takes the place of theirs.
pub(super) fn recover(folder: &Path, regions: &mut RegionStorage) -> io::Result<()> {
    let prefix = format!("{}.", journal::NAME);
    let mut left = Vec::new();
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name();
        let id = name.to_str().and_then(|name| name.strip_prefix(&prefix));
        let id = id.map(|id| id.strip_suffix(".tmp").unwrap_or(id));
        left.extend(id.and_then(|id| id.parse::<u64>().ok()));
    }
    left.sort_unstable_by(|a, b| b.cmp(a));
    left.dedup();
    for id in left {
        let path = folder.join(format!("{prefix}{id}"));
        let recovered = journal::recover(&path, regions, keep_a_copy).map_err(|error| {
            let why = format!(
                "the interrupted save {} is not finished: {error}",
                path.display()
            );
            io::Error::new(error.kind(), why)
        })?;
        // A journal set aside is told by `recover` itself.
        if let Recovery::Replayed(count) = recovered {
            log::info!("Wrote again the {count} chunks of an interrupted save");
        }
    }
    Ok(())
}

impl Handle {
    /// [`Self::save`] for chunks which are on disk all or none, whenever the server is
    /// stopped or killed: what one decoration changed.
    pub fn save_together(
        &self,
        chunks: Vec<Arc<LoadedChunk>>,
        time: i64,
        players: Option<&Written>,
    ) {
        if chunks.is_empty() {
            return;
        }
        let positions: Vec<_> = chunks.iter().map(|chunk| chunk.chunk.pos()).collect();
        {
            let mut together = lock(&self.source.together);
            let mut unsaved = self.source.unsaved();
            together.push(positions.iter().copied().collect());
            for chunk in chunks {
                let pos = chunk.chunk.pos();
                unsaved.insert(pos, (chunk, time, players.cloned(), true));
            }
        }
        if self.jobs.send(Job::Together(positions)).is_err() {
            log::error!("Generated chunks cannot be saved: no writer");
        }
    }
}

#[cfg(test)]
impl Saver {
    pub fn save_together(
        &self,
        chunks: Vec<Arc<LoadedChunk>>,
        time: i64,
        players: Option<&Written>,
    ) {
        self.handle().save_together(chunks, time, players);
    }
}

impl Writer {
    /// The entry of `pos` for a write of its own: none while a group holds it, one handed
    /// over and not taken yet included.
    pub(super) fn alone(&mut self, pos: ChunkPos) -> Option<Entry> {
        let source = self.source.clone();
        let mut new = lock(&source.together);
        self.take_in(&mut new);
        if self.groups.holds(pos) {
            drop(new);
            // Its group has it from now on.
            self.failed.remove(&pos);
            return None;
        }
        source.unsaved().get(&pos).cloned()
    }

    fn take_in(&mut self, new: &mut Vec<HashSet<ChunkPos>>) {
        for chunks in new.drain(..) {
            for pos in &chunks {
                self.failed.remove(pos);
            }
            self.groups.merge(&chunks);
        }
    }

    /// Takes what was handed over, then the group which holds `pos` and its entries, at
    /// once: a version handed over with a later group is never written without the rest of
    /// it.
    fn next(&mut self, pos: ChunkPos) -> Option<(u64, Entries)> {
        let source = self.source.clone();
        let mut new = lock(&source.together);
        self.take_in(&mut new);
        let (id, chunks) = self.groups.take(pos)?;
        let unsaved: MutexGuard<'_, Unsaved> = source.unsaved();
        let entry = |pos: &ChunkPos| Some((*pos, unsaved.get(pos)?.clone()));
        Some((id, chunks.iter().filter_map(entry).collect()))
    }

    /// Writes the groups which hold one of `waiting`, each once: a chunk handed over again
    /// meanwhile has a job of its own, so this ends however fast new groups arrive.
    pub(super) fn write_groups(&mut self, waiting: impl IntoIterator<Item = ChunkPos>) {
        for pos in waiting {
            if let Some((id, entries)) = self.next(pos) {
                self.write_as_one(id, entries);
            }
        }
        self.count_refused();
    }

    /// Writes `entries` under one journal.
    pub(super) fn write_as_one(&mut self, id: u64, entries: Entries) {
        #[cfg(test)]
        self.source
            .largest
            .fetch_max(entries.len(), Ordering::Relaxed);
        let journal = self.journals.join(format!("{}.{id}", journal::NAME));
        let written = catch_unwind(AssertUnwindSafe(|| self.write_group(&journal, &entries)))
            .unwrap_or_else(|_| Err(io::Error::other("encoding them failed")));
        match written {
            Ok(()) => self.saved(entries),
            Err(error) => {
                // What was not published is forgotten: no header for chunks which may
                // not be on disk. A panic may have left the writes held too.
                self.regions.discard();
                self.apart(&journal, entries, &error);
            }
        }
    }

    /// The disk refused a group. All or nothing protects against a kill, not against a
    /// disk: each chunk is written on its own, so that only those refused wait. The
    /// journal goes, or a start would fail on what the disk still refuses.
    fn apart(&mut self, journal: &Path, entries: Entries, error: &io::Error) {
        if !std::mem::replace(&mut self.told_apart, true) {
            log::error!(
                "Chunks cannot be saved as one, each is written on its own from then on \
                 when it happens: {error}"
            );
        }
        for (pos, _) in entries {
            self.try_write(pos);
        }
        if let Err(error) = journal::done(journal)
            && error.kind() != io::ErrorKind::NotFound
        {
            log::error!(
                "The journal {} cannot be removed: {error}",
                journal.display()
            );
        }
    }

    fn saved(&mut self, entries: Entries) {
        for (_, (chunk, ..)) in &entries {
            self.write_pois(chunk, true);
        }
        let mut unsaved = self.source.unsaved();
        let mut written = Vec::with_capacity(entries.len());
        for (pos, (chunk, ..)) in entries {
            written.push(pos);
            chunk.mark_saved();
            self.failed.remove(&pos);
            if self.told.remove(&pos) {
                log::info!("Chunk [{}, {}] is saved", pos.x, pos.z);
            }
            // Unless a newer version took its place meanwhile.
            if unsaved
                .get(&pos)
                .is_some_and(|(kept, ..)| Arc::ptr_eq(kept, &chunk))
            {
                unsaved.remove(&pos);
            }
        }
        drop(unsaved);
        for pos in written {
            self.write_made(pos);
        }
    }

    fn write_group(&mut self, journal: &Path, entries: &Entries) -> io::Result<()> {
        // Before the journal: it is finished at a start, whatever the players' files hold.
        for (_, (_, _, players, _)) in entries {
            if let Some(players) = players {
                players.wait();
            }
        }
        let changed: Vec<_> = entries
            .iter()
            .map(|(_, (chunk, time, ..))| (&**chunk, *time))
            .collect();
        let mut chunks = Vec::with_capacity(entries.len());
        let mut packed = Vec::with_capacity(entries.len());
        let generator = &*self.source.generator;
        let encoded = encode::all(
            self.compression,
            &self.source.dimension,
            &changed,
            generator,
        );
        for ((pos, (chunk, ..)), encoded) in entries.iter().zip(encoded) {
            if let Some(Encoded { nbt, record }) = encoded {
                self.make_way(chunk)?;
                chunks.push((*pos, nbt));
                packed.push(record);
            }
        }
        journal::record(journal, &mut self.regions, &chunks, self.sync)?;
        // The headers once all the chunks are on disk: the journal covers what is between.
        self.regions.hold();
        chunks
            .iter()
            .zip(packed)
            .try_for_each(|((pos, nbt), record)| self.put(*pos, nbt, record?))?;
        self.flush_if_syncing()?;
        let published = self.publish();
        // The headers which were written too, when another could not be.
        let synced = self.flush_if_syncing();
        published.and(synced)?;
        journal::done(journal)
    }
}
