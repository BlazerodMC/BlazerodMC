//! The changed chunks, written to the region files on a thread of their own. The tick only
//! hands them over: they stay in [`Source`] until they are on disk, so that a chunk asked
//! again is never read older than it was let go, and a failed write loses nothing.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use blazerod_game::loaded_chunks::LoadedChunk;
use blazerod_world::ChunkPos;
use blazerod_world::region::{Compression, RegionStorage};

use self::encode::Encoded;
use super::Source;
use crate::storage::Written;
#[cfg(test)]
use {super::DIMENSION, blazerod_nbt::Tag, blazerod_nbt::write_named};

mod encode;
mod poi;
mod together;

/// Between two tries of the chunks which could not be written.
const RETRY: Duration = Duration::from_secs(5);
/// At the stop: the tries of what is left, and the wait between them.
const LAST_TRIES: u32 = 5;
const LAST_WAIT: Duration = Duration::from_secs(1);
/// The writes waiting one after the other which are encoded together, at most.
const BATCH: usize = 256;

/// A chunk and what was encoded of it ahead of its write.
type Ready = (Arc<LoadedChunk>, Option<Encoded>);

/// What the writer is told.
enum Job {
    Write(ChunkPos),
    /// A group with these chunks is in [`Source::together`].
    Together(Vec<ChunkPos>),
    /// Tries what was refused once more, then says whether the disk took these chunks,
    /// those waiting when the flush was asked.
    Flush(Vec<ChunkPos>, mpsc::Sender<bool>),
}

/// See [`Saver::handle`].
#[derive(Clone)]
pub struct Handle {
    source: Arc<Source>,
    jobs: mpsc::Sender<Job>,
}

impl Handle {
    pub fn save(&self, chunks: Vec<Arc<LoadedChunk>>, time: i64, players: Option<&Written>) {
        for chunk in chunks {
            let pos = chunk.chunk.pos();
            let entry = (chunk, time, players.cloned(), false);
            self.source.unsaved().insert(pos, entry);
            if self.jobs.send(Job::Write(pos)).is_err() {
                log::error!("Chunk [{}, {}] cannot be saved: no writer", pos.x, pos.z);
            }
        }
    }
}

pub struct Saver {
    source: Arc<Source>,
    jobs: mpsc::Sender<Job>,
    thread: JoinHandle<()>,
    /// Whether the files are written with `sync`.
    #[cfg(test)]
    pub syncs: bool,
}

impl Saver {
    pub fn start(source: &Arc<Source>, compression: Compression, sync: bool) -> io::Result<Self> {
        Self::timed(source, compression, sync, RETRY, LAST_WAIT)
    }

    fn timed(
        source: &Arc<Source>,
        compression: Compression,
        sync: bool,
        retry: Duration,
        last_wait: Duration,
    ) -> io::Result<Self> {
        let (jobs, queue) = mpsc::channel();
        let mut regions = RegionStorage::new(&source.folder, compression, sync);
        // Before any chunk is read: what a kill left half written is finished.
        let journals = source.folder.parent().unwrap_or(&source.folder);
        fs::create_dir_all(journals)?;
        together::recover(journals, &mut regions)?;
        let writer = Writer {
            source: source.clone(),
            journals: journals.to_path_buf(),
            compression,
            sync,
            groups: Vec::new(),
            next_group: 0,
            told_apart: false,
            told: HashSet::new(),
            regions,
            pois: poi::Pois::new(source.folder.with_file_name("poi"), compression, sync),
            copied: HashSet::new(),
            failed: HashSet::new(),
            retry,
            last_wait,
        };
        #[cfg(test)]
        let syncs = writer.regions.syncs();
        let thread = thread::Builder::new()
            .name("Chunk IO".to_owned())
            .spawn(move || writer.run(&queue))?;
        Ok(Self {
            source: source.clone(),
            jobs,
            thread,
            #[cfg(test)]
            syncs,
        })
    }

    /// Holds the writes back for `time`, from the return of this call.
    #[cfg(test)]
    pub fn hold_writes(&self, time: Duration) {
        let source = self.source.clone();
        let (held, holds) = mpsc::channel();
        thread::spawn(move || {
            let guard = source.read_lock();
            let _ = held.send(());
            thread::sleep(time);
            drop(guard);
        });
        holds.recv().expect("the lock is held");
    }

    /// The writes under way of what the game changed: handed over, not on disk yet and not
    /// refused by it. Those of the generation are apart, or a flight would keep what
    /// players build from being saved.
    /// Those refused are not counted, or a few bad files would stop all the other writes.
    pub fn pending(&self) -> usize {
        let refused = self.source.refused.load(Ordering::Relaxed);
        let unsaved = self.source.unsaved();
        let played = unsaved
            .values()
            .filter(|(.., generated)| !generated)
            .count();
        played.saturating_sub(refused)
    }

    /// [`Self::save_after`] with no player file to wait for.
    #[cfg(test)]
    pub fn save(&self, chunks: Vec<Arc<LoadedChunk>>, time: i64) {
        self.save_after(chunks, time, None);
    }

