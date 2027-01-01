//! The changed chunks, written to the region files on a thread of their own. The tick only
//! hands them over: they stay in [`Source`] until they are on disk, so that a chunk asked
//! again is never read older than it was let go, and a failed write loses nothing.
//! Between `save-off` and `save-on` the writer is held: what it is told of stays there.

use std::collections::HashSet;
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
use blazerod_nbt::{Tag, read_named, write_named};
use blazerod_world::ChunkPos;
use blazerod_world::region::{Compression, RegionStorage};

use self::encode::Encoded;
#[cfg(test)]
use super::DIMENSION;
use super::Source;
use crate::storage::Written;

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

/// What the writer is told.
enum Job {
    Write(ChunkPos),
    /// A group with these chunks is in [`Source::together`].
    Together(Vec<ChunkPos>),
    /// Decorations made something for these chunks ([`Generator::take_made`]).
    Made(Vec<ChunkPos>),
    /// The game asked for these chunks (true) or let go of them.
    Holds(Vec<(ChunkPos, bool)>),
    /// From here on, keeps what it is told of; or writes it and goes on.
    Hold(bool),
    /// Writes what is kept, and goes on keeping.
    WriteHeld,
    /// Tries what was refused once more, then says whether the disk took these chunks,
    /// those waiting when the flush was asked.
    Flush(Vec<ChunkPos>, mpsc::Sender<bool>),
    /// Answered once what was told before is done.
    #[cfg(test)]
    Settle(mpsc::Sender<()>),
}

/// See [`Saver::handle`].
#[derive(Clone)]
pub struct Handle {
    source: Arc<Source>,
    jobs: mpsc::Sender<Job>,
}

impl Handle {
    pub fn made(&self, chunks: Vec<ChunkPos>) {
        let _ = self.jobs.send(Job::Made(chunks));
    }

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
    /// What the writer was last told of [`Self::hold`].
    holds: bool,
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
            groups: together::Groups::default(),
            told_apart: false,
            told: HashSet::new(),
            regions,
            pois: poi::Pois::new(source.folder.with_file_name("poi"), compression, sync),
            copied: HashSet::new(),
            failed: HashSet::new(),
            game_holds: HashSet::new(),
            held: None,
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
            holds: false,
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

    /// How many more writes there is room for, `most` at most being under way.
    pub fn room(&self, most: usize) -> usize {
        most.saturating_sub(self.under_way(most))
    }

    /// The writes under way of what the game changed: handed over, not on disk yet and not
    /// refused by it. Those of the generation are apart, or a flight would keep what
    /// players build from being saved.
    /// Those refused are not counted, or a few bad files would stop all the other writes.
    /// Counted up to `most`, to stop the walk there: a release leaves many waiting.
    fn under_way(&self, most: usize) -> usize {
        let refused = self.source.refused.load(Ordering::Relaxed);
        let unsaved = self.source.unsaved();
        let played = unsaved.values().filter(|(.., generated)| !generated);
        let counted = played.take(refused.saturating_add(most)).count();
        counted.saturating_sub(refused)
    }

    /// Whether everything handed over is on disk.
    pub fn is_clear(&self) -> bool {
        self.source.unsaved().is_empty()
    }

    #[cfg(test)]
    pub fn pending(&self) -> usize {
        self.under_way(usize::MAX)
    }

    /// [`Self::save_after`] with no player file to wait for.
    #[cfg(test)]
    pub fn save(&self, chunks: Vec<Arc<LoadedChunk>>, time: i64) {
        self.save_after(chunks, time, None);
    }

    /// Tells the writer which chunks the game asks for and lets go of, after what it let
    /// go was handed over.
    pub fn holds(&self, changes: &[(ChunkPos, bool)]) {
        if !changes.is_empty() {
            let _ = self.jobs.send(Job::Holds(changes.to_vec()));
        }
    }

    /// Keeps `chunks` and has them written once `players` are, `time` being the game time to
    /// write in them.
    pub fn save_after(&self, chunks: Vec<Arc<LoadedChunk>>, time: i64, players: Option<&Written>) {
        self.source.time.store(time, Ordering::Relaxed);
        self.handle().save(chunks, time, players);
    }

    /// Whether what is handed over from now on, by any thread, stays unwritten until
    /// released or [`Self::write_held`]: it is read back from memory meanwhile. What was
    /// handed over before is written. [`Self::close`] writes everything.
    pub fn hold(&mut self, hold: bool) {
        if std::mem::replace(&mut self.holds, hold) != hold {
            let _ = self.jobs.send(Job::Hold(hold));
        }
    }

    #[cfg(test)]
    pub fn is_held(&self) -> bool {
        self.holds
    }

