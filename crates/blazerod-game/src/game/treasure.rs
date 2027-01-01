//! The maps of the loot of shipwrecks and ocean ruins. Vanilla searches for their structure
//! on the tick, as the table is drawn. Here the search is made elsewhere and takes a moment,
//! so it is asked for as soon as the chunk of such a container arrives, and the container
//! keeps its table until the answer is there.

use std::collections::{HashMap, HashSet, VecDeque};

use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_world::ChunkPos;

use super::drops::TABLES;
use super::{Game, LocateJob, Wanted};
use crate::loot::Chart;
use crate::map::PIXELS;
use crate::player::identifier;

/// Where a map leads, and what it shows of the coasts.
#[derive(Debug, Clone)]
struct Target {
    at: [i32; 2],
    colors: Box<[u8; PIXELS]>,
}

/// How many chests may wait for their search.
const WAITING: usize = 64;

#[derive(Debug)]
enum Hunt {
    Queued,
    Asked(u64),
    /// `None`: nothing was found, the container has no map.
    Over(Option<Target>),
}

/// The searches for the maps of the containers. One is made at a time, so that `/locate`,
/// which shares their thread, never waits for more than that one.
#[derive(Debug, Default)]
pub(crate) struct Hunts {
    chests: HashMap<[i32; 3], Hunt>,
    /// The chests whose search is to be made, the next first: [`WAITING`] at most.
    pub(super) queue: VecDeque<[i32; 3]>,
    /// The search being made, whose chest may be gone.
    flying: Option<u64>,
}

impl Hunts {
    #[cfg(test)]
    pub(super) fn known(&self, at: [i32; 3]) -> bool {
        self.chests.contains_key(&at)
    }
}

/// The chart of the loot table named by the entry of a container, if its draw makes a map.
fn chart_of(entity: &Compound) -> Option<Chart> {
    let table = identifier(entity.get("LootTable")?)?;
    TABLES.get(table.as_str()).ok()?.chart()
}

impl Game {
    /// Lines up the search of the map of the container at `at`, if it has one to make; a
    /// player who has `clicked` it goes before all those which wait. True while the answer
    /// is awaited.
    pub(super) fn hunt(&mut self, at: [i32; 3], clicked: bool) -> bool {
        if self.chunks.block_entity(at).and_then(chart_of).is_none() {
            return false;
        }
        match self.hunts.chests.get(&at) {
            Some(Hunt::Over(_)) => return false,
            Some(Hunt::Asked(_)) => return true,
            Some(Hunt::Queued) if !clicked => return true,
            Some(Hunt::Queued) => self.hunts.queue.retain(|&other| other != at),
            // No room: it asks again when it next looks.
            None if !clicked && self.hunts.queue.len() >= WAITING => return true,
            None => {}
        }
        self.hunts.chests.insert(at, Hunt::Queued);
        if clicked {
            self.hunts.queue.push_front(at);
            // The last in line gives way: it is asked again when clicked.
            if self.hunts.queue.len() > WAITING
                && let Some(last) = self.hunts.queue.pop_back()
            {
                self.hunts.chests.remove(&last);
            }
        } else {
            self.hunts.queue.push_back(at);
        }
        self.dispatch_hunt();
        true
    }

    /// Lines up the searches of the containers of the chunk which has arrived.
    pub(super) fn hunt_in(&mut self, pos: ChunkPos) {
        let Some(saved) = self.chunks.get(pos).and_then(|chunk| chunk.saved()) else {
            return;
        };
        for entity in saved.block_entities() {
            let [x, y, z] = ["x", "y", "z"].map(|key| entity.get(key).and_then(Tag::as_int));
            let (Some(x), Some(y), Some(z)) = (x, y, z) else {
                continue;
            };
            if self.hunts.queue.len() < WAITING
                && !self.hunts.chests.contains_key(&[x, y, z])
                && chart_of(entity).is_some()
            {
                self.hunts.chests.insert([x, y, z], Hunt::Queued);
                self.hunts.queue.push_back([x, y, z]);
            }
        }
        self.dispatch_hunt();
    }

