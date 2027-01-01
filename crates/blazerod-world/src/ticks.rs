//! Scheduled ticks of blocks and of fluids (`LevelTicks`, `LevelChunkTicks`): kept chunk by chunk,
//! run in one order over all of them.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

use blazerod_data::Block;

use crate::ChunkPos;

/// The `TickPriority` values go from -3, run first, to 3.
pub const NORMAL_PRIORITY: i8 = 0;

/// `SavedTick`: a tick as chunk files hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavedTick<T = Block> {
    /// The block, or the fluid, it is for.
    pub kind: T,
    pub pos: [i32; 3],
    /// Game ticks until it is due, negative if overdue.
    pub delay: i32,
    pub priority: i8,
}

/// `ScheduledTick`. The order of the fields is `DRAIN_ORDER`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tick<T = Block> {
    /// The game time it is due at.
    at: i64,
    priority: i8,
    /// `subTickOrder`.
    order: i64,
    pub pos: [i32; 3],
    pub kind: T,
}

#[derive(Debug)]
struct ChunkTicks<T> {
    /// Those of the file, as saved, until [`LevelTicks::unpack`] (`pendingTicks`): their delay
    /// does not count down.
    pending: Option<Arc<[SavedTick<T>]>>,
    queue: BinaryHeap<Reverse<Tick<T>>>,
    /// One tick can be waiting for a position and a block.
    waiting: HashSet<([i32; 3], T)>,
    /// Taken out to run, but kept for the file: one for a position and a block.
    parked: HashMap<([i32; 3], T), Tick<T>>,
}

impl<T> Default for ChunkTicks<T>
where
    T: Ord,
{
    fn default() -> Self {
        Self {
            pending: None,
            queue: BinaryHeap::new(),
            waiting: HashSet::new(),
            parked: HashMap::new(),
        }
    }
}

/// What a tick can be for.
pub trait Ticking: Copy + Ord + Hash {}
impl<T: Copy + Ord + Hash> Ticking for T {}

impl<T: Ticking> ChunkTicks<T> {
    fn push(&mut self, tick: Tick<T>) {
        self.waiting.insert((tick.pos, tick.kind));
        self.queue.push(Reverse(tick));
    }

    fn head(&self, now: i64) -> Option<Tick<T>> {
        let &Reverse(head) = self.queue.peek()?;
        (head.at <= now).then_some(head)
    }

    fn pop(&mut self) {
        if let Some(Reverse(tick)) = self.queue.pop() {
            self.waiting.remove(&(tick.pos, tick.kind));
        }
    }
}

/// The ticks of the loaded chunks.
#[derive(Debug)]
pub struct LevelTicks<T = Block> {
    /// Only the chunks which have ticks.
    chunks: HashMap<ChunkPos, ChunkTicks<T>>,
    /// The game time.
    now: i64,
    next_order: i64,
}

impl<T: Ticking> Default for LevelTicks<T> {
    fn default() -> Self {
        Self {
            chunks: HashMap::new(),
            now: 0,
            next_order: 0,
        }
    }
}

impl<T: Ticking> LevelTicks<T> {
    pub fn set_time(&mut self, now: i64) {
        self.now = now;
    }

    /// The ticks of the file of a chunk which arrives. They wait for [`Self::unpack`].
    pub fn load(&mut self, at: ChunkPos, saved: Arc<[SavedTick<T>]>) {
        if saved.is_empty() {
            return;
        }
        let chunk = self.chunks.entry(at).or_default();
        let keys = saved.iter().map(|tick| (tick.pos, tick.kind));
        chunk.waiting.extend(keys);
        chunk.pending = Some(saved);
    }

    /// Starts the delays of the ticks of the files of the chunks which `starting`
    /// (`startTickingChunk`). They run before those scheduled since, in the order of the file, and
    /// all of them, the same one twice included.
    pub fn unpack(&mut self, starting: impl Fn(ChunkPos) -> bool) {
        for (&at, chunk) in &mut self.chunks {
            if chunk.pending.is_none() || !starting(at) {
                continue;
            }
            let saved = chunk.pending.take().unwrap_or_else(|| Arc::from([]));
            for (order, tick) in (-(saved.len() as i64)..).zip(saved.iter()) {
                chunk.push(Tick {
                    at: self.now.saturating_add(tick.delay.into()),
                    priority: tick.priority,
                    order,
                    pos: tick.pos,
                    kind: tick.kind,
                });
            }
        }
    }