    /// Keeps `chunks` and has them written once `players` are, `time` being the game time to
    /// write in them.
    pub fn save_after(&self, chunks: Vec<Arc<LoadedChunk>>, time: i64, players: Option<&Written>) {
        self.source.time.store(time, Ordering::Relaxed);
        self.handle().save(chunks, time, players);
    }

    /// Hands chunks to the writer from another thread. It is to be dropped before
    /// [`Self::close`], which waits for it.
    pub fn handle(&self) -> Handle {
        Handle {
            source: self.source.clone(),
            jobs: self.jobs.clone(),
        }
    }

    /// Returns once every chunk handed over before has been tried; false if the disk
    /// refused one. Other threads may hand over meanwhile: theirs are not waited for.
    pub fn flush(&self) -> bool {
        // Without the writer, nothing gets written.
        self.ask_flush().recv().unwrap_or(false)
    }

    fn ask_flush(&self) -> mpsc::Receiver<bool> {
        let (done, told) = mpsc::channel();
        let waiting = self.source.unsaved().keys().copied().collect();
        let _ = self.jobs.send(Job::Flush(waiting, done));
        told
    }

    /// Returns once every chunk is on disk, or could not be written after several tries.
    pub fn close(self) {
        drop(self.jobs);
        if self.thread.join().is_err() {
            log::error!("The chunk writer panicked");
        }
    }
}

struct Writer {
    source: Arc<Source>,
    /// The folder of the journals.
    journals: PathBuf,
    compression: Compression,
    sync: bool,
    /// The chunks to be written as one, not tried yet. No chunk is in two of them.
    groups: Vec<together::Group>,
    next_group: u64,
    /// Whether it was said that a group was written chunk by chunk.
    told_apart: bool,
    /// The refused chunks which were said.
    told: HashSet<ChunkPos>,
    regions: RegionStorage,
    /// The `poi` files of the same dimension.
    pois: poi::Pois,
    /// The region files already copied.
    copied: HashSet<(i32, i32)>,
    /// The chunks to try again.
    failed: HashSet<ChunkPos>,
    retry: Duration,
    last_wait: Duration,
}

impl Writer {
    /// The chunks which the disk refuses.
    fn count_refused(&self) -> usize {
        let unsaved = self.source.unsaved();
        let played = |pos: &&ChunkPos| unsaved.get(pos).is_some_and(|(.., generated)| !generated);
        let refused = self.failed.iter().filter(played).count();
        drop(unsaved);
        self.source.refused.store(refused, Ordering::Relaxed);
        refused
    }

