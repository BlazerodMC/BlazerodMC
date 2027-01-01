//! The entity files (`entities/r.X.Z.mca`), on a thread of their own: the tick never waits for
//! the disk. The jobs of the game are done in order, so what is read again is never older than
//! what was written. What cannot be written is kept and tried again.

use crate::disk::Disk;
use std::collections::{HashMap, HashSet};
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use blazerod_game::game::EntityJob;
use blazerod_nbt::{Compound, MAX_DEPTH, Tag, read_named, write_named};
use blazerod_world::ChunkPos;
use blazerod_world::region::{Compression, RegionStorage};
use blazerod_world::save::DATA_VERSION;

use crate::chunks::keep_a_copy;

/// Between two tries of what could not be written.
const RETRY: Duration = Duration::from_secs(5);
/// At the stop: the tries of what is left, and the wait between them.
const LAST_TRIES: u32 = 5;
const LAST_WAIT: Duration = Duration::from_secs(1);

/// The answer to [`EntityJob::Read`].
pub type Read = (ChunkPos, u64, Vec<Compound>);

enum Order {
    Job(EntityJob),
    /// Nothing further is done before the other end is dropped.
    After(mpsc::Receiver<()>),
    /// Tries what was refused once more, then says whether everything is on disk.
    Flush(mpsc::Sender<bool>),
}

/// How far the thread has got, for [`EntityFiles::is_clear`].
#[derive(Default)]
struct Progress {
    /// The jobs done.
    done: AtomicU64,
    /// The writes the disk has refused, which are still to be made.
    refused: AtomicUsize,
}

pub struct EntityFiles {
    /// The jobs asked.
    asked: AtomicU64,
    progress: Arc<Progress>,
    jobs: mpsc::Sender<Order>,
    read: mpsc::Receiver<Read>,
    thread: JoinHandle<()>,
    /// Whether the files are written with `sync`.
    #[cfg(test)]
    pub syncs: bool,
}

impl EntityFiles {
    pub fn start(
        folder: PathBuf,
        compression: Compression,
        sync: bool,
        disk: Arc<Disk>,
    ) -> io::Result<Self> {
        let (jobs, queue) = mpsc::channel();
        let (answers, read) = mpsc::channel();
        let progress = Arc::new(Progress::default());
        let mut files = Files::new(folder, compression, sync, disk);
        files.progress = progress.clone();
        #[cfg(test)]
        let syncs = files.regions.syncs();
        let thread = thread::Builder::new()
            .name("Entity IO".to_owned())
            .spawn(move || files.run(&queue, &answers))?;
        Ok(Self {
            asked: AtomicU64::new(0),
            progress,
            jobs,
            read,
            thread,
            #[cfg(test)]
            syncs,
        })
    }

    pub fn ask(&self, jobs: Vec<EntityJob>) {
        self.send(jobs.into_iter().map(Order::Job));
    }

    /// Asks `jobs`, to be done only once `players` disconnects: as vanilla, the player files are
    /// written first, so that a crash in between does not leave an item in both.
    pub fn ask_after(&self, players: mpsc::Receiver<()>, jobs: Vec<EntityJob>) {
        self.send(std::iter::once(Order::After(players)));
        self.ask(jobs);
    }

    fn send(&self, orders: impl Iterator<Item = Order>) {
        for order in orders {
            if matches!(order, Order::Job(_)) {
                self.asked.fetch_add(1, Ordering::Relaxed);
            }
            if self.jobs.send(order).is_err() {
                log::error!("Entities cannot be saved: the entity file thread is gone");
                return;
            }
        }
    }

    /// Returns once every job asked so far is done; false if something is not on disk.
    pub fn flush(&self) -> bool {
        let (done, told) = mpsc::channel();
        self.send(std::iter::once(Order::Flush(done)));
        // Without the thread, nothing gets written.
        told.recv().unwrap_or(false)
    }

    /// Whether every job asked is done and nothing the disk refused is still to be written.
    pub fn is_clear(&self) -> bool {
        // The count of the jobs first: what they left is then seen.
        let done = self.progress.done.load(Ordering::Acquire);
        done == self.asked.load(Ordering::Relaxed)
            && self.progress.refused.load(Ordering::Relaxed) == 0
    }

    /// What has been read since the last call.
    pub fn read(&self) -> impl Iterator<Item = Read> {
        self.read.try_iter()
    }

    /// Returns once every job asked is done.
    pub fn close(self) {
        drop(self.jobs);
        if self.thread.join().is_err() {
            log::error!("The entity file thread panicked");
        }
    }
}

struct Files {
    progress: Arc<Progress>,
    folder: PathBuf,
    regions: RegionStorage,
    disk: Arc<Disk>,
    /// Set while what the disk refused is tried again: its failure has been said.
    retrying: bool,
    /// What the disk has refused: the entities, and whether they are all those of the chunk.
    unwritten: HashMap<ChunkPos, (Vec<Compound>, bool)>,
    /// The region files already copied.
    copied: HashSet<(i32, i32)>,
}

