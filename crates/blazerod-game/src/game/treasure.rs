//! The maps of the loot of shipwrecks and ocean ruins. Vanilla searches for their structure
//! on the tick, as the table is drawn. Here the search is made elsewhere and takes a moment,
//! so it is asked for as soon as the chunk of such a container arrives, and the container
//! keeps its table until the answer is there.

use std::collections::{HashMap, HashSet};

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

#[derive(Debug)]
enum Hunt {
    Asked(u64),
    /// `None`: nothing was found, the container has no map.
    Over(Option<Target>),
}

/// The searches for the maps of the containers, by their position.
#[derive(Debug, Default)]
pub(crate) struct Hunts(HashMap<[i32; 3], (Chart, Hunt)>);

/// The chart of the loot table named by the entry of a container, if its draw makes a map.
fn chart_of(entity: &Compound) -> Option<Chart> {
    let table = identifier(entity.get("LootTable")?)?;
    TABLES.get(table.as_str()).ok()?.chart()
}

impl Game {
    /// Asks for the search of the map of the container at `at`, if it has one to make.
    /// True while the answer is awaited.
    pub(super) fn hunt(&mut self, at: [i32; 3]) -> bool {
        let Some(chart) = self.chunks.block_entity(at).and_then(chart_of) else {
            return false;
        };
        match self.hunts.0.get(&at) {
            Some((asked, hunt)) if *asked == chart => matches!(hunt, Hunt::Asked(_)),
            _ => {
                let request = self.next_locate_request();
                self.hunts.0.insert(at, (chart, Hunt::Asked(request)));
                self.push_locate_job(LocateJob {
                    request,
                    origin: at,
                    wanted: Wanted::Chart(chart),
                });
                true
            }
        }
    }

    /// The searches of the containers of the chunk which has arrived.
    pub(super) fn hunt_in(&mut self, pos: ChunkPos) {
        let Some(saved) = self.chunks.get(pos).and_then(|chunk| chunk.saved()) else {
            return;
        };
        let charted: Vec<[i32; 3]> = saved
            .block_entities()
            .filter(|entity| chart_of(entity).is_some())
            .filter_map(|entity| {
                let [x, y, z] = ["x", "y", "z"].map(|key| entity.get(key).and_then(Tag::as_int));
                Some([x?, y?, z?])
            })
            .collect();
        for at in charted {
            self.hunt(at);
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
            self.hunts.0.retain(|&[x, _, z], _| {
                !released.contains(&ChunkPos {
                    x: x >> 4,
                    z: z >> 4,
                })
            });
        }
    }

    /// Whether `request` is that of the map of a container.
    #[must_use]
    pub fn is_hunt(&self, request: u64) -> bool {
        let asked = |(_, hunt): &(Chart, Hunt)| matches!(hunt, Hunt::Asked(n) if *n == request);
        self.hunts.0.values().any(asked)
    }

    /// The end of the search `request`: the block found and the colours of the map around it.
    pub fn charted(&mut self, request: u64, found: Option<([i32; 3], Box<[u8; PIXELS]>)>) {
        for (_, hunt) in self.hunts.0.values_mut() {
            if matches!(hunt, Hunt::Asked(n) if *n == request) {
                let target = found.map(|([x, _, z], colors)| Target { at: [x, z], colors });
                *hunt = Hunt::Over(target);
                return;
            }
        }
    }

    /// Whether the search of the map of `table` at `pos` is over and found its structure.
    pub(super) fn found_target(&self, pos: BlockPos, table: &str) -> bool {
        let chart = TABLES.get(table).ok().and_then(|table| table.chart());
        self.target(pos, chart).is_some()
    }

    fn target(&self, pos: BlockPos, chart: Option<Chart>) -> Option<&Target> {
        match self.hunts.0.get(&[pos.x, pos.y, pos.z]) {
            Some((asked, Hunt::Over(target))) if Some(*asked) == chart => target.as_ref(),
            _ => None,
        }
    }

    /// The map of the draw of the container at `pos`, as components of its stack; `None` if
    /// there is none to give.
    pub(super) fn new_chart(&mut self, pos: BlockPos, chart: Chart) -> Option<Compound> {
        let target = self.target(pos, Some(chart))?.clone();
        let id = self.maps.chart(target.at, chart.scale, target.colors);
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
        self.hunts.0.remove(&[pos.x, pos.y, pos.z]);
    }
}

/// The items which are maps once they have a `map_id` (`MapItem`).
pub(crate) fn is_map(item: Item) -> bool {
    item != Item::MAP && item.name().ends_with("_map")
}
