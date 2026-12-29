//! Who holds the unfinished chunks, and in which order their features are run (#599).
//!
//! A decoration writes into the nine chunks around the one decorated, so the features of a
//! chunk are whole once itself and its eight neighbours are decorated: it is then *final*,
//! and no later decoration reads it. A sealed chunk, which keeps nothing of what they
//! write, is final at once. Only final chunks leave the [`Scheduler`].
//!
//! It is a state machine without threads or disk: workers take [`Job`]s from it and give
//! the results back. Two decorations whose centres are at most 2 apart may touch the same
//! chunk, and run in the order in which requests first needed them, whatever the number of
//! workers and whichever ends first, as long as no request is given up or hurried: one
//! which somebody waits at goes, with its decorations, before all that was asked.
//!
//! Nothing walks all that is pending: what can run, what is to be fetched and what is final
//! are queues, and a result or a request looks only at the 5 x 5 around it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use blazerod_world::ChunkPos;

/// What a worker has to do, then to give back. Every job must be answered, even one which
/// failed: its chunks, and all that waits for them, are held until it is.
#[derive(Debug)]
pub enum Job<C> {
    /// Read the chunk, or make its terrain: [`Scheduler::obtained`]. What was last
    /// committed for it must be read.
    Obtain(ChunkPos),
    /// Run the features of this chunk over the 3 x 3 around it, west to east then north to
    /// south: [`Scheduler::decorated`].
    Decorate(ChunkPos, Box<[C; 9]>),
}

#[derive(Debug)]
struct Slot<C> {
    /// `None` while a worker has it, and once it has left.
    chunk: Option<C>,
    /// A worker has it, or is fetching it.
    out: bool,
    decorated: bool,
    /// Its copy here is not the one which counts: what decorations write in it is lost.
    sealed: bool,
    /// When it was last given back, to drop the oldest first.
    used: u64,
}

impl<C> Default for Slot<C> {
    fn default() -> Self {
        Self {
            chunk: None,
            out: false,
            decorated: false,
            sealed: false,
            used: 0,
        }
    }
}

/// The kind of a chunk to fetch: decorations are served before requests.
const FOR_DECORATION: u8 = 0;
const FOR_REQUEST: u8 = 1;

/// The numbers of requests and decorations start here: those below are of the hurried.
const NORMAL: u64 = 1 << 62;

/// The unfinished chunks and what is left to do for those wanted.
#[derive(Debug)]
pub struct Scheduler<C> {
    chunks: HashMap<ChunkPos, Slot<C>>,
    /// The decorations to run or running, with their number.
    numbers: HashMap<ChunkPos, u64>,
    running: HashSet<ChunkPos>,
    /// The chunks wanted, with the number of their request.
    requests: HashMap<ChunkPos, u64>,
    /// The decorations which can run now, by number.
    ready: BTreeMap<u64, ChunkPos>,
    /// The chunks to fetch: by kind, number of what needs it, and place around that.
    fetch: BTreeMap<(u8, u64, u8), ChunkPos>,
    /// The wanted chunks which are final, by the number of their request.
    done: BTreeMap<u64, ChunkPos>,
    /// How many requests and pending decorations are within 1 of a chunk.
    needed: HashMap<ChunkPos, u32>,
    /// The slots nothing needs and no worker has, oldest first: those which hold their
    /// chunk, and those whose chunk has left.
    idle: [BTreeSet<(u64, i32, i32)>; 2],
    count: u64,
    /// The last number given to a hurried request or decoration.
    hurried: u64,
}

impl<C> Default for Scheduler<C> {
    fn default() -> Self {
        Self {
            chunks: HashMap::new(),
            numbers: HashMap::new(),
            running: HashSet::new(),
            requests: HashMap::new(),
            ready: BTreeMap::new(),
            fetch: BTreeMap::new(),
            done: BTreeMap::new(),
            needed: HashMap::new(),
            idle: Default::default(),
            count: NORMAL,
            hurried: 0,
        }
    }
}

