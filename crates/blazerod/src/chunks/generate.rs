//! The features of a noise world, run for the chunks asked for (#599).
//!
//! One thread, `Generation`, owns the [`Scheduler`] and so every unfinished chunk. Its
//! workers read or make chunks and run decorations, each on chunks which are theirs
//! alone for the job: nothing is locked. A chunk leaves it once final.

use std::collections::HashMap;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle, Thread};
use std::time::Instant;

use blazerod_game::generation::schedule::{Job, Scheduler};
use blazerod_game::generation::{Held, NoiseGenerator, unfinished};
use blazerod_game::loaded_chunks::{LoadedChunk, Loading};
use blazerod_world::ChunkPos;
use blazerod_world::saved_chunk::SavedChunk;

use super::save::Handle;
use super::{Command, HALTED, Reader, Source};

/// The unfinished chunks which nothing pending needs, kept for the next requests.
const KEPT: usize = 1024;

type Arrived = (mpsc::Sender<(ChunkPos, u64, Loading)>, Thread);

enum Event {
    /// Who the answers to [`Event::Tick`] go to.
    Serve(Arrived),
    Tick(Command),
    Ask(ChunkPos, mpsc::Sender<Loading>),
    Obtained(ChunkPos, Box<Held>, bool),
    /// A final chunk read anew from the world.
    Loaded(ChunkPos, Loading),
    /// The nine chunks of a decoration, and which of them it changed.
    Decorated(ChunkPos, Box<[Held; 9]>, [bool; 9]),
    Halt,
    Stop,
}

/// What a worker is asked to do.
enum Work {
    Job(Job<Held>),
    /// Read a chunk which is final, to be given.
    Load(ChunkPos),
}

/// The generation thread of a [`Source`].
pub struct Generation {
    events: mpsc::Sender<Event>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Generation {
    /// Without a `writer`, nothing is saved.
    pub fn start(
        noise: Arc<NoiseGenerator>,
        source: &Arc<Source>,
        writer: Option<Handle>,
        workers: usize,
    ) -> io::Result<Self> {
        let (events, received) = mpsc::channel();
        let (jobs, to_do) = mpsc::channel();
        let to_do = Arc::new(Mutex::new(to_do));
        let threads = (1..=workers)
            .map(|n| {
                let worker = Worker {
                    noise: noise.clone(),
                    source: source.clone(),
                    jobs: to_do.clone(),
                    events: events.clone(),
                    reader: source.shared_regions(workers),
                };
                thread::Builder::new()
                    .name(format!("Generation Worker #{n}"))
                    .spawn(move || worker.run())
            })
            .collect::<io::Result<Vec<_>>>()?;
        let driver = Driver {
            source: source.clone(),
            writer,
            scheduler: Scheduler::default(),
            jobs,
            idle: workers,
            workers,
            arrived: None,
            wanted: HashMap::new(),
            asks: HashMap::new(),
            centers: Vec::new(),
            moved: false,
            reorder_after: Instant::now(),
            halted: false,
            stopping: false,
        };
        let thread = thread::Builder::new()
            .name("Generation".to_owned())
            .spawn(move || driver.run(&received, threads))?;
        Ok(Self {
            events,
            thread: Mutex::new(Some(thread)),
        })
    }

    /// Has the answers to the commands of [`Self::commands`] sent to `arrived`.
    pub fn serve(&self, arrived: mpsc::Sender<(ChunkPos, u64, Loading)>, owner: Thread) {
        let _ = self.events.send(Event::Serve((arrived, owner)));
    }

    /// Where the commands of a [`super::Loader`] go. `false`: the thread is gone.
    pub fn commands(&self) -> impl Fn(Command) -> bool + Send + use<> {
        let events = self.events.clone();
        move |command| events.send(Event::Tick(command)).is_ok()
    }

    /// Waits for a final chunk. `None` once stopped.
    pub fn ask(&self, pos: ChunkPos) -> Option<Loading> {
        self.ask_ahead(pos)?.recv().ok()
    }

    /// [`Self::ask`] without the wait: what is sent next comes after it.
    pub(super) fn ask_ahead(&self, pos: ChunkPos) -> Option<mpsc::Receiver<Loading>> {
        let (reply, answer) = mpsc::channel();
        self.events.send(Event::Ask(pos, reply)).ok()?;
        Some(answer)
    }

    /// No new job from now on, and every request is answered [`HALTED`].
    pub fn halt(&self) {
        let _ = self.events.send(Event::Halt);
    }

    /// Returns once the jobs under way are done and what they changed is handed to the
    /// writer. What is asked and not ready is given up.
    pub fn stop(&self) {
        let _ = self.events.send(Event::Stop);
        let thread = self.thread.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(thread) = { thread }.take()
            && thread.join().is_err()
        {
            log::error!("The generation thread panicked");
        }
    }
}

struct Driver {
    source: Arc<Source>,
    writer: Option<Handle>,
    scheduler: Scheduler<Held>,
    jobs: mpsc::Sender<Work>,
    /// Workers with nothing to do, of `workers`.
    idle: usize,
    workers: usize,
    arrived: Option<Arrived>,
    /// What the loader waits for, with the number of each request.
    wanted: HashMap<ChunkPos, u64>,
    /// Who else waits, and for what.
    asks: HashMap<ChunkPos, Vec<mpsc::Sender<Loading>>>,
    centers: Vec<ChunkPos>,
    /// The players have moved since the scheduler was last reordered.
    moved: bool,
    reorder_after: Instant,
    /// The server stops: nothing more is made.
    halted: bool,
    stopping: bool,
}

impl Driver {
    fn run(mut self, events: &mpsc::Receiver<Event>, workers: Vec<JoinHandle<()>>) {
        while !(self.stopping && self.idle == self.workers) {
            // The workers hold a sender each: it ends with them, after `Stop`.
            let Ok(event) = events.recv() else {
                break;
            };
            self.apply(event);
            while let Ok(event) = events.try_recv() {
                self.apply(event);
            }
            self.pump();
        }
        drop(self.jobs);
        for worker in workers {
            if worker.join().is_err() {
                log::error!("A generation worker panicked");
            }
        }
    }