    /// The ticks of a chunk, as its file is to hold them (`pack`).
    #[must_use]
    pub fn saved(&self, at: ChunkPos) -> Arc<[SavedTick<T>]> {
        let Some(chunk) = self.chunks.get(&at) else {
            return Arc::from([]);
        };
        // Untouched since it was read: the same list, at no cost.
        if let Some(pending) = &chunk.pending
            && chunk.queue.is_empty()
            && chunk.parked.is_empty()
        {
            return pending.clone();
        }
        let queued = chunk.queue.iter().map(|tick| &tick.0);
        let mut ticks: Vec<_> = queued.chain(chunk.parked.values()).collect();
        ticks.sort_unstable_by_key(|tick| (tick.order, tick.pos, tick.kind));
        let saved = |tick: &Tick<T>| SavedTick {
            kind: tick.kind,
            pos: tick.pos,
            delay: tick.at.wrapping_sub(self.now) as i32,
            priority: tick.priority,
        };
        let pending = chunk.pending.iter().flat_map(|list| list.iter().copied());
        pending.chain(ticks.into_iter().map(saved)).collect()
    }

    /// Forgets a chunk which leaves, giving what [`Self::saved`] would.
    pub fn unload(&mut self, at: ChunkPos) -> Arc<[SavedTick<T>]> {
        let saved = self.saved(at);
        self.chunks.remove(&at);
        saved
    }

    /// `scheduleTick` in the loaded chunk `at`, which holds `pos`. False if a tick is already
    /// waiting there for this kind: it stays as it is.
    pub fn schedule(
        &mut self,
        at: ChunkPos,
        pos: [i32; 3],
        kind: T,
        delay: i32,
        priority: i8,
    ) -> bool {
        let order = self.next_order;
        self.next_order += 1;
        let chunk = self.chunks.entry(at).or_default();
        if chunk.waiting.contains(&(pos, kind)) {
            return false;
        }
        chunk.push(Tick {
            at: self.now.saturating_add(delay.into()),
            priority,
            order,
            pos,
            kind,
        });
        true
    }

    /// `copyAreaFrom`: each tick waiting in the box from `low` to `high` is scheduled again
    /// `offset` further, at the same time and priority and in the same order among
    /// themselves, in the chunks which are `loaded`. A position which already waits for that
    /// kind keeps its tick. The chunks which got one are returned. Only the chunks of the box
    /// are looked at, which is to be in loaded ones.
    pub fn copy_area(
        &mut self,
        low: [i32; 3],
        high: [i32; 3],
        offset: [i32; 3],
        loaded: impl Fn(ChunkPos) -> bool,
    ) -> Vec<ChunkPos> {
        let found = self.area(low, high);
        self.paste(found, offset, loaded)
    }

    /// The ticks of the box from `low` to `high`, for [`Self::paste`], here or in the ticks
    /// of another dimension.
    #[must_use]
    pub fn area(&self, low: [i32; 3], high: [i32; 3]) -> Vec<Tick<T>> {
        let inside = |pos: [i32; 3]| {
            #[cfg(test)]
            tests::LOOKED.with(|looked| looked.set(looked.get() + 1));
            (0..3).all(|a| (low[a]..=high[a]).contains(&pos[a]))
        };
        let mut found = Vec::new();
        let of_the_box = (low[2] >> 4..=high[2] >> 4)
            .flat_map(|z| (low[0] >> 4..=high[0] >> 4).map(move |x| ChunkPos { x, z }));
        for chunk in of_the_box.filter_map(|at| self.chunks.get(&at)) {
            let queued = chunk.queue.iter().map(|tick| tick.0);
            found.extend(queued.filter(|tick| inside(tick.pos)));
            // Those of a file which have not started keep their delay whole.
            let pending = chunk.pending.iter().flat_map(|list| list.iter());
            let count = chunk.pending.as_ref().map_or(0, |list| list.len() as i64);
            for (order, tick) in (-count..).zip(pending) {
                if inside(tick.pos) {
                    found.push(Tick {
                        at: self.now.saturating_add(tick.delay.into()),
                        priority: tick.priority,
                        order,
                        pos: tick.pos,
                        kind: tick.kind,
                    });
                }
            }
        }
        found
    }