/// `pos` and the chunks within `radius` of it, west to east then north to south.
fn around(pos: ChunkPos, radius: i32) -> impl Iterator<Item = ChunkPos> {
    (-radius..=radius).flat_map(move |z| {
        (-radius..=radius).map(move |x| ChunkPos {
            x: pos.x.wrapping_add(x),
            z: pos.z.wrapping_add(z),
        })
    })
}

impl<C> Scheduler<C> {
    fn next_number(&mut self) -> u64 {
        self.count += 1;
        self.count
    }

    /// Wants these chunks, the most urgent first. One may be final at once, which no job
    /// tells: [`Self::take_final`] is to be called after this too.
    pub fn request(&mut self, positions: &[ChunkPos]) {
        for &pos in positions {
            if self.requests.contains_key(&pos) {
                continue;
            }
            let number = self.next_number();
            self.requests.insert(pos, number);
            self.need(pos, true);
            if self.absent(pos) {
                self.fetch.insert((FOR_REQUEST, number, 0), pos);
            }
            for near in around(pos, 1) {
                let done = self.chunks.get(&near).is_some_and(|slot| slot.decorated);
                if !done && !self.numbers.contains_key(&near) {
                    self.add(near);
                }
            }
            self.check_done(pos);
        }
    }

    /// Wants `pos` before all that was asked, for whoever waits at it (a player who
    /// joins): the backlog of the others does not come first.
    pub fn hurry(&mut self, pos: ChunkPos) {
        self.request(&[pos]);
        // Gone already if it was final.
        if let Some(&old) = self.requests.get(&pos)
            && old >= NORMAL
        {
            self.hurried += 1;
            let new = self.hurried;
            self.requests.insert(pos, new);
            if self.fetch.remove(&(FOR_REQUEST, old, 0)).is_some() {
                self.fetch.insert((FOR_DECORATION, new, 0), pos);
            }
            if self.done.remove(&old).is_some() {
                self.done.insert(new, pos);
            }
        }
        for near in around(pos, 1) {
            self.renumber(near);
        }
    }

    /// Puts a pending decoration before those which are not hurried.
    fn renumber(&mut self, pos: ChunkPos) {
        let Some(&old) = self.numbers.get(&pos).filter(|&&old| old >= NORMAL) else {
            return;
        };
        self.hurried += 1;
        let new = self.hurried;
        self.numbers.insert(pos, new);
        self.ready.remove(&old);
        for rank in 0..=9 {
            if let Some(at) = self.fetch.remove(&(FOR_DECORATION, old, rank)) {
                self.fetch.insert((FOR_DECORATION, new, rank), at);
            }
        }
        for near in around(pos, 2) {
            self.refresh(near);
        }
    }

    /// A new decoration to run. Its number being the highest, it is in the way of no other.
    fn add(&mut self, pos: ChunkPos) {
        let number = self.next_number();
        self.numbers.insert(pos, number);
        self.need(pos, true);
        // Its own first: it may turn out to be decorated, and need no neighbour.
        for (rank, near) in (1..).zip(around(pos, 1)) {
            if self.absent(near) {
                let rank = if near == pos { 0 } else { rank };
                self.fetch.insert((FOR_DECORATION, number, rank), near);
            }
        }
        self.refresh(pos);
    }

    /// Queues `pos`, which has just left, for the pending decorations around it.
    fn fetch_again(&mut self, pos: ChunkPos) {
        for by in around(pos, 1) {
            if let Some(&number) = self.numbers.get(&by) {
                // As in `add`: its own first.
                let ranked = (1..).zip(around(by, 1)).find(|&(_, near)| near == pos);
                let rank = ranked.map_or(0, |(rank, _)| if by == pos { 0 } else { rank });
                self.fetch.insert((FOR_DECORATION, number, rank), pos);
                self.refresh(by);
            }
        }
    }

    /// Neither here nor with a worker.
    fn absent(&self, pos: ChunkPos) -> bool {
        let slot = self.chunks.get(&pos);
        slot.is_none_or(|slot| slot.chunk.is_none() && !slot.out)
    }

    /// Gives up a request, and the decorations not yet run which no other one needs. A job
    /// under way is finished and kept: which decorations are, and so the blocks of those
    /// asked for again, depends on how far the workers had got.
    pub fn cancel(&mut self, pos: ChunkPos) {
        if !self.unrequest(pos) {
            return;
        }
        for near in around(pos, 1) {
            let needed = around(near, 1).any(|by| self.requests.contains_key(&by));
            if !needed && !self.running.contains(&near) {
                self.forget(near);
            }
        }
    }

