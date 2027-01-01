//! The light thread, between the chunk workers and the tick (`ThreadedLevelLightEngine`): it asks
//! the [`Loader`] for the chunks the tick wants and their neighbors, lights them one at a time with
//! a [`LightStore`], and hands the tick each wanted chunk once it is lit.

use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use blazerod_data::BlockState;
use blazerod_game::loaded_chunks::{LoadedChunk, Loading};
use blazerod_world::ChunkPos;
use blazerod_world::light::{Arrival, ChangedSections, LightStore};
use blazerod_world::saved_chunk::SavedChunk;

use crate::chunks::{HALTED, Loader, Source};

/// What the tick changed since its last message.
#[derive(Default)]
pub struct Command {
    /// Blocks the tick wrote, in order: before anything else it says.
    written: Vec<([i32; 3], BlockState)>,
    /// Chunks wanted, each with the number of its request, or released (`None`).
    pub changes: Vec<(ChunkPos, Option<u64>)>,
    centers: Option<Vec<ChunkPos>>,
    /// Released chunks the tick read from disk or changed, saved or not: the thread may hold
    /// older ones.
    pub released: Vec<Arc<LoadedChunk>>,
    /// Told once there is nothing left to read or light.
    drain: Option<mpsc::Sender<()>>,
}

/// A wanted chunk, lit, or why it cannot be.
pub struct Answer {
    pub pos: ChunkPos,
    pub request: u64,
    pub loading: Loading,
    pub sendable: bool,
    /// Sendable without an unreadable neighbor: its light can be saved as correct.
    pub whole: bool,
    /// The sections whose light changed after block changes, none otherwise.
    pub changed: ChangedSections,
    /// Not an answer to the tick: a chunk it does not hold, whose file must no longer say that its
    /// light is right.
    pub outdated: bool,
}

/// An [`Answer`] for the tick: position, chunk, whether it can be sent, whether its light is
/// whole, the sections changed.
pub type Lit = (ChunkPos, Loading, bool, bool, ChangedSections);

/// How long the stop waits for the light of what is still on its way. What is not there then is
/// saved without `isLightOn`, and computed again when read back.
const DRAIN: Duration = Duration::from_secs(5);

/// The tick's side of the light thread. It never waits for it until it closes.
pub struct Light {
    commands: mpsc::Sender<Command>,
    answers: mpsc::Receiver<Answer>,
    /// The number of the latest request of each wanted chunk: what answers an earlier one is stale.
    wanted: HashMap<ChunkPos, u64>,
    requests: u64,
    centers: Vec<ChunkPos>,
    thread: JoinHandle<()>,
    /// How many batches of written blocks the thread has answered in full.
    applied: Arc<AtomicU64>,
    /// The [`Answer::outdated`] received and not taken yet.
    outdated: Vec<Arc<LoadedChunk>>,
}

impl Light {
    pub fn start(source: &Arc<Source>) -> io::Result<Self> {
        let (commands, received) = mpsc::channel();
        let (sender, answers) = mpsc::channel();
        let (started, start) = mpsc::channel();
        let source = source.clone();
        let applied = Arc::new(AtomicU64::new(0));
        let counter = applied.clone();
        let thread = thread::Builder::new()
            .name("Light".to_owned())
            .spawn(move || match Loader::start(&source) {
                Ok(loader) => {
                    let _ = started.send(Ok(()));
                    let sky = source.has_sky();
                    Worker::new(loader, sender, counter, sky).run(&received);
                }
                Err(error) => drop(started.send(Err(error))),
            })?;
        start
            .recv()
            .map_err(|_| io::Error::other("the light thread did not start"))??;
        Ok(Self {
            commands,
            answers,
            wanted: HashMap::new(),
            requests: 0,
            centers: Vec::new(),
            thread,
            applied,
            outdated: Vec::new(),
        })
    }