    fn run(mut self, queue: &mpsc::Receiver<Job>) {
        let mut retry_at = Instant::now();
        let mut next = None;
        loop {
            let job = if let Some(job) = next.take() {
                Ok(job)
            } else if self.failed.is_empty() {
                queue.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                queue.recv_timeout(retry_at.saturating_duration_since(Instant::now()))
            };
            match job {
                Ok(job) => {
                    if self.failed.is_empty() {
                        retry_at = Instant::now() + self.retry;
                    }
                    match job {
                        Job::Write(pos) => {
                            let mut positions = vec![pos];
                            while positions.len() < BATCH {
                                match queue.try_recv() {
                                    Ok(Job::Write(pos)) => positions.push(pos),
                                    Ok(job) => {
                                        next = Some(job);
                                        break;
                                    }
                                    Err(_) => break,
                                }
                            }
                            self.write_all(&positions);
                        }
                        Job::Together(chunks) => {
                            self.write_groups(chunks.into_iter().collect());
                        }
                        Job::Flush(waiting, done) => {
                            self.write_groups(waiting.iter().copied().collect());
                            for pos in self.failed.clone() {
                                self.write(pos);
                            }
                            let refused = |pos| self.failed.contains(pos);
                            let _ = done.send(!waiting.iter().any(refused));
                        }
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if !self.failed.is_empty() && Instant::now() >= retry_at {
                for pos in self.failed.clone() {
                    self.write(pos);
                }
                let count = self.count_refused();
                if count > 0 {
                    log::warn!("{count} changed chunks still cannot be saved: kept in memory");
                }
                retry_at = Instant::now() + self.retry;
            }
        }
        self.finish();
    }

    /// What is left is tried a few times more, then reported as lost.
    fn finish(mut self) {
        for attempt in 0..LAST_TRIES {
            let left: Vec<_> = self.source.unsaved().keys().copied().collect();
            if left.is_empty() {
                break;
            }
            if attempt > 0 {
                thread::sleep(self.last_wait);
            }
            self.write_groups(left.iter().copied().collect());
            for pos in left {
                self.write(pos);
            }
        }
        for pos in self.source.unsaved().keys() {
            log::error!(
                "Chunk [{}, {}] could not be saved: its last changes are lost",
                pos.x,
                pos.z
            );
        }
        if let Err(error) = self.regions.close().and(self.pois.close()) {
            log::error!("Failed to close the region files: {error}");
        }
    }

    /// [`Self::write`] of each, their encoding done ahead on several threads.
    fn write_all(&mut self, positions: &[ChunkPos]) {
        let waiting: Vec<_> = {
            let unsaved = self.source.unsaved();
            let entry = |pos: &ChunkPos| Some((*pos, unsaved.get(pos)?.clone()));
            positions.iter().filter_map(entry).collect()
        };
        let changed: Vec<_> = waiting
            .iter()
            .map(|(_, (chunk, time, ..))| (&**chunk, *time))
            .collect();
        let compression = self.compression;
        let encoded = catch_unwind(AssertUnwindSafe(|| encode::all(compression, &changed)));
        // After a panic each is encoded on its own, where it is caught and said.
        let mut ready: HashMap<_, _> = match encoded {
            Ok(encoded) => waiting
                .iter()
                .zip(encoded)
                .map(|((pos, (chunk, ..)), encoded)| (*pos, (chunk.clone(), encoded)))
                .collect(),
            Err(_) => HashMap::new(),
        };
        for &pos in positions {
            self.write_ready(pos, ready.remove(&pos));
        }
    }

    /// Writes `pos` if it is still waiting for it.
    fn write(&mut self, pos: ChunkPos) {
        self.try_write(pos);
        self.count_refused();
    }

    fn try_write(&mut self, pos: ChunkPos) {
        self.write_ready(pos, None);
    }

    /// `ready` is used if it is of the version which waits now.
    fn write_ready(&mut self, pos: ChunkPos, ready: Option<Ready>) {
        // A chunk of a group is written with it, or its journal would be taken for old.
        let Some((chunk, time, players, _)) = self.alone(pos) else {
            self.failed.remove(&pos);
            return;
        };
        // Those of this version of the chunk, whenever it was queued.
        if let Some(players) = players {
            players.wait();
        }
        let written = catch_unwind(AssertUnwindSafe(|| match ready {
            Some((of, encoded)) if Arc::ptr_eq(&of, &chunk) => self.store(&chunk, encoded),
            _ => self.store(&chunk, encode::one(self.compression, &chunk, time)),
        }))
        .unwrap_or_else(|_| Err(io::Error::other("encoding it failed")));
        match written {
            Ok(()) => {
                chunk.mark_saved();
                let mut unsaved = self.source.unsaved();
                // Unless a newer version took its place meanwhile.
                if unsaved
                    .get(&pos)
                    .is_some_and(|(kept, ..)| Arc::ptr_eq(kept, &chunk))
                {
                    unsaved.remove(&pos);
                }
                drop(unsaved);
                self.failed.remove(&pos);
                if self.told.remove(&pos) {
                    log::info!("Chunk [{}, {}] is saved", pos.x, pos.z);
                }
            }
            Err(error) => {
                if self.failed.insert(pos) && self.told.insert(pos) {
                    log::error!("Failed to save chunk [{}, {}]: {error}", pos.x, pos.z);
                    self.source.disk.chunk_failed("save", "chunk", pos, &error);
                }
            }
        }
    }

    fn store(&mut self, chunk: &LoadedChunk, encoded: Option<Encoded>) -> io::Result<()> {
        let Some(Encoded { nbt, record }) = encoded else {
            return Ok(());
        };
        self.make_way(chunk)?;
        self.put(chunk.chunk.pos(), &nbt, record?)
    }

    fn put(&mut self, pos: ChunkPos, nbt: &[u8], packed: Vec<u8>) -> io::Result<()> {
        let mut written = self
            .source
            .written
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        // Even a failed write may have moved things.
        *written += 1;
        self.regions.write_packed(pos, nbt, packed)
    }

    /// What the files need before `chunk` is written over what they hold.
    fn make_way(&mut self, chunk: &LoadedChunk) -> io::Result<()> {
        let pos = chunk.chunk.pos();
        let Some(saved) = chunk.saved() else {
            return Ok(());
        };

        // The loads wait for what holds this: the copies, then the write.
        let still = self
            .source
            .written
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        // Writing rewrites the header without the entries which could not be read, and an
        // unfinished chunk loses its blocks: the file is copied first.
        let region = (pos.x >> 5, pos.z >> 5);
        if self.copied.contains(&region) {
            if saved.replaces_blocks() {
                self.source.set_external_aside(pos)?;
            }
        } else if saved.replaces_blocks() || self.regions.check_damaged(pos)? {
            self.source.set_aside(pos)?;
            self.copied.insert(region);
        }
        // Nothing below needs the loads held back: they do not read the `poi` files, and only
        // this thread writes the region files.
        drop(still);
        let replaces = saved.replaces_blocks();
        let failure = self
            .pois
            .invalidate(&mut self.regions, &chunk.chunk, replaces);
        if let Some(error) = failure {
            log::error!(
                "The points of interest of chunk [{}, {}] cannot be marked: {error}. Vanilla \
                 may keep wrong ones in this region.",
                pos.x,
                pos.z
            );
            self.source.disk.chunk_failed("save", "poi", pos, &error);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