    /// Removes a request; whether there was one.
    fn unrequest(&mut self, pos: ChunkPos) -> bool {
        let Some(number) = self.requests.remove(&pos) else {
            return false;
        };
        self.done.remove(&number);
        self.fetch.remove(&(FOR_REQUEST, number, 0));
        self.fetch.remove(&(FOR_DECORATION, number, 0));
        self.need(pos, false);
        true
    }

    /// Removes a pending decoration, which may let others run.
    fn forget(&mut self, pos: ChunkPos) {
        let Some(number) = self.numbers.remove(&pos) else {
            return;
        };
        self.ready.remove(&number);
        for rank in 0..=9 {
            self.fetch.remove(&(FOR_DECORATION, number, rank));
        }
        self.need(pos, false);
        for near in around(pos, 2) {
            self.refresh(near);
        }
    }

    /// Puts the decoration of `pos`, if pending, in `ready` or takes it out.
    fn refresh(&mut self, pos: ChunkPos) {
        let Some(&number) = self.numbers.get(&pos) else {
            return;
        };
        let here = |pos| {
            let slot = self.chunks.get(&pos);
            slot.is_some_and(|slot| slot.chunk.is_some())
        };
        let ready = !self.running.contains(&pos)
            && around(pos, 1).all(here)
            && around(pos, 2).all(|near| self.numbers.get(&near).is_none_or(|&n| n >= number));
        if ready {
            self.ready.insert(number, pos);
        } else {
            self.ready.remove(&number);
        }
    }

    /// Puts the request of `pos`, if there is one, in `done` once its chunk is final.
    fn check_done(&mut self, pos: ChunkPos) {
        let Some(&number) = self.requests.get(&pos) else {
            return;
        };
        let decorated = |pos| {
            let slot = self.chunks.get(&pos);
            slot.is_some_and(|slot| slot.decorated)
        };
        let slot = self.chunks.get(&pos);
        let here = slot.is_some_and(|slot| slot.chunk.is_some());
        // A sealed one does not wait: nothing its neighbours write in it would be kept.
        let sealed = slot.is_some_and(|slot| slot.sealed && slot.decorated);
        if here && (sealed || around(pos, 1).all(decorated)) {
            self.done.insert(number, pos);
        }
    }

    /// Counts a request or decoration at `pos` in, or out.
    fn need(&mut self, pos: ChunkPos, more: bool) {
        for near in around(pos, 1) {
            self.unindex(near);
            let count = self.needed.entry(near).or_default();
            *count = if more { *count + 1 } else { *count - 1 };
            if *count == 0 {
                self.needed.remove(&near);
            }
            self.index(near);
        }
    }

    /// Takes a slot out of `idle`, before it changes.
    fn unindex(&mut self, pos: ChunkPos) {
        if let Some(slot) = self.chunks.get(&pos) {
            let kind = usize::from(slot.chunk.is_none());
            self.idle[kind].remove(&(slot.used, pos.x, pos.z));
        }
    }

    /// Puts it back if nothing needs it.
    fn index(&mut self, pos: ChunkPos) {
        if let Some(slot) = self.chunks.get(&pos)
            && !slot.out
            && !self.needed.contains_key(&pos)
        {
            let kind = usize::from(slot.chunk.is_none());
            self.idle[kind].insert((slot.used, pos.x, pos.z));
        }
    }

    fn change(&mut self, pos: ChunkPos, change: impl FnOnce(&mut Slot<C>)) {
        self.unindex(pos);
        change(self.chunks.entry(pos).or_default());
        self.index(pos);
    }