    /// Without a thread: the test reads what is asked and answers it, in the order it wants.
    #[cfg(test)]
    pub fn scripted() -> (Self, mpsc::Receiver<Command>, mpsc::Sender<Answer>) {
        let (commands, received) = mpsc::channel();
        let (answers, arrived) = mpsc::channel();
        let light = Self {
            commands,
            answers: arrived,
            wanted: HashMap::new(),
            requests: 0,
            centers: Vec::new(),
            thread: thread::spawn(|| {}),
            applied: Arc::default(),
            outdated: Vec::new(),
        };
        (light, received, answers)
    }

    fn send(&self, command: Command) {
        // A thread which is gone is reported by `arrived`.
        let _ = self.commands.send(command);
        self.thread.thread().unpark();
    }

    /// Passes on the chunks wanted or released, `centers` being sorted.
    pub fn request(&mut self, changes: Vec<(ChunkPos, bool)>, centers: Vec<ChunkPos>) {
        let moved = centers != self.centers;
        if moved {
            self.centers.clone_from(&centers);
        }
        if !moved && changes.is_empty() {
            return;
        }
        let number = |(pos, wanted)| {
            if wanted {
                self.requests += 1;
                self.wanted.insert(pos, self.requests);
            } else {
                self.wanted.remove(&pos);
            }
            (pos, wanted.then_some(self.requests))
        };
        let command = Command {
            written: Vec::new(),
            changes: changes.into_iter().map(number).collect(),
            centers: moved.then_some(centers),
            released: Vec::new(),
            drain: None,
        };
        self.send(command);
    }

    /// The blocks the tick wrote: to be told before the release of their chunks.
    pub fn change(&self, written: Vec<([i32; 3], BlockState)>) {
        if !written.is_empty() {
            self.send(Command {
                written,
                ..Command::default()
            });
        }
    }

    /// Chunks the tick released, those read from disk or changed: the thread may still hold what
    /// they were.
    pub fn keep(&self, released: Vec<Arc<LoadedChunk>>) {
        if !released.is_empty() {
            self.send(Command {
                released,
                ..Command::default()
            });
        }
    }

    /// The batches of written blocks whose answers are all sent. To be read before
    /// [`Self::arrived`], which then holds them.
    pub fn applied(&self) -> u64 {
        self.applied.load(Ordering::Acquire)
    }

    /// What arrived since the last call: each chunk with whether it can be sent. A chunk comes
    /// again when that changes, or its light.
    ///
    /// # Panics
    ///
    /// If the light thread has stopped: no chunk can be loaded any more, so the server must stop.
    pub fn arrived(&mut self) -> Vec<Lit> {
        let (arrived, alive) = self.take();
        assert!(
            alive,
            "The light thread stopped (see its error above): chunks can no longer be loaded"
        );
        arrived
    }

    /// The chunks the tick does not hold whose file is to be written again, without light.
    pub fn take_outdated(&mut self) -> Vec<Arc<LoadedChunk>> {
        std::mem::take(&mut self.outdated)
    }

    /// The answers waiting, and whether more can come.
    fn take(&mut self) -> (Vec<Lit>, bool) {
        let mut arrived = Vec::new();
        loop {
            match self.answers.try_recv() {
                Ok(answer) if answer.outdated => self.outdated.extend(answer.loading.ok()),
                Ok(answer) if self.wanted.get(&answer.pos) == Some(&answer.request) => {
                    let Answer {
                        pos,
                        loading,
                        sendable,
                        whole,
                        changed,
                        ..
                    } = answer;
                    arrived.push((pos, loading, sendable, whole, changed));
                }
                Ok(_) => {}
                Err(TryRecvError::Empty) => return (arrived, true),
                Err(TryRecvError::Disconnected) => return (arrived, false),
            }
        }
    }

    /// What has arrived by now, without waiting nor minding whether the thread still runs: for
    /// the stop.
    pub fn arrived_so_far(&mut self) -> Vec<Lit> {
        self.take().0
    }

    /// Returns once the thread has answered all it was asked, taking none of the answers.
    #[cfg(test)]
    pub fn settle(&self) {
        let (done, drained) = mpsc::channel();
        self.send(Command {
            drain: Some(done),
            ..Command::default()
        });
        let _ = drained.recv();
    }

