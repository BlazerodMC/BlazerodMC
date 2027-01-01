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
//! Among what can be done, the players take turns, and each turn takes what is nearest to
//! that player ([`Scheduler::reorder`]): one who flies cannot keep the others waiting. This
//! chooses between decorations which do not wait for each other, and between fetches, so
//! it changes no block. One which a nearer one waits for is as urgent as that one.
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

/// What a chunk is fetched for: the kind, the number of what needs it, and the place
/// around that.
type Fetch = (u8, u64, u8);

/// The numbers of requests and decorations start here: those below are of the hurried.
const NORMAL: u64 = 1 << 62;

/// How soon something is wanted: whose turn it waits for, the nearest player, and its
/// distance to that player. The hurried wait for no turn: their player is 0.
type Priority = (u32, u32);

const HURRIED: Priority = (0, 0);

/// A request or a decoration to come.
#[derive(Debug, Clone, Copy)]
struct Pending {
    /// Its place among all: of two which touch a chunk, the lower one goes first.
    number: u64,
    priority: Priority,
}

/// The unfinished chunks and what is left to do for those wanted.
#[derive(Debug)]
pub struct Scheduler<C> {
    chunks: HashMap<ChunkPos, Slot<C>>,
    /// The decorations to run or running.
    decorations: HashMap<ChunkPos, Pending>,
    running: HashSet<ChunkPos>,
    /// The chunks wanted.
    requests: HashMap<ChunkPos, Pending>,
    /// Where the players are.
    centers: Vec<ChunkPos>,
    /// The player whose turn it is.
    turn: u32,
    /// The decorations which can run now, by priority then number.
    ready: BTreeMap<(Priority, u64), ChunkPos>,
    /// The chunks to fetch: by priority of what needs it, then as [`Fetch`].
    fetch: BTreeMap<(Priority, Fetch), ChunkPos>,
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
            decorations: HashMap::new(),
            running: HashSet::new(),
            requests: HashMap::new(),
            centers: Vec::new(),
            turn: 1,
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

/// The priority of what was numbered `number` at `pos`.
fn priority(centers: &[ChunkPos], pos: ChunkPos, number: u64) -> Priority {
    if number < NORMAL {
        return HURRIED;
    }
    let distances = (1..).zip(centers).map(|(player, center)| {
        let x = center.x.abs_diff(pos.x);
        (x.max(center.z.abs_diff(pos.z)), player)
    });
    let (distance, player) = distances.min().unwrap_or((0, 1));
    (player, distance)
}

/// Where a priority stands when it is the turn of `turn`: the hurried, then that player
/// and those after it, then those before.
fn standing((player, distance): Priority, turn: u32) -> (bool, bool, u32, u32) {
    (player != 0, player < turn, player, distance)
}

/// The key of `queue` which comes first at this turn.
fn first<K: Copy + Default + Ord>(
    queue: &BTreeMap<(Priority, K), ChunkPos>,
    turn: u32,
) -> Option<(Priority, K)> {
    let (&first, _) = queue.first_key_value()?;
    if first.0 == HURRIED {
        return Some(first);
    }
    let mut from_turn = queue.range(((turn, 0), K::default())..);
    Some(from_turn.next().map_or(first, |(&key, _)| key))
}

impl<C> Scheduler<C> {
    fn next_number(&mut self) -> u64 {
        self.count += 1;
        self.count
    }

    /// The players are now around these chunks. What is asked from now on is ordered by
    /// them; what was asked before is at the next [`Self::reorder`].
    pub fn set_centers(&mut self, centers: &[ChunkPos]) {
        centers.clone_into(&mut self.centers);
    }

    /// Puts all that is pending in the order of the players of now, the nearest first. It
    /// looks at every one, for some milliseconds with thousands of them.
    pub fn reorder(&mut self) {
        let centers = &self.centers;
        for (&pos, pending) in self.decorations.iter_mut().chain(&mut self.requests) {
            pending.priority = priority(centers, pos, pending.number);
        }
        let waited = self.decorations.keys().copied().collect();
        self.spread(waited);
        let all = self.decorations.values().chain(self.requests.values());
        let priorities: HashMap<u64, Priority> = all.map(|p| (p.number, p.priority)).collect();
        self.ready = std::mem::take(&mut self.ready)
            .into_iter()
            .map(|((_, number), pos)| ((priorities[&number], number), pos))
            .collect();
        self.fetch = std::mem::take(&mut self.fetch)
            .into_iter()
            .map(|((_, what), pos)| ((priorities[&what.1], what), pos))
            .collect();
    }