    /// `copyAreaFrom`: those of [`Self::area`] wait `offset` further, where a chunk is
    /// loaded. Gives the chunks which gained one.
    pub fn paste(
        &mut self,
        mut found: Vec<Tick<T>>,
        offset: [i32; 3],
        loaded: impl Fn(ChunkPos) -> bool,
    ) -> Vec<ChunkPos> {
        found.sort_unstable_by_key(|tick| (tick.order, tick.pos, tick.kind));
        let lowest = found.first().map_or(0, |tick| tick.order);
        let highest = found.last().map_or(0, |tick| tick.order);
        let mut changed = Vec::new();
        for mut tick in found {
            tick.pos = std::array::from_fn(|axis| tick.pos[axis].saturating_add(offset[axis]));
            tick.order = tick.order - lowest + highest + 1;
            let at = ChunkPos {
                x: tick.pos[0] >> 4,
                z: tick.pos[2] >> 4,
            };
            if !loaded(at) {
                continue;
            }
            let chunk = self.chunks.entry(at).or_default();
            if !chunk.waiting.contains(&(tick.pos, tick.kind)) {
                chunk.push(tick);
                if !changed.contains(&at) {
                    changed.push(at);
                }
            }
        }
        changed
    }

    /// `hasScheduledTick`: whether `kind` waits for a tick at `pos` in the chunk `at`.
    pub fn waits(&self, at: ChunkPos, pos: [i32; 3], kind: T) -> bool {
        let chunk = self.chunks.get(&at);
        chunk.is_some_and(|chunk| chunk.waiting.contains(&(pos, kind)))
    }

    /// Takes out at most `max` due ticks of the chunks which `ticking`, in the order to run them,
    /// each with its chunk. A chunk gives its ticks by due time, priority then age; among the
    /// chunks, only priority and age count (`INTRA_TICK_DRAIN_ORDER`), and on a tie the chunk
    /// being taken from goes on.
    pub fn take_due(
        &mut self,
        max: usize,
        ticking: impl Fn(ChunkPos) -> bool,
    ) -> Vec<(ChunkPos, Tick<T>)> {
        let now = self.now;
        let key = |at: ChunkPos, head: Tick<T>| Reverse((head.priority, head.order, at.x, at.z));
        let mut heads: BinaryHeap<_> = self
            .chunks
            .iter()
            .filter_map(|(&at, chunk)| {
                let head = chunk.head(now).filter(|_| ticking(at))?;
                Some(key(at, head))
            })
            .collect();
        let mut due = Vec::new();
        while due.len() < max
            && let Some(Reverse((_, _, x, z))) = heads.pop()
        {
            let at = ChunkPos { x, z };
            let Some(chunk) = self.chunks.get_mut(&at) else {
                continue;
            };
            while due.len() < max
                && let Some(tick) = chunk.head(now)
            {
                // Another chunk only takes over with a tick which is strictly before.
                let other = heads.peek().map(|&Reverse((p, order, ..))| (p, order));
                if other.is_some_and(|other| (tick.priority, tick.order) > other) {
                    heads.push(key(at, tick));
                    break;
                }
                chunk.pop();
                due.push((at, tick));
            }
        }
        due
    }

    /// Keeps for the file a tick which was taken out and nothing here runs.
    pub fn park(&mut self, at: ChunkPos, tick: Tick<T>) {
        let chunk = self.chunks.entry(at).or_default();
        chunk.parked.entry((tick.pos, tick.kind)).or_insert(tick);
    }
}

#[cfg(test)]
mod tests;