    /// Has written what is held back now.
    pub fn write_held(&self) {
        let _ = self.jobs.send(Job::WriteHeld);
    }

    /// Returns once the writer has done what it was told before, which writes nothing more.
    #[cfg(test)]
    pub fn settle(&self) {
        let (done, told) = mpsc::channel();
        let _ = self.jobs.send(Job::Settle(done));
        let _ = told.recv();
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
    /// The chunks the game has asked for and not let go of.
    game_holds: HashSet<ChunkPos>,
    source: Arc<Source>,
    /// The folder of the journals.
    journals: PathBuf,
    compression: Compression,
    sync: bool,
    /// The chunks to be written as one, not tried yet.
    groups: together::Groups,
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
    /// While held, what is left to write ([`Saver::hold`]).
    held: Option<HashSet<ChunkPos>>,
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
            // No try either while held.
            } else if self.failed.is_empty() || self.held.is_some() {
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
                            match &mut self.held {
                                Some(held) => held.extend(positions),
                                None => self.write_all(&positions),
                            }
                        }
                        Job::Made(chunks) => {
                            for pos in chunks {
                                self.write_made(pos);
                            }
                        }
                        Job::Holds(changes) => {
                            for (pos, asked) in changes {
                                if asked {
                                    self.game_holds.insert(pos);
                                } else if self.game_holds.remove(&pos) {
                                    self.write_made(pos);
                                }
                            }
                        }
                        Job::Together(chunks) => match &mut self.held {
                            Some(held) => held.extend(chunks),
                            None => self.write_groups(chunks),
                        },
                        Job::Hold(true) => {
                            self.held.get_or_insert_default();
                        }
                        Job::Hold(false) => {
                            self.write_held();
                            self.held = None;
                            for pos in self.source.generator.made_chunks() {
                                self.write_made(pos);
                            }
                        }
                        Job::WriteHeld => self.write_held(),
                        #[cfg(test)]
                        Job::Settle(done) => drop(done.send(())),
                        Job::Flush(waiting, done) => {
                            self.write_held();
                            self.write_groups(waiting.iter().copied());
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
            if self.held.is_none() && !self.failed.is_empty() && Instant::now() >= retry_at {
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

    /// Writes what [`Saver::hold`] kept back, in batches: what players changed first, so
    /// that a kill meanwhile loses new terrain before what was built.
    fn write_held(&mut self) {
        let Some(held) = &mut self.held else {
            return;
        };
        let held = std::mem::take(held);
        let unsaved = self.source.unsaved();
        let played = |pos: &ChunkPos| unsaved.get(pos).is_some_and(|(.., generated)| !generated);
        let (played, generated): (Vec<_>, Vec<_>) = held.into_iter().partition(played);
        drop(unsaved);
        for positions in [played, generated] {
            // Those of no group, then the groups which hold the others.
            for batch in positions.chunks(BATCH) {
                self.write_all(batch);
            }
            self.write_groups(positions);
        }
    }

    /// What is left is tried a few times more, then reported as lost.
    fn finish(mut self) {
        self.write_held();
        for attempt in 0..LAST_TRIES {
            let left: Vec<_> = self.source.unsaved().keys().copied().collect();
            if left.is_empty() {
                break;
            }
            if attempt > 0 {
                thread::sleep(self.last_wait);
            }
            self.write_groups(left.iter().copied());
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
        self.held = None;
        for pos in self.source.generator.made_chunks() {
            self.write_made(pos);
        }
        if let Err(error) = self.regions.close().and(self.pois.close()) {
            log::error!("Failed to close the region files: {error}");
        }
    }

    /// [`Self::write`] of each, as one batch: encoded together, and waiting for the disk a
    /// few times in all.
    fn write_all(&mut self, positions: &[ChunkPos]) {
        let mut seen = HashSet::new();
        let entries: Vec<_> = positions
            .iter()
            .filter(|&&pos| seen.insert(pos))
            .filter_map(|&pos| Some((pos, self.alone(pos)?)))
            .collect();
        if entries.len() < 2 {
            entries.iter().for_each(|&(pos, _)| self.write(pos));
        } else {
            let id = self.groups.id();
            self.write_as_one(id, entries);
            self.count_refused();
        }
    }

    /// Writes `pos` if it is still waiting for it.
    fn write(&mut self, pos: ChunkPos) {
        self.try_write(pos);
        self.count_refused();
    }

    fn try_write(&mut self, pos: ChunkPos) {
        // A chunk of a group is written with it, or its journal would be taken for old.
        let Some((chunk, time, players, _)) = self.alone(pos) else {
            self.failed.remove(&pos);
            return;
        };
        // Those of this version of the chunk, whenever it was queued.
        if let Some(players) = players {
            players.wait();
        }
        let written = catch_unwind(AssertUnwindSafe(|| {
            self.store(
                &chunk,
                encode::one(
                    self.compression,
                    &self.source.dimension,
                    &chunk,
                    time,
                    &*self.source.generator,
                ),
            )
        }))
        .unwrap_or_else(|_| Err(io::Error::other("encoding it failed")));
        match written {
            Ok(()) => {
                chunk.mark_saved();
                self.write_pois(&chunk, true);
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
                self.write_made(pos);
            }
            Err(error) => {
                if self.failed.insert(pos) && self.told.insert(pos) {
                    log::error!("Failed to save chunk [{}, {}]: {error}", pos.x, pos.z);
                    self.source.disk.chunk_failed("save", "chunk", pos, &error);
                }
            }
        }
    }

    /// Writes into the file of `pos` what decorations made for it, if that file is there
    /// and no newer version of the chunk is about to be written over it (which then gets
    /// it). It stays kept while the game holds the chunk: what the game saves later has
    /// not got it.
    fn write_made(&mut self, pos: ChunkPos) {
        if self.held.is_some()
            || !self.source.generator.keeps_made(pos)
            || self.source.unsaved().contains_key(&pos)
        {
            return;
        }
        let written = catch_unwind(AssertUnwindSafe(|| self.rewrite(pos)))
            .unwrap_or_else(|_| Err(io::Error::other("rewriting it failed")));
        match written {
            Ok(written) if !self.game_holds.contains(&pos) => {
                self.source.generator.forget_made(pos, written);
            }
            Ok(_) => {}
            Err(error) => {
                log::warn!("Chunk [{}, {}] of a structure: {error}", pos.x, pos.z);
            }
        }
    }

    /// How much was written: nothing if the chunk has no file yet.
    fn rewrite(&mut self, pos: ChunkPos) -> io::Result<usize> {
        let Some(read) = self.regions.read(pos).map_err(io::Error::other)? else {
            return Ok(0);
        };
        let (mut root, _) = read_named(&read, u64::MAX).map_err(io::Error::other)?;
        let Some(Tag::Compound(structures)) = root.get_mut("structures") else {
            return Ok(0);
        };
        let written = self.source.generator.write_made(pos, structures);
        if written > 0 {
            let mut nbt = Vec::new();
            write_named(&root, &mut nbt);
            let packed = RegionStorage::pack(self.compression, &nbt)?;
            self.put(pos, &nbt, packed)?;
            self.flush_if_syncing()?;
        }
        Ok(written)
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
        // Even a failed write may have moved things. A held one shows nothing yet: its
        // batch counts when it is published.
        if !self.regions.holds() {
            *written += 1;
        }
        self.regions.write_packed(pos, nbt, packed)
    }

    fn flush_if_syncing(&mut self) -> io::Result<()> {
        if self.sync {
            self.regions.flush()?;
        }
        Ok(())
    }

    /// Shows the readers what a batch has written.
    fn publish(&mut self) -> io::Result<()> {
        let mut written = self
            .source
            .written
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        *written += 1;
        self.regions.publish()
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
        // What follows takes it again for the `poi` file, which the loads read too.
        drop(still);
        // Not valid until the chunk is written: a crash between the two has the section read
        // again, never believed and wrong.
        self.write_pois(chunk, false);
        Ok(())
    }

    /// The points of interest of `chunk` into its `poi` file. A failure does not hold the
    /// chunk back, which matters more.
    fn write_pois(&mut self, chunk: &LoadedChunk, written: bool) {
        let Some(saved) = chunk.saved() else {
            return;
        };
        let pos = chunk.chunk.pos();
        // The loads read these files too.
        let mut writes = self
            .source
            .written
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let done = match written {
            false => self
                .pois
                .before(&chunk.chunk, chunk.pois(), saved.replaces_blocks()),
            true => self.pois.after(&chunk.chunk, chunk.pois()),
        };
        let failure = match done {
            Ok(changed) => {
                *writes += u64::from(changed);
                None
            }
            Err(error) => self.pois.first_failure(pos).then_some(error),
        };
        drop(writes);
        if let Some(error) = failure {
            log::error!(
                "The points of interest of chunk [{}, {}] cannot be written: {error}. Vanilla \
                 may keep wrong ones in this region.",
                pos.x,
                pos.z
            );
            self.source.disk.chunk_failed("save", "poi", pos, &error);
        }
    }
}

#[cfg(test)]
mod made_tests;
#[cfg(test)]
mod tests;