impl Files {
    fn new(folder: PathBuf, compression: Compression, sync: bool, disk: Arc<Disk>) -> Self {
        Self {
            progress: Arc::default(),
            regions: RegionStorage::new(&folder, compression, sync),
            folder,
            disk,
            retrying: false,
            unwritten: HashMap::new(),
            copied: HashSet::new(),
        }
    }

    fn run(mut self, queue: &mpsc::Receiver<Order>, answers: &mpsc::Sender<Read>) {
        let mut retry_at = Instant::now() + RETRY;
        loop {
            self.progress
                .refused
                .store(self.unwritten.len(), Ordering::Relaxed);
            let job = if self.unwritten.is_empty() {
                queue.recv().map_err(|_| RecvTimeoutError::Disconnected)
            } else {
                queue.recv_timeout(retry_at.saturating_duration_since(Instant::now()))
            };
            let handled = matches!(job, Ok(Order::Job(_)));
            match job {
                Ok(Order::Job(EntityJob::Read { pos, request })) => {
                    if let Some(entities) = self.read(pos) {
                        let _ = answers.send((pos, request, entities));
                    }
                }
                Ok(Order::Job(EntityJob::Write {
                    pos,
                    entities,
                    whole,
                })) => self.write(pos, entities, whole),
                // An error is all there is to wait for: nothing is ever sent.
                Ok(Order::After(players)) => drop(players.recv()),
                Ok(Order::Flush(done)) => {
                    self.retry();
                    let _ = done.send(self.unwritten.is_empty());
                }
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {}
            }
            if handled {
                self.progress
                    .refused
                    .store(self.unwritten.len(), Ordering::Relaxed);
                self.progress.done.fetch_add(1, Ordering::Release);
            }
            if Instant::now() >= retry_at {
                self.retry();
                retry_at = Instant::now() + RETRY;
            }
        }
        for attempt in 0..LAST_TRIES {
            if self.unwritten.is_empty() {
                break;
            }
            if attempt > 0 {
                thread::sleep(LAST_WAIT);
            }
            self.retry();
        }
        for pos in self.unwritten.keys() {
            log::error!(
                "Entities of chunk [{}, {}] could not be saved: they are lost",
                pos.x,
                pos.z
            );
        }
        if let Err(error) = self.regions.close() {
            log::error!("Failed to close the entity region files: {error}");
        }
    }

    /// What the chunk holds. None if it cannot be told: the file is then left as it is.
    fn read(&mut self, pos: ChunkPos) -> Option<Vec<Compound>> {
        if let Some((entities, true)) = self.unwritten.get(&pos) {
            return Some(entities.clone());
        }
        let mut stored = self.guarded("load", pos, |files| files.stored(pos))?;
        if let Some((entities, _)) = self.unwritten.get(&pos) {
            stored = joined(stored, entities.clone());
        }
        Some(stored)
    }

    fn write(&mut self, pos: ChunkPos, mut entities: Vec<Compound>, mut whole: bool) {
        if let Some((before, before_whole)) = self.unwritten.remove(&pos)
            && !whole
        {
            entities = joined(before, entities);
            whole = before_whole;
        }
        let done = self.guarded("save", pos, |files| files.store(pos, &entities, whole));
        if done.is_none() {
            self.unwritten.insert(pos, (entities, whole));
        }
    }

    fn retry(&mut self) {
        let waiting: Vec<_> = self.unwritten.keys().copied().collect();
        for pos in waiting {
            if let Some((entities, whole)) = self.unwritten.remove(&pos) {
                // Vanilla tries a write once, and says so once.
                self.retrying = true;
                self.write(pos, entities, whole);
                self.retrying = false;
            }
        }
    }

    /// Runs `access`, reporting its failure, panic included.
    fn guarded<T>(
        &mut self,
        what: &str,
        pos: ChunkPos,
        access: impl FnOnce(&mut Self) -> io::Result<T>,
    ) -> Option<T> {
        let done = catch_unwind(AssertUnwindSafe(|| access(self)))
            .unwrap_or_else(|_| Err(io::Error::other("it failed")));
        done.inspect_err(|error| {
            if self.retrying {
                return;
            }
            log::error!(
                "Entities of chunk [{}, {}] of {}: {error}",
                pos.x,
                pos.z,
                self.folder.display()
            );
            // Another version: vanilla converts it and reports nothing.
            if error.kind() == io::ErrorKind::Unsupported {
                self.disk.check();
            } else {
                self.disk.chunk_failed(what, "entities", pos, error);
            }
        })
        .ok()
    }