    fn apply(&mut self, event: Event) {
        match event {
            Event::Serve(arrived) => self.arrived = Some(arrived),
            Event::Tick((changes, centers)) => self.tick(changes, centers),
            Event::Ask(pos, reply) => {
                self.asks.entry(pos).or_default().push(reply);
                if self.halted {
                    self.answer(pos, &Err(HALTED.into()));
                } else {
                    self.scheduler.hurry(pos);
                }
            }
            Event::Obtained(pos, held, decorated) => {
                self.idle += 1;
                let sealed = held.sealed;
                self.scheduler.obtained(pos, *held, decorated, sealed);
            }
            Event::Loaded(pos, loading) => self.answer(pos, &loading),
            Event::Decorated(pos, chunks, changed) => {
                self.idle += 1;
                self.decorated(pos, *chunks, changed);
            }
            Event::Halt => {
                self.halted = true;
                let waiting = self.wanted.keys().chain(self.asks.keys());
                for pos in waiting.copied().collect::<Vec<_>>() {
                    self.answer(pos, &Err(HALTED.into()));
                }
            }
            Event::Stop => self.stopping = true,
        }
    }

    fn tick(&mut self, changes: Vec<(ChunkPos, Option<u64>)>, centers: Option<Vec<ChunkPos>>) {
        if let Some(centers) = centers {
            self.scheduler.set_centers(&centers);
            self.centers = centers;
            self.moved = true;
        }
        let mut added = Vec::new();
        for (pos, request) in changes {
            if let Some(request) = request {
                self.wanted.insert(pos, request);
                added.push(pos);
            } else if self.wanted.remove(&pos).is_some() && !self.asks.contains_key(&pos) {
                self.scheduler.cancel(pos);
            }
        }
        // The nearest to a player first.
        let centers = &self.centers;
        added.sort_by_cached_key(|pos| {
            let distance = centers.iter().map(|center| {
                let x = center.x.abs_diff(pos.x);
                x.max(center.z.abs_diff(pos.z))
            });
            (distance.min().unwrap_or(u32::MAX), pos.x, pos.z)
        });
        added.retain(|pos| self.wanted.contains_key(pos));
        if self.halted {
            for pos in added {
                self.answer(pos, &Err(HALTED.into()));
            }
        } else {
            self.scheduler.request(&added);
        }
    }

