//! A player's view and sending their chunks in batches (`ChunkMap.updateChunkTracking`,
//! `server/network/PlayerChunkSender`).
//!
//! Without networking: each method returns what the caller must send.

use std::collections::HashSet;
use std::sync::Arc;

use blazerod_world::ChunkPos;

use crate::chunk_view::{ChunkView, player_view_distance};
use crate::loaded_chunks::{LoadedChunk, LoadedChunks};

/// `MIN_CHUNKS_PER_TICK` and `MAX_CHUNKS_PER_TICK`.
const MIN_RATE: f32 = 0.01;
const MAX_RATE: f32 = 64.0;
/// `MAX_UNACKNOWLEDGED_BATCHES`, applied after the first acknowledgment; 1 before.
const MAX_UNACKNOWLEDGED: u32 = 10;

/// What a view change requires sending, in this order. The chunks that entered the view go out with
/// the following batches.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ViewChange {
    /// `set_chunk_cache_center`.
    pub center: Option<ChunkPos>,
    /// One `forget_level_chunk` each.
    pub forget: Vec<ChunkPos>,
}

/// The state of a connection: its view and the chunks still to be sent to it.
#[derive(Debug)]
pub struct PlayerChunks {
    view: Option<ChunkView>,
    /// The chunks of the view not yet sent.
    pending: HashSet<ChunkPos>,
    /// Chunks per tick, requested by the client.
    rate: f32,
    quota: f32,
    unacknowledged: u32,
    max_unacknowledged: u32,
}

impl Default for PlayerChunks {
    fn default() -> Self {
        Self {
            view: None,
            pending: HashSet::new(),
            rate: 9.0,
            quota: 0.0,
            unacknowledged: 0,
            max_unacknowledged: 1,
        }
    }
}

impl PlayerChunks {
    /// `ChunkMap.updateChunkTracking`: follows the player at `center`, who requests the distance
    /// `requested` on a server at `view_distance`. Without a change, does nothing. Vanilla sends no
    /// forget to a dead player (`alive` false).
    pub fn track(
        &mut self,
        center: ChunkPos,
        requested: i32,
        view_distance: i32,
        alive: bool,
    ) -> ViewChange {
        let distance = player_view_distance(requested, view_distance);
        let next = ChunkView { center, distance };
        ViewChange {
            center: (self.view.map(|view| view.center) != Some(center)).then_some(center),
            forget: self.apply(Some(next), alive),
        }
    }

    /// `ChunkMap.isChunkTracked`: in the view and already sent.
    #[must_use]
    pub fn is_tracked(&self, pos: ChunkPos) -> bool {
        self.view.is_some_and(|view| view.contains(pos)) && !self.pending.contains(&pos)
    }

    /// Tracked, with a neighbor that is not.
    #[must_use]
    pub fn is_on_border(&self, pos: ChunkPos) -> bool {
        let tracked = |x, z| {
            self.is_tracked(ChunkPos {
                x: pos.x.saturating_add(x),
                z: pos.z.saturating_add(z),
            })
        };
        tracked(0, 0) && (-1..=1).any(|x| (-1..=1).any(|z| !tracked(x, z)))
    }

    /// The player leaves the world (disconnect, death then respawn, dimension): their view is
    /// released. Vanilla then sends no forget, the entity already being removed. The rate and the
    /// expected acknowledgments remain, for the same connection.
    pub fn leave(&mut self) {
        self.apply(None, false);
    }

    fn apply(&mut self, next: Option<ChunkView>, alive: bool) -> Vec<ChunkPos> {
        let mut forget = Vec::new();
        ChunkView::difference(self.view, next, |pos, enters| {
            if enters {
                self.pending.insert(pos);
            } else if !self.pending.remove(&pos) && alive {
                // A chunk never sent does not need to be forgotten (`dropChunk`).
                forget.push(pos);
            }
        });
        self.view = next;
        forget
    }

    /// `sendNextChunks`, to be called once per tick: the batch to send, from closest to `center` to
    /// farthest, at equal distance by `x` then `z` (`docs/ARCHITECTURE.md`). A chunk not yet
    /// sendable ([`LoadedChunks::sendable`]) waits without holding back the others. If not empty, it is sent between
    /// `chunk_batch_start` and `chunk_batch_finished`.
    pub fn next_batch(&mut self, center: ChunkPos, chunks: &LoadedChunks) -> Vec<Arc<LoadedChunk>> {
        if self.unacknowledged >= self.max_unacknowledged {
            return Vec::new();
        }
        self.quota = (self.quota + self.rate).min(self.rate.max(1.0));
        if self.quota < 1.0 || self.pending.is_empty() {
            return Vec::new();
        }
        let size = self.quota.floor() as usize;
        // Distance (`ChunkPos.distanceSquared`, as `int`) then position.
        let key = |pos: &ChunkPos| {
            let (x, z) = (pos.x.wrapping_sub(center.x), pos.z.wrapping_sub(center.z));
            let distance = x.wrapping_mul(x).wrapping_add(z.wrapping_mul(z));
            (distance, pos.x, pos.z)
        };
        let ready = |pos: &ChunkPos| chunks.sendable(*pos).is_some();
        let mut nearest: Vec<ChunkPos> = self.pending.iter().copied().filter(ready).collect();
        if nearest.len() > size {
            nearest.select_nth_unstable_by_key(size, key);
            nearest.truncate(size);
        }
        nearest.sort_unstable_by_key(key);
        let batch: Vec<_> = nearest
            .iter()
            .filter_map(|&pos| chunks.get(pos).cloned())
            .collect();
        for loaded in &batch {
            self.pending.remove(&loaded.chunk.pos());
        }
        if !batch.is_empty() {
            self.unacknowledged += 1;
            self.quota -= batch.len() as f32;
        }
        batch
    }

    /// `onChunkBatchReceivedByClient`: an acknowledgment, with the rate the client requests.
    pub fn batch_received(&mut self, chunks_per_tick: f32) {
        self.unacknowledged = self.unacknowledged.saturating_sub(1);
        self.rate = if chunks_per_tick.is_nan() {
            MIN_RATE
        } else {
            chunks_per_tick.clamp(MIN_RATE, MAX_RATE)
        };
        if self.unacknowledged == 0 {
            self.quota = 1.0;
        }
        self.max_unacknowledged = MAX_UNACKNOWLEDGED;
    }
}