    /// The next thing to do, `None` if nothing can be before a job under way ends or a
    /// chunk is asked for.
    pub fn next_job(&mut self) -> Option<Job<C>> {
        // A decoration comes before a fetch, unless only the fetch is hurried.
        let ready = self.ready.first_key_value();
        let fetch = self.fetch.first_key_value();
        let fetch_first = fetch.is_some_and(|(&(_, number, _), _)| number < NORMAL)
            && !ready.is_some_and(|(&number, _)| number < NORMAL);
        if !fetch_first && let Some(job) = self.next_decoration() {
            return Some(job);
        }
        while let Some((_, pos)) = self.fetch.pop_first() {
            // Several may need it: the first has had it fetched.
            if self.absent(pos) {
                self.change(pos, |slot| slot.out = true);
                return Some(Job::Obtain(pos));
            }
        }
        self.next_decoration()
    }

    fn next_decoration(&mut self) -> Option<Job<C>> {
        let (_, pos) = self.ready.pop_first()?;
        self.running.insert(pos);
        let mut near = around(pos, 1);
        let chunks = std::array::from_fn(|_| {
            let at = near.next().expect("nine chunks");
            self.unindex(at);
            let slot = self.chunks.get_mut(&at).expect("ready");
            slot.out = true;
            slot.chunk.take().expect("ready")
        });
        Some(Job::Decorate(pos, Box::new(chunks)))
    }

    /// The answer to [`Job::Obtain`]. `decorated`: its features have been run. `sealed`:
    /// what decorations of its neighbours write in it is not to be kept.
    pub fn obtained(&mut self, pos: ChunkPos, chunk: C, decorated: bool, sealed: bool) {
        let used = self.next_number();
        self.change(pos, |slot| {
            slot.chunk = Some(chunk);
            slot.out = false;
            slot.used = used;
            slot.decorated |= decorated;
            slot.sealed |= sealed;
        });
        let decorated = self.chunks.get(&pos).is_some_and(|slot| slot.decorated);
        if decorated {
            self.forget(pos);
        }
        for near in around(pos, 1) {
            self.refresh(near);
            self.check_done(near);
        }
    }

    /// The answer to [`Job::Decorate`]: the chunks the decoration leaves to be committed,
    /// all of them but the sealed ones.
    pub fn decorated(&mut self, pos: ChunkPos, chunks: [C; 9]) -> Vec<ChunkPos> {
        let used = self.next_number();
        let mut changed = Vec::with_capacity(9);
        for (near, chunk) in around(pos, 1).zip(chunks) {
            let mut sealed = false;
            self.change(near, |slot| {
                slot.chunk = Some(chunk);
                slot.out = false;
                slot.used = used;
                slot.decorated |= near == pos;
                sealed = slot.sealed;
            });
            if !sealed {
                changed.push(near);
            }
        }
        self.running.remove(&pos);
        self.forget(pos);
        for near in around(pos, 1) {
            self.check_done(near);
        }
        changed
    }

    /// A chunk held here, to copy what is to be committed.
    pub fn chunk(&self, pos: ChunkPos) -> Option<(&C, bool)> {
        let slot = self.chunks.get(&pos)?;
        Some((slot.chunk.as_ref()?, slot.decorated))
    }

    /// Takes out the wanted chunks which are final, in the order they were asked.
    pub fn take_final(&mut self) -> Vec<(ChunkPos, C)> {
        let mut taken = Vec::new();
        while let Some((_, pos)) = self.done.pop_first() {
            self.unindex(pos);
            let slot = self.chunks.get_mut(&pos);
            let chunk = slot.and_then(|slot| {
                slot.sealed = true;
                slot.chunk.take()
            });
            self.index(pos);
            if let Some(chunk) = chunk {
                // With what only it needed, if it did not wait for its neighbours.
                self.cancel(pos);
                // A sealed one may leave before decorations which read it have run.
                self.fetch_again(pos);
                taken.push((pos, chunk));
            }
        }
        taken
    }

    /// Of the chunks nothing pending needs, drops the oldest down to `kept`, and remembers
    /// as many of those which have left. What a decoration changed must have been
    /// committed; plain terrain is made again alike.
    pub fn trim(&mut self, kept: usize) {
        for idle in &mut self.idle {
            while idle.len() > kept {
                let (_, x, z) = idle.pop_first().expect("more than kept");
                self.chunks.remove(&ChunkPos { x, z });
            }
        }
    }

    /// The chunks held.
    pub fn len(&self) -> usize {
        self.chunks.values().filter(|s| s.chunk.is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests;