    fn decorated(&mut self, pos: ChunkPos, chunks: [Held; 9], changed: [bool; 9]) {
        let mut near = self.scheduler.decorated(pos, chunks);
        // What the decoration made for the start of a chunk it could not write: into the
        // one held here, and the writer puts it in its file.
        let made = self.source.generator.take_made();
        for &at in &made {
            if let Some(held) = self.scheduler.chunk_mut(at).filter(|held| !held.sealed)
                && let Some(mut structures) = held.saved.structures().cloned()
                && self.source.generator.write_made(at, &mut structures) > 0
            {
                held.saved.set_structures(structures);
            }
        }
        let Some(writer) = &self.writer else {
            return;
        };
        // Those the decoration changed, and its own, whose status says it has run: written
        // as one, so a kill leaves all of the decoration on disk or none of it.
        let index = |at: &ChunkPos| ((at.z - pos.z) * 3 + at.x - pos.x + 4) as usize;
        near.retain(|at| *at == pos || changed[index(at)]);
        let chunks = near.iter().filter_map(|&at| {
            let (held, _) = self.scheduler.chunk(at)?;
            let light = Arc::new(held.saved.light.clone());
            let chunk = LoadedChunk::stored(held.saved.clone(), light);
            Some(Arc::new(chunk.replacing()))
        });
        let time = self.source.time.load(Ordering::Relaxed);
        writer.save_together(chunks.collect(), time, None);
        if !made.is_empty() {
            writer.made(made);
        }
    }

    /// Reorders what is pending once the players have moved. With much of it pending this
    /// takes long, and is done less often: a twentieth of this thread's time at most.
    fn reorder(&mut self) {
        let start = Instant::now();
        if self.moved && start >= self.reorder_after {
            self.moved = false;
            self.scheduler.reorder();
            self.reorder_after = start + start.elapsed() * 20;
        }
    }

    fn pump(&mut self) {
        self.reorder();
        loop {
            for (pos, held) in self.scheduler.take_final() {
                self.deliver(pos, held);
            }
            if self.halted || self.stopping || self.idle == 0 {
                break;
            }
            let Some(job) = self.scheduler.next_job() else {
                break;
            };
            if self.jobs.send(Work::Job(job)).is_err() {
                log::error!("Chunks cannot be generated: the workers are gone");
                break;
            }
            self.idle -= 1;
        }
        self.scheduler.trim(KEPT);
    }

    /// What the scheduler holds is given only if no player can have had it: otherwise,
    /// and if nothing is to be written in it, the world is read again.
    fn deliver(&mut self, pos: ChunkPos, held: Held) {
        if held.stored || held.sealed {
            if self.jobs.send(Work::Load(pos)).is_err() {
                log::error!("Chunks cannot be loaded: the generation workers are gone");
            }
        } else {
            self.answer(pos, &Ok(Arc::new(self.source.stored(held.saved))));
        }
    }