    /// Before the stop: waits for what is being read and lit, [`DRAIN`] at most, and returns what
    /// arrived, to be saved.
    pub fn drain(&mut self) -> Vec<Lit> {
        if !self.thread.is_finished() {
            let (done, drained) = mpsc::channel();
            self.send(Command {
                drain: Some(done),
                ..Command::default()
            });
            if drained.recv_timeout(DRAIN).is_err() {
                log::warn!("Stopping before the light of every chunk was computed");
            }
        }
        self.take().0
    }

    /// Returns once the light thread and the chunk workers are done.
    pub fn close(self) {
        drop(self.commands);
        self.thread.thread().unpark();
        if self.thread.join().is_err() {
            log::error!("The light thread panicked");
        }
    }
}

/// A chunk and its eight neighbors.
const AROUND: [(i32, i32); 9] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (0, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// A chunk the tick wants.
struct Wanted {
    request: u64,
    /// What the last answer said about sending, once there has been one.
    sendable: Option<bool>,
}

struct Worker {
    loader: Loader,
    store: LightStore,
    answers: mpsc::Sender<Answer>,
    centers: Vec<ChunkPos>,
    wanted: HashMap<ChunkPos, Wanted>,
    /// The chunks the store holds, with the light the tick was last given.
    chunks: HashMap<ChunkPos, Arc<LoadedChunk>>,
    failed: HashMap<ChunkPos, Arc<str>>,
    /// The chunks asked of the loader and not arrived yet.
    reading: HashSet<ChunkPos>,
    /// The chunks to ask the loader for again, without the store knowing.
    again: Vec<(ChunkPos, bool)>,
    applied: Arc<AtomicU64>,
    drain: Option<mpsc::Sender<()>>,
}

impl Worker {
    fn new(
        loader: Loader,
        answers: mpsc::Sender<Answer>,
        applied: Arc<AtomicU64>,
        sky: bool,
    ) -> Self {
        Self {
            loader,
            store: if sky {
                LightStore::default()
            } else {
                LightStore::without_sky()
            },
            answers,
            centers: Vec::new(),
            wanted: HashMap::new(),
            chunks: HashMap::new(),
            failed: HashMap::new(),
            reading: HashSet::new(),
            again: Vec::new(),
            applied,
            drain: None,
        }
    }

    /// Until the tick drops its side. Parked when there is nothing to do: the tick and the chunk
    /// workers unpark it.
    fn run(mut self, commands: &mpsc::Receiver<Command>) {
        loop {
            loop {
                match commands.try_recv() {
                    Ok(command) => self.apply(command),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return self.loader.close(),
                }
            }
            let lit = self.turn();
            if !lit {
                if self.reading.is_empty()
                    && let Some(done) = self.drain.take()
                {
                    let _ = done.send(());
                }
                thread::park();
            }
        }
    }

    /// Passes the requests on, takes what arrived, lights one chunk at most and tells the tick.
    /// `false` if there was nothing to light.
    fn turn(&mut self) -> bool {
        let mut requests = self.store.take_requests();
        for &(pos, wanted) in &requests {
            if wanted {
                self.reading.insert(pos);
            } else {
                self.reading.remove(&pos);
                self.chunks.remove(&pos);
                self.failed.remove(&pos);
            }
        }
        // Not what was released since.
        let again = self.again.drain(..);
        requests.extend(again.filter(|(pos, _)| self.reading.contains(pos)));
        self.loader.request(requests, self.centers.clone());
        let arrived: Vec<_> = self.loader.arrived().collect();
        for (pos, loading) in arrived {
            self.arrive(pos, loading);
        }
        let lit = self.store.step();
        for update in self.store.take_updates() {
            self.answer(update.pos, update.sendable, ChangedSections::default());
        }
        lit
    }

    fn apply(&mut self, command: Command) {
        if command.drain.is_some() {
            self.drain = command.drain;
        }
        if let Some(centers) = command.centers {
            self.centers.clone_from(&centers);
            self.store.set_centers(centers);
        }
        for chunk in command.released {
            if let Some(held) = self.chunks.get_mut(&chunk.chunk.pos()) {
                *held = chunk;
            }
        }
        if !command.written.is_empty() {
            for (pos, changed) in self.store.change(&command.written) {
                // Not said yet, its whole light will be.
                if let Some(sendable) = self.wanted.get(&pos).and_then(|w| w.sendable) {
                    self.answer(pos, sendable, changed);
                } else {
                    self.outdate(pos);
                }
            }
            // After the answers: whoever reads the count finds them.
            self.applied.fetch_add(1, Ordering::Release);
        }
        for (pos, request) in command.changes {
            let Some(request) = request else {
                self.wanted.remove(&pos);
                self.store.want(pos, false);
                continue;
            };
            let wanted = self.wanted.entry(pos).or_insert(Wanted {
                request,
                sendable: None,
            });
            wanted.request = request;
            let known = wanted.sendable;
            self.store.want(pos, true);
            if self.failed.contains_key(&pos) {
                // It was a neighbor, or the tick asks again: read it again.
                self.store.retry(pos);
            } else if let Some(sendable) = known {
                // The earlier answer is now stale.
                self.answer(pos, sendable, ChangedSections::default());
            } else if self.reading.contains(&pos) {
                // A read under way may date from before (#392): its answer is to be ignored.
                self.again.push((pos, true));
            }
        }
    }

    fn arrive(&mut self, pos: ChunkPos, loading: Loading) {
        self.reading.remove(&pos);
        // Not made: the server stops, and nobody is to be told.
        if matches!(&loading, Err(reason) if **reason == *HALTED) {
            return;
        }
        match loading {
            Ok(chunk) => {
                let blocks = chunk.chunk.clone();
                let arrival = match chunk.saved().and_then(SavedChunk::saved_light) {
                    Some(light) => Arrival::Saved(blocks, light.clone()),
                    None => Arrival::New(blocks),
                };
                self.failed.remove(&pos);
                self.chunks.insert(pos, chunk);
                self.store.arrive(pos, arrival);
            }
            Err(reason) => {
                self.failed.insert(pos, reason.clone());
                self.store.arrive(pos, Arrival::Unreadable);
                if let Some(wanted) = self.wanted.get(&pos) {
                    let _ = self.answers.send(Answer {
                        pos,
                        request: wanted.request,
                        loading: Err(reason),
                        sendable: false,
                        whole: false,
                        changed: ChangedSections::default(),
                        outdated: false,
                    });
                }
            }
        }
    }

    /// The file of `pos`, which the tick does not hold, must no longer say its light is right.
    fn outdate(&mut self, pos: ChunkPos) {
        if let Some(chunk) = self.chunks.get_mut(&pos)
            && chunk.saved().is_some_and(|saved| saved.light_is_correct())
        {
            Arc::make_mut(chunk).unlight();
            let _ = self.answers.send(Answer {
                pos,
                request: 0,
                loading: Ok(chunk.clone()),
                sendable: false,
                whole: false,
                changed: ChangedSections::default(),
                outdated: true,
            });
        }
    }

    fn answer(&mut self, pos: ChunkPos, sendable: bool, changed: ChangedSections) {
        let (Some(wanted), Some(chunk), Some(light)) = (
            self.wanted.get_mut(&pos),
            self.chunks.get_mut(&pos),
            self.store.light(pos),
        ) else {
            return;
        };
        wanted.sendable = Some(sendable);
        if *chunk.light != *light {
            let chunk = Arc::make_mut(chunk);
            chunk.light = Arc::new(light.clone());
            chunk.frame = std::sync::OnceLock::new();
        }
        let walled = AROUND.iter().any(|&(dx, dz)| {
            let near = ChunkPos {
                x: pos.x.saturating_add(dx),
                z: pos.z.saturating_add(dz),
            };
            self.failed.contains_key(&near)
        });
        let _ = self.answers.send(Answer {
            pos,
            request: wanted.request,
            loading: Ok(chunk.clone()),
            sendable,
            whole: sendable && !walled,
            changed,
            outdated: false,
        });
    }
}

#[cfg(test)]
mod tests;
