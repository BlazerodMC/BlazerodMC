//! The state of the light thread, with no thread or network: which chunks to request, when to light
//! them and when the tick can take them and then send them (`ChunkPyramid`,
//! `ChunkMap.prepareTickingChunk`).
//!
//! The tick wants chunks ([`LightStore::want`]); the state also requests their eight neighbors
//! (`INITIALIZE_LIGHT`). A wanted chunk is **lit** when its eight neighbors have arrived (read back
//! with its light, it is only announced then), and **sendable** when they are wanted and lit.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use blazerod_data::BlockState;

use super::shared::Shared;
use super::{
    ChunkLight, LightArea, LightEngine, SectionLight, SkySources, has_different_light_properties,
};
use crate::{ChunkPos, chunk::Chunk};

/// The light sections of a chunk whose sky and block levels changed: bit `i` is entry `i` of
/// [`ChunkLight`] (no dimension has more than 256).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ChangedSections {
    pub sky: [u8; 32],
    pub block: [u8; 32],
}

/// The blocks and sections whose light is to be updated, as `LevelChunk.setBlockState` reports
/// them to the engine.
#[derive(Debug, Default)]
struct Reported {
    blocks: Vec<[i32; 3]>,
    sections: BTreeSet<[i32; 3]>,
}

/// What answers a request.
#[derive(Debug)]
pub enum Arrival {
    /// Without correct light: generated, or read back without `isLightOn`.
    New(Chunk),
    /// Read back with its light.
    Saved(Chunk, ChunkLight),
    /// Unreadable: it counts as arrived and empty, a wall without light.
    Unreadable,
}

/// A wanted, lit chunk whose light or state has changed: [`LightStore::light`] gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Update {
    pub pos: ChunkPos,
    /// Its eight neighbors are wanted and lit.
    pub sendable: bool,
}

#[derive(Debug)]
struct Column {
    chunk: Chunk,
    light: ChunkLight,
    sources: SkySources,
    /// Its light is computed, or read back, and no neighbor has left since.
    lit: bool,
    /// What the last [`Update`] said about `sendable`, if there has been one since it became
    /// wanted.
    sent: Option<bool>,
}

#[derive(Debug)]
enum Slot {
    Requested,
    Wall,
    Here(Box<Column>),
}

/// The chunks whose light is held: the wanted ones and their neighbors.
#[derive(Debug, Default)]
pub struct LightStore {
    slots: HashMap<ChunkPos, Slot>,
    /// Per chunk, how many wanted chunks are at most 1 away: present in `slots` as long as there
    /// are any.
    needed: HashMap<ChunkPos, u8>,
    wanted: HashSet<ChunkPos>,
    centers: Vec<ChunkPos>,
    /// Since the last retrieval, per chunk: to abandon, to load, or one then the other.
    requests: HashMap<ChunkPos, (bool, bool)>,
    /// The chunks ready to be lit or reported again, the closest to a center first.
    waiting: BTreeSet<(u32, i32, i32)>,
    updates: Vec<Update>,
    engine: LightEngine,
    shared: Shared,
    /// A dimension without a sky has block light alone.
    skyless: bool,
}

/// The chunks at most `radius` from `pos`, itself included.
fn around(pos: ChunkPos, radius: i32) -> impl Iterator<Item = ChunkPos> {
    (-radius..=radius).flat_map(move |dz| {
        (-radius..=radius).map(move |dx| ChunkPos {
            x: pos.x.saturating_add(dx),
            z: pos.z.saturating_add(dz),
        })
    })
}

impl LightStore {
    /// The store of a dimension without a sky (`has_skylight`): no sky light is computed
    /// nor changed.
    #[must_use]
    pub fn without_sky() -> Self {
        Self {
            skyless: true,
            ..Self::default()
        }
    }