    fn answer(&mut self, pos: ChunkPos, loading: &Loading) {
        for reply in self.asks.remove(&pos).into_iter().flatten() {
            let _ = reply.send(loading.clone());
        }
        if let Some(request) = self.wanted.remove(&pos)
            && let Some((arrived, owner)) = &self.arrived
            && arrived.send((pos, request, loading.clone())).is_ok()
        {
            owner.unpark();
        }
    }
}

/// How many marks and ticks a chunk has asked for: one more is a change to save.
fn asked_for(chunk: &SavedChunk) -> usize {
    chunk.post_processing().len() + chunk.block_ticks().len() + chunk.fluid_ticks().len()
}

struct Worker {
    noise: Arc<NoiseGenerator>,
    source: Arc<Source>,
    jobs: Arc<Mutex<mpsc::Receiver<Work>>>,
    events: mpsc::Sender<Event>,
    reader: Reader,
}

impl Worker {
    fn run(mut self) {
        loop {
            let job = self
                .jobs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv();
            #[cfg(test)]
            if matches!(job, Ok(Work::Job(_))) {
                self.source.jobs.fetch_add(1, Ordering::SeqCst);
            }
            let event = match job {
                Ok(Work::Job(Job::Obtain(pos))) => {
                    let (held, decorated) = self.obtain(pos);
                    Event::Obtained(pos, Box::new(held), decorated)
                }
                Ok(Work::Job(Job::Decorate(pos, chunks))) => self.decorate(pos, chunks),
                Ok(Work::Load(pos)) => Event::Loaded(pos, self.load(pos)),
                Err(mpsc::RecvError) => break,
            };
            if self.events.send(event).is_err() {
                break;
            }
        }
    }

    fn load(&mut self, pos: ChunkPos) -> Loading {
        let load = || self.source.load(&mut self.reader, pos);
        catch_unwind(AssertUnwindSafe(load)).unwrap_or_else(|_| Err("reading it failed".into()))
    }

    /// The chunk, and whether its features have been run. A job is always answered: a
    /// chunk whose making panics is a sealed one of air, for its neighbours.
    fn obtain(&mut self, pos: ChunkPos) -> (Held, bool) {
        let read = catch_unwind(AssertUnwindSafe(|| self.read_or_make(pos)));
        read.unwrap_or_else(|_| {
            log::error!(
                "Chunk [{}, {}] cannot be made: it is left out",
                pos.x,
                pos.z
            );
            let mut held = self.noise.blank(pos);
            held.sealed = true;
            (held, true)
        })
    }

    fn read_or_make(&mut self, pos: ChunkPos) -> (Held, bool) {
        #[cfg(test)]
        assert!(
            !self.source.panics.lock().unwrap().contains(&pos),
            "injected"
        );
        if let Ok(chunk) = self.load(pos) {
            if let Some(saved) = chunk.saved() {
                let (decorated, sealed) = unfinished::stage(saved);
                let mut held = Held::read(saved.clone());
                held.sealed = sealed;
                return (held, decorated);
            }
            if let Some(unfinished) = chunk.unfinished() {
                return (Held::generated(chunk.chunk.clone(), unfinished), false);
            }
        }
        // It cannot be read, and whoever asked for it is told so. Its neighbours are
        // decorated all the same: the terrain it would have stands in, and nothing of it
        // is written.
        let mut held = self.noise.held(pos);
        held.sealed = true;
        (held, true)
    }

    fn decorate(&self, pos: ChunkPos, mut chunks: Box<[Held; 9]>) -> Event {
        let before = chunks.each_ref().map(|held| {
            let chunk = held.saved.chunk().sections().to_vec();
            let asked = asked_for(&held.saved);
            // A start which is placed may find what its file is to keep.
            let structures = held.saved.structures().cloned();
            (chunk, asked, structures)
        });
        match catch_unwind(AssertUnwindSafe(|| self.noise.decorate(&mut chunks))) {
            Ok(Ok(())) => {}
            // The centre is decorated from then on.
            Ok(Err(error)) => log::warn!("{error}"),
            // Its centre is not decorated again while it is held. On disk it stays at
            // `terrain`: once trimmed, or at another start, it is tried again.
            Err(_) => log::error!(
                "The features of chunk [{}, {}] failed: it is left without them",
                pos.x,
                pos.z
            ),
        }
        let changed = std::array::from_fn(|i| {
            let (sections, marks, structures) = &before[i];
            let chunk = &chunks[i].saved;
            asked_for(chunk) != *marks
                || chunk.structures() != structures.as_ref()
                || !chunk
                    .chunk()
                    .sections()
                    .iter()
                    .zip(sections)
                    .all(|(new, old)| Arc::ptr_eq(new, old))
        });
        Event::Decorated(pos, chunks, changed)
    }
}

#[cfg(test)]
mod tests;