    /// Gives to what each of these decorations waits for its priority if nearer, and so
    /// on. Returns those whose priority it raised, with the one they had.
    fn spread(&mut self, mut from: Vec<ChunkPos>) -> Vec<(ChunkPos, Priority)> {
        let mut raised = Vec::new();
        while let Some(pos) = from.pop() {
            let Some(&by) = self.decorations.get(&pos) else {
                continue;
            };
            for near in around(pos, 2) {
                if let Some(first) = self.decorations.get_mut(&near)
                    && first.number < by.number
                    && first.priority.1 > by.priority.1
                {
                    raised.push((near, first.priority));
                    first.priority = by.priority;
                    from.push(near);
                }
            }
        }
        raised
    }

    /// Moves what is queued for the decoration of `pos` from its `old` priority.
    fn requeue(&mut self, pos: ChunkPos, old: Priority) {
        let Some(&Pending { number, priority }) = self.decorations.get(&pos) else {
            return;
        };
        if let Some(at) = self.ready.remove(&(old, number)) {
            self.ready.insert((priority, number), at);
        }
        for rank in 0..=9 {
            let what = (FOR_DECORATION, number, rank);
            if let Some(at) = self.fetch.remove(&(old, what)) {
                self.fetch.insert((priority, what), at);
            }
        }
    }