    /// The layers of light of the dimension, `true` the sky's.
    fn layers(&self) -> &'static [bool] {
        if self.skyless {
            &[false]
        } else {
            &[false, true]
        }
    }

    /// The chunks around which to start: those of the players and of the entries.
    pub fn set_centers(&mut self, centers: Vec<ChunkPos>) {
        if centers != self.centers {
            self.centers = centers;
            let waiting = std::mem::take(&mut self.waiting);
            for (_, x, z) in waiting {
                self.queue(ChunkPos { x, z });
            }
        }
    }

    /// The distance to the closest center, then the position.
    fn key(&self, pos: ChunkPos) -> (u32, i32, i32) {
        let distance = self.centers.iter().map(|center| {
            let x = center.x.abs_diff(pos.x);
            x.max(center.z.abs_diff(pos.z))
        });
        (distance.min().unwrap_or(u32::MAX), pos.x, pos.z)
    }

    /// Puts `pos` in the queue if it is wanted and its neighbors have arrived: otherwise the
    /// missing arrival will put it back.
    fn queue(&mut self, pos: ChunkPos) {
        if self.wanted.contains(&pos) && self.surrounded(pos) {
            self.waiting.insert(self.key(pos));
        }
    }

    /// `pos` and its eight neighbors have arrived.
    fn surrounded(&self, pos: ChunkPos) -> bool {
        around(pos, 1).all(|near| matches!(self.slots.get(&near), Some(Slot::Here(_) | Slot::Wall)))
    }

    /// The tick wants `pos`, or releases it.
    pub fn want(&mut self, pos: ChunkPos, wanted: bool) {
        if wanted {
            if !self.wanted.insert(pos) {
                return;
            }
            for near in around(pos, 1) {
                let count = self.needed.entry(near).or_insert(0);
                *count += 1;
                if *count == 1 {
                    self.slots.insert(near, Slot::Requested);
                    self.requests.entry(near).or_default().1 = true;
                }
            }
            self.queue(pos);
        } else if self.wanted.remove(&pos) {
            if let Some(Slot::Here(column)) = self.slots.get_mut(&pos) {
                column.sent = None;
            }
            for near in around(pos, 1) {
                if let Some(count) = self.needed.get_mut(&near) {
                    *count -= 1;
                    if *count == 0 {
                        self.needed.remove(&near);
                        self.leave(near);
                    }
                }
            }
            for near in around(pos, 1) {
                self.publish(near, false);
            }
        }
    }

    fn leave(&mut self, pos: ChunkPos) {
        let slot = self.slots.remove(&pos);
        match self.requests.get_mut(&pos) {
            // Requested since the last retrieval: nothing to cancel. Not a wall asked again.
            Some((false, true)) if matches!(slot, Some(Slot::Requested)) => {
                self.requests.remove(&pos);
            }
            _ => {
                self.requests.insert(pos, (true, false));
            }
        }
        if !matches!(slot, Some(Slot::Here(_) | Slot::Wall)) {
            return;
        }
        self.disturb(pos);
        let mut columns = self.take(pos);
        for &sky in self.layers() {
            self.engine.remove(&mut area(&mut columns, sky), &[pos]);
        }
        self.put_back(columns);
    }

    /// The neighbors of `pos` are to be lit again.
    fn disturb(&mut self, pos: ChunkPos) {
        for near in around(pos, 1) {
            if let Some(Slot::Here(column)) = self.slots.get_mut(&near) {
                column.lit = false;
            }
        }
    }

    /// Requests again the unreadable chunks at most 1 from `pos`.
    pub fn retry(&mut self, pos: ChunkPos) {
        for near in around(pos, 1) {
            if matches!(self.slots.get(&near), Some(Slot::Wall)) {
                self.requests.entry(near).or_default().1 = true;
            }
        }
    }

    /// The chunks to load (true) or to abandon since the last call, the closest to a center first:
    /// a neighbor goes before any chunk farther than it. A chunk released then requested again is
    /// abandoned before being requested.
    pub fn take_requests(&mut self) -> Vec<(ChunkPos, bool)> {
        let requests = std::mem::take(&mut self.requests);
        let mut requests: Vec<_> = requests.into_iter().collect();
        requests.sort_by_cached_key(|&(pos, _)| self.key(pos));
        let each = |(pos, (dropped, asked)): (ChunkPos, (bool, bool))| {
            let dropped = dropped.then_some((pos, false));
            dropped.into_iter().chain(asked.then_some((pos, true)))
        };
        requests.into_iter().flat_map(each).collect()
    }

    /// The answer to a request, ignored if the chunk is not expected. The store does not number
    /// requests: the late answer to a request that was abandoned then made again would be taken for
    /// the new one, with content possibly older than what was saved in the meantime. The caller
    /// must discard it (`chunks::Loader::arrived`).
    pub fn arrive(&mut self, pos: ChunkPos, arrival: Arrival) {
        let wall = match self.slots.get(&pos) {
            Some(Slot::Requested) => false,
            Some(Slot::Wall) => true,
            _ => return,
        };
        let (chunk, light) = match arrival {
            Arrival::New(chunk) => (chunk, None),
            Arrival::Saved(chunk, light) => (chunk, Some(light)),
            Arrival::Unreadable => {
                self.slots.insert(pos, Slot::Wall);
                for near in around(pos, 1) {
                    self.queue(near);
                    self.publish(near, false);
                }
                return;
            }
        };
        let saved = light.is_some();
        let sections = chunk.sections().len();
        let column = Column {
            sources: SkySources::new(&chunk),
            light: light.unwrap_or_else(|| ChunkLight::absent(sections)),
            chunk,
            lit: saved,
            sent: None,
        };
        self.slots.insert(pos, Slot::Here(Box::new(column)));
        // Its neighbors were computed with a wall in its place.
        if wall {
            self.disturb(pos);
        }
        let mut columns = self.take(pos);
        for &sky in self.layers() {
            let mut area = area(&mut columns, sky);
            if saved {
                self.engine.load(&mut area, &[pos]);
            } else {
                self.engine.initialize(&mut area, &[pos]);
            }
        }
        self.put_back(columns);
        // The engine keeps as arrays what it reads back, like vanilla. Those at 0 become a bit
        // again: the client sees the same thing.
        if saved && let Some(Slot::Here(column)) = self.slots.get_mut(&pos) {
            let light = &mut column.light;
            for section in light.sky.iter_mut().chain(&mut light.block) {
                if matches!(section, SectionLight::Data(data) if **data == [0; 2048]) {
                    *section = SectionLight::Uniform(0);
                }
            }
            self.shared.share(light);
        }
        for near in around(pos, 1) {
            self.queue(near);
        }
        self.announce(pos, false);
    }

    /// Writes these blocks, in order, into the held chunks, then updates their light and that of
    /// their neighbors. A block of a chunk that is not held is ignored: whoever brings the chunk
    /// brings it written. What it returns are the chunks whose light changed.
    pub fn change(
        &mut self,
        writes: &[([i32; 3], BlockState)],
    ) -> HashMap<ChunkPos, ChangedSections> {
        let mut reported: BTreeMap<(i32, i32), Reported> = BTreeMap::new();
        for &([x, y, z], state) in writes {
            let pos = ChunkPos {
                x: x >> 4,
                z: z >> 4,
            };
            let Some(Slot::Here(column)) = self.slots.get_mut(&pos) else {
                continue;
            };
            let empty = |chunk: &Chunk| {
                let section = usize::try_from((y - chunk.min_y()) >> 4).ok()?;
                let section = chunk.sections().get(section)?;
                Some(section.counts().non_empty == 0)
            };
            let was_empty = empty(&column.chunk);
            let Some(old) = column.chunk.set_block(x, y, z, state) else {
                continue;
            };
            let emptiness = was_empty != empty(&column.chunk);
            let light = has_different_light_properties(old, state);
            if !emptiness && !light {
                continue;
            }
            let reported = reported.entry((pos.x, pos.z)).or_default();
            if emptiness {
                reported.sections.insert([pos.x, y >> 4, pos.z]);
            }
            if light {
                column.sources.update(&column.chunk, x & 15, y, z & 15);
                reported.blocks.push([x, y, z]);
            }
        }
        let mut changed: HashMap<ChunkPos, ChangedSections> = HashMap::new();
        while let Some((first, mut together)) = reported.pop_first() {
            // The changes whose light can meet, at most two chunks apart, are computed at once.
            let mut chunks = vec![first];
            let mut next = 0;
            while let Some(&(x, z)) = chunks.get(next) {
                next += 1;
                let near: Vec<(i32, i32)> = reported
                    .keys()
                    .filter(|&&(a, b)| a.abs_diff(x) <= 2 && b.abs_diff(z) <= 2)
                    .copied()
                    .collect();
                for key in near {
                    if let Some(more) = reported.remove(&key) {
                        together.blocks.extend(more.blocks);
                        together.sections.extend(more.sections);
                        chunks.push(key);
                    }
                }
            }
            let mut columns = Vec::new();
            for (x, z) in chunks {
                // Those already taken for another are no longer there to be taken.
                columns.append(&mut self.take(ChunkPos { x, z }));
            }
            let sections: Vec<[i32; 3]> = together.sections.into_iter().collect();
            for &sky in self.layers() {
                let mut area = area(&mut columns, sky);
                let touched = self.engine.update(&mut area, &together.blocks, &sections);
                for &(pos, section) in touched {
                    let changed = changed.entry(pos).or_default();
                    let mask = if sky {
                        &mut changed.sky
                    } else {
                        &mut changed.block
                    };
                    mask[section / 8] |= 1 << (section % 8);
                }
            }
            self.put_back(columns);
        }
        for pos in changed.keys() {
            if let Some(Slot::Here(column)) = self.slots.get_mut(pos) {
                self.shared.share(&mut column.light);
            }
        }
        changed
    }

    /// Lights the closest chunk that can be lit. `false` if there is none.
    pub fn step(&mut self) -> bool {
        while let Some((_, x, z)) = self.waiting.pop_first() {
            let pos = ChunkPos { x, z };
            if !self.wanted.contains(&pos) || !self.surrounded(pos) {
                continue;
            }
            let Some(Slot::Here(column)) = self.slots.get(&pos) else {
                continue;
            };
            // Released then taken back: nothing to compute.
            if column.lit {
                self.announce(pos, false);
                continue;
            }
            // From scratch: what it received before is not reliable. A section created by a
            // neighbor that came back copies the one above, sometimes brighter than what actually
            // reaches it, and light only ever adds. Everything that is right comes back from the
            // lit neighbors, the others will bring it in their turn.
            let mut columns = self.take(pos);
            for &sky in self.layers() {
                let mut area = area(&mut columns, sky);
                self.engine.initialize(&mut area, &[pos]);
                self.engine.light(&mut area, &[pos]);
            }
            self.put_back(columns);
            if let Some(Slot::Here(column)) = self.slots.get_mut(&pos) {
                column.lit = true;
                self.shared.share(&mut column.light);
            }
            self.announce(pos, true);
            return true;
        }
        false
    }

    /// Reports `pos` again, then its neighbors, whose sending state may have changed. Their light
    /// does not change as long as they are sendable: `pos` was not lit.
    fn announce(&mut self, pos: ChunkPos, relit: bool) {
        // Itself first: a neighbor is only sendable after the tick knows it is lit.
        self.publish(pos, relit);
        for near in around(pos, 1) {
            self.publish(near, false);
        }
    }

    /// Adds an [`Update`] for `pos`, wanted and lit, if `sendable` has changed or if its light has
    /// been recomputed (`relit`).
    fn publish(&mut self, pos: ChunkPos, relit: bool) {
        // Read back, it has its light before its neighbors: it waits for them like the others.
        if !self.wanted.contains(&pos) || !self.surrounded(pos) {
            return;
        }
        let ready = |near: ChunkPos| match self.slots.get(&near) {
            // Announced to the tick: wanted and lit.
            Some(Slot::Here(column)) => column.sent.is_some() && column.lit,
            Some(Slot::Wall) => true,
            _ => false,
        };
        let sendable = around(pos, 1).all(|near| near == pos || ready(near));
        if let Some(Slot::Here(column)) = self.slots.get_mut(&pos)
            && column.lit
            && (relit || column.sent != Some(sendable))
        {
            column.sent = Some(sendable);
            self.updates.push(Update { pos, sendable });
        }
    }

    /// What is to be told to the tick since the last call, in order.
    pub fn take_updates(&mut self) -> Vec<Update> {
        let mut updates = std::mem::take(&mut self.updates);
        // Without the chunks released since.
        updates.retain(|update| {
            matches!(self.slots.get(&update.pos), Some(Slot::Here(column)) if column.sent.is_some())
        });
        updates
    }

    /// The light of an arrived chunk.
    #[must_use]
    pub fn light(&self, pos: ChunkPos) -> Option<&ChunkLight> {
        match self.slots.get(&pos) {
            Some(Slot::Here(column)) => Some(&column.light),
            _ => None,
        }
    }

    /// Takes out the chunks at most 2 from `pos`, the window of one computation.
    fn take(&mut self, pos: ChunkPos) -> Vec<(ChunkPos, Box<Column>)> {
        let mut columns = Vec::new();
        for near in around(pos, 2) {
            if let Some(slot @ Slot::Here(_)) = self.slots.get_mut(&near) {
                let Slot::Here(column) = std::mem::replace(slot, Slot::Requested) else {
                    continue;
                };
                columns.push((near, column));
            }
        }
        columns
    }

    fn put_back(&mut self, columns: Vec<(ChunkPos, Box<Column>)>) {
        for (pos, column) in columns {
            self.slots.insert(pos, Slot::Here(column));
        }
    }
}

/// The window of one layer over `columns`, where the light of the lit chunks is to be pulled.
fn area(columns: &mut [(ChunkPos, Box<Column>)], sky: bool) -> LightArea<'_> {
    let present: Vec<ChunkPos> = columns.iter().map(|&(pos, _)| pos).collect();
    let lit = columns.iter().filter(|(_, column)| column.lit);
    let lit: Vec<ChunkPos> = lit.map(|&(pos, _)| pos).collect();
    let pulled = lit.clone();
    let loaded = move |pos| present.contains(&pos);
    let columns = columns.iter_mut().map(|(_, column)| column.as_mut());
    let area = if sky {
        let columns = columns.map(|c| (&c.chunk, &mut c.light, &c.sources));
        LightArea::sky(columns, loaded)
    } else {
        LightArea::new(columns.map(|c| (&c.chunk, &mut c.light)), loaded)
    };
    area.lit(move |pos| lit.contains(&pos))
        .pull_from(move |pos| pulled.contains(&pos))
}