    /// The entities of the file. A corrupt chunk has none, once its file is copied; another
    /// version is an error.
    fn stored(&mut self, pos: ChunkPos) -> io::Result<Vec<Compound>> {
        let bytes = match self.regions.read(pos) {
            Ok(bytes) => bytes,
            Err(blazerod_world::Error::Corrupt(why)) => return self.set_aside(pos, &why),
            Err(error) => return Err(io::Error::other(error.to_string())),
        };
        let Some(bytes) = bytes else {
            if self.regions.check_damaged(pos)? {
                return self.set_aside(pos, "its region file is damaged");
            }
            return Ok(Vec::new());
        };
        let root = match read_named(&bytes, u64::MAX) {
            Ok((root, _)) => root,
            Err(error) => return self.set_aside(pos, &format!("invalid NBT ({error:?})")),
        };
        // `EntityStorage.loadEntities`: a wrong position is reported, the entities still read.
        if !self.retrying {
            self.check_position(&root, pos);
        }
        let version = root.get("DataVersion").and_then(Tag::as_int);
        if version != Some(DATA_VERSION) {
            let message = format!("DataVersion {version:?} is not converted: left untouched");
            return Err(io::Error::new(io::ErrorKind::Unsupported, message));
        }
        let entities = match root.get("Entities") {
            Some(Tag::List(list)) => list
                .iter()
                .map(|entry| match entry {
                    Tag::Compound(entity) => Some(entity.clone()),
                    _ => None,
                })
                .collect(),
            _ => None,
        };
        match entities {
            Some(entities) => Ok(entities),
            None => self.set_aside(pos, "no list of entities"),
        }
    }

    fn check_position(&self, root: &Compound, pos: ChunkPos) {
        let stored = match root.get("Position") {
            Some(Tag::IntArray(at)) => <[i32; 2]>::try_from(at.as_slice()).ok(),
            _ => None,
        };
        match stored.map(|[x, z]| ChunkPos { x, z }) {
            Some(stored) if stored == pos => {}
            Some(stored) => {
                log::error!(
                    "Chunk file at [{}, {}] is in the wrong location. (got [{}, {}])",
                    pos.x,
                    pos.z,
                    stored.x,
                    stored.z
                );
                self.disk.chunk_misplaced("entities", stored, pos);
            }
            None => {
                let error = "Failed to parse chunk position info";
                log::warn!("{error} of [{}, {}]", pos.x, pos.z);
                self.disk.chunk_failed("load", "entities", pos, &error);
            }
        }
    }

    /// Copies the files of `pos`, once, before they are written over.
    fn set_aside(&mut self, pos: ChunkPos, why: &str) -> io::Result<Vec<Compound>> {
        let region = (pos.x >> 5, pos.z >> 5);
        keep_a_copy(&self.folder.join(format!("c.{}.{}.mcc", pos.x, pos.z)))?;
        if !self.copied.contains(&region) {
            keep_a_copy(&self.folder.join(format!("r.{}.{}.mca", region.0, region.1)))?;
            self.copied.insert(region);
        }
        if !self.retrying {
            log::error!(
                "Entities of chunk [{}, {}] of {} are corrupt ({why}): a copy of the files is kept \
                 beside them",
                pos.x,
                pos.z,
                self.folder.display()
            );
            self.disk.chunk_failed("load", "entities", pos, &why);
        }
        Ok(Vec::new())
    }

    /// `EntityStorage.storeEntities`: a chunk without entities is removed.
    fn store(&mut self, pos: ChunkPos, entities: &[Compound], whole: bool) -> io::Result<()> {
        let entities = if whole {
            // Writing rewrites the header without the entries which could not be read.
            if self.regions.check_damaged(pos)? {
                self.set_aside(pos, "its region file is damaged")?;
            }
            entities.to_vec()
        } else {
            joined(self.stored(pos)?, entities.to_vec())
        };
        let mut entities = entities;
        let count = entities.len();
        // The root and the list are two levels of the file.
        entities.retain(|entity| !entity.nests_more_than(MAX_DEPTH - 2));
        if entities.len() < count {
            log::warn!(
                "Chunk [{}, {}]: {} entities nest too deep to be read back and are not saved",
                pos.x,
                pos.z,
                count - entities.len()
            );
        }
        if entities.is_empty() {
            return self.regions.remove(pos);
        }
        let mut root = Compound::new();
        root.insert("DataVersion", Tag::Int(DATA_VERSION));
        root.insert("Position", Tag::IntArray(vec![pos.x, pos.z]));
        let list = entities.into_iter().map(Tag::Compound).collect();
        root.insert("Entities", Tag::List(list));
        let mut nbt = Vec::new();
        write_named(&root, &mut nbt);
        self.regions.write(pos, &nbt)
    }
}

/// `before` and `after`, those of `before` with a UUID of `after` left out.
fn joined(before: Vec<Compound>, after: Vec<Compound>) -> Vec<Compound> {
    let ids: Vec<_> = after.iter().filter_map(|e| e.get("UUID")).collect();
    let mut all: Vec<_> = before
        .into_iter()
        .filter(|e| e.get("UUID").is_none_or(|id| !ids.contains(&id)))
        .collect();
    drop(ids);
    all.extend(after);
    all
}

#[cfg(test)]
mod tests;