    /// Wants these chunks, the most urgent first. One may be final at once, which no job
    /// tells: [`Self::take_final`] is to be called after this too.
    pub fn request(&mut self, positions: &[ChunkPos]) {
        for &pos in positions {
            if self.requests.contains_key(&pos) {
                continue;
            }
            let number = self.next_number();
            let priority = priority(&self.centers, pos, number);
            self.requests.insert(pos, Pending { number, priority });
            self.need(pos, true);
            if self.absent(pos) {
                self.fetch.insert((priority, (FOR_REQUEST, number, 0)), pos);
            }
            for near in around(pos, 1) {
                let done = self.chunks.get(&near).is_some_and(|slot| slot.decorated);
                if !done && !self.decorations.contains_key(&near) {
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
            && old.number >= NORMAL
        {
            self.hurried += 1;
            let new = Pending {
                number: self.hurried,
                priority: HURRIED,
            };
            self.requests.insert(pos, new);
            let queued = (old.priority, (FOR_REQUEST, old.number, 0));
            if self.fetch.remove(&queued).is_some() {
                let what = (FOR_DECORATION, new.number, 0);
                self.fetch.insert((HURRIED, what), pos);
            }
            if self.done.remove(&old.number).is_some() {
                self.done.insert(new.number, pos);
            }
        }
        for near in around(pos, 1) {
            self.renumber(near);
        }
    }

    /// Puts a pending decoration before those which are not hurried.
    fn renumber(&mut self, pos: ChunkPos) {
        let pending = self.decorations.get(&pos);
        let Some(&old) = pending.filter(|old| old.number >= NORMAL) else {
            return;
        };
        self.hurried += 1;
        let new = Pending {
            number: self.hurried,
            priority: HURRIED,
        };
        self.decorations.insert(pos, new);
        self.ready.remove(&(old.priority, old.number));
        for rank in 0..=9 {
            let queued = (old.priority, (FOR_DECORATION, old.number, rank));
            if let Some(at) = self.fetch.remove(&queued) {
                let what = (FOR_DECORATION, new.number, rank);
                self.fetch.insert((HURRIED, what), at);
            }
        }
        for near in around(pos, 2) {
            self.refresh(near);
        }
    }

    /// A new decoration to run. Its number being the highest, it is in the way of no other.
    fn add(&mut self, pos: ChunkPos) {
        let number = self.next_number();
        let priority = priority(&self.centers, pos, number);
        self.decorations.insert(pos, Pending { number, priority });
        self.need(pos, true);
        // Its own first: it may turn out to be decorated, and need no neighbour.
        for (rank, near) in (1..).zip(around(pos, 1)) {
            if self.absent(near) {
                let rank = if near == pos { 0 } else { rank };
                let what = (FOR_DECORATION, number, rank);
                self.fetch.insert((priority, what), near);
            }
        }
        self.refresh(pos);
        // It may wait for farther ones.
        for (at, old) in self.spread(vec![pos]) {
            self.requeue(at, old);
        }
    }

    /// Queues `pos`, which has just left, for the pending decorations around it.
    fn fetch_again(&mut self, pos: ChunkPos) {
        for by in around(pos, 1) {
            if let Some(&Pending { number, priority }) = self.decorations.get(&by) {
                // As in `add`: its own first.
                let ranked = (1..).zip(around(by, 1)).find(|&(_, near)| near == pos);
                let rank = ranked.map_or(0, |(rank, _)| if by == pos { 0 } else { rank });
                let what = (FOR_DECORATION, number, rank);
                self.fetch.insert((priority, what), pos);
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
        let Some(Pending { number, priority }) = self.requests.remove(&pos) else {
            return false;
        };
        self.done.remove(&number);
        self.fetch.remove(&(priority, (FOR_REQUEST, number, 0)));
        self.fetch.remove(&(priority, (FOR_DECORATION, number, 0)));
        self.need(pos, false);
        true
    }

    /// Removes a pending decoration, which may let others run.
    fn forget(&mut self, pos: ChunkPos) {
        let Some(Pending { number, priority }) = self.decorations.remove(&pos) else {
            return;
        };
        self.ready.remove(&(priority, number));
        for rank in 0..=9 {
            self.fetch
                .remove(&(priority, (FOR_DECORATION, number, rank)));
        }
        self.need(pos, false);
        for near in around(pos, 2) {
            self.refresh(near);
        }
    }

    /// Puts the decoration of `pos`, if pending, in `ready` or takes it out.
    fn refresh(&mut self, pos: ChunkPos) {
        let Some(&Pending { number, priority }) = self.decorations.get(&pos) else {
            return;
        };
        let here = |pos| {
            let slot = self.chunks.get(&pos);
            slot.is_some_and(|slot| slot.chunk.is_some())
        };
        let ready = !self.running.contains(&pos)
            && around(pos, 1).all(here)
            && around(pos, 2).all(|near| {
                let other = self.decorations.get(&near);
                other.is_none_or(|other| other.number >= number)
            });
        if ready {
            self.ready.insert((priority, number), pos);
        } else {
            self.ready.remove(&(priority, number));
        }
    }

    /// Puts the request of `pos`, if there is one, in `done` once its chunk is final.
    fn check_done(&mut self, pos: ChunkPos) {
        let Some(&Pending { number, .. }) = self.requests.get(&pos) else {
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
        loop {
            let ready = first(&self.ready, self.turn);
            let fetch = first(&self.fetch, self.turn);
            // A decoration comes before a fetch, unless the fetch is more urgent.
            let fetch = fetch.filter(|&(fetch, _)| {
                let at = |priority| standing(priority, self.turn);
                ready.is_none_or(|(ready, _)| at(fetch) < at(ready))
            });
            let player = fetch.map(|(priority, _)| priority.0);
            let player = player.or(ready.map(|(priority, _)| priority.0))?;
            if let Some(key) = fetch {
                let pos = self.fetch.remove(&key).expect("first");
                // Several may need it: the first has had it fetched.
                if !self.absent(pos) {
                    continue;
                }
                self.change(pos, |slot| slot.out = true);
                self.pass(player);
                return Some(Job::Obtain(pos));
            }
            let pos = self.ready.remove(&ready?).expect("first");
            self.pass(player);
            return Some(self.decoration(pos));
        }
    }

    /// The turn goes to the player after `player`. The hurried take no turn.
    fn pass(&mut self, player: u32) {
        if player > 0 {
            self.turn = player + 1;
        }
    }

    fn decoration(&mut self, pos: ChunkPos) -> Job<C> {
        self.running.insert(pos);
        let mut near = around(pos, 1);
        let chunks = std::array::from_fn(|_| {
            let at = near.next().expect("nine chunks");
            self.unindex(at);
            let slot = self.chunks.get_mut(&at).expect("ready");
            slot.out = true;
            slot.chunk.take().expect("ready")
        });
        Job::Decorate(pos, Box::new(chunks))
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

    /// A chunk held here, to write in it what decorations have made for it.
    pub fn chunk_mut(&mut self, pos: ChunkPos) -> Option<&mut C> {
        self.chunks.get_mut(&pos)?.chunk.as_mut()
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