    /// Asks for the next search, once none is being made.
    fn dispatch_hunt(&mut self) {
        if self.hunts.flying.is_some() {
            return;
        }
        while let Some(at) = self.hunts.queue.pop_front() {
            // The container may have been drawn or replaced meanwhile.
            let Some(chart) = self.chunks.block_entity(at).and_then(chart_of) else {
                self.hunts.chests.remove(&at);
                continue;
            };
            let request = self.next_locate_request();
            self.hunts.chests.insert(at, Hunt::Asked(request));
            self.hunts.flying = Some(request);
            self.push_locate_job(LocateJob {
                request,
                dimension: self.dimension(),
                origin: at,
                asked: "what a map leads to".to_owned(),
                wanted: Wanted::Chart(chart),
            });
            return;
        }
    }

    /// Lets go of the searches of the chunks which are released.
    pub(super) fn forget_hunts(&mut self, requests: &[(ChunkPos, bool)]) {
        let released: HashSet<ChunkPos> = requests
            .iter()
            .filter(|(_, wanted)| !wanted)
            .map(|&(pos, _)| pos)
            .collect();
        if !released.is_empty() {
            let hunts = &mut self.hunts;
            hunts.chests.retain(|&[x, _, z], _| {
                !released.contains(&ChunkPos {
                    x: x >> 4,
                    z: z >> 4,
                })
            });
            hunts.queue.retain(|at| hunts.chests.contains_key(at));
        }
    }

    /// Whether `request` is that of the map of a container.
    #[must_use]
    pub fn is_hunt(&self, request: u64) -> bool {
        self.hunts.flying == Some(request)
    }

    /// The end of the search `request`: the block found and the colours of the map around it.
    pub fn charted(&mut self, request: u64, found: Option<([i32; 3], Box<[u8; PIXELS]>)>) {
        if !self.is_hunt(request) {
            return;
        }
        self.hunts.flying = None;
        let mut chests = self.hunts.chests.values_mut();
        if let Some(hunt) = chests.find(|hunt| matches!(hunt, Hunt::Asked(n) if *n == request)) {
            let target = found.map(|([x, _, z], colors)| Target { at: [x, z], colors });
            *hunt = Hunt::Over(target);
        }
        self.dispatch_hunt();
    }

    /// Whether the search for the container at `pos` is over and found its structure.
    pub(super) fn found_target(&self, pos: BlockPos) -> bool {
        self.target(pos).is_some()
    }

    fn target(&self, pos: BlockPos) -> Option<&Target> {
        match self.hunts.chests.get(&[pos.x, pos.y, pos.z]) {
            Some(Hunt::Over(target)) => target.as_ref(),
            _ => None,
        }
    }

    /// The map of the draw of the container at `pos`, as components of its stack; `None` if
    /// there is none to give.
    pub(super) fn new_chart(&mut self, pos: BlockPos, chart: Chart) -> Option<Compound> {
        let target = self.target(pos)?.clone();
        let dimension = super::LEVELS[self.dimension];
        let id = self
            .maps
            .chart(dimension, target.at, chart.scale, target.colors);
        let mut mark = Compound::new();
        mark.insert("type", Tag::String("minecraft:red_x".into()));
        mark.insert("x", Tag::Double(f64::from(target.at[0])));
        mark.insert("z", Tag::Double(f64::from(target.at[1])));
        mark.insert("rotation", Tag::Float(180.0));
        let mut marks = Compound::new();
        marks.insert("+", Tag::Compound(mark));
        let mut components = Compound::new();
        components.insert("minecraft:map_id", Tag::Int(id));
        components.insert("minecraft:map_decorations", Tag::Compound(marks));
        Some(components)
    }

    /// Forgets the search of a container which has been drawn.
    pub(super) fn hunted(&mut self, pos: BlockPos) {
        let at = [pos.x, pos.y, pos.z];
        if self.hunts.chests.remove(&at).is_some() {
            self.hunts.queue.retain(|&other| other != at);
        }
    }
}

/// The items which are maps once they have a `map_id` (`MapItem`).
pub(crate) fn is_map(item: Item) -> bool {
    item.name().ends_with("_map")
}
