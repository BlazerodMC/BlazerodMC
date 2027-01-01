//! What a game holds of one dimension (`ServerLevel`), apart from what it holds for the server
//! (`MinecraftServer`). The dimension being run is in the fields of [`Game`] under their own
//! names, the others are kept beside it as [`Level`]s and swapped in for their turn.

use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasher;
use std::mem::swap;
use std::ops::RangeInclusive;

use blazerod_data::synced::DIMENSION_TYPE;
use blazerod_nbt::{Tag, read_network};
use blazerod_worldgen::random::LegacyRandom;

use crate::chunk_tickets::ChunkTickets;
use crate::loaded_chunks::LoadedChunks;
use crate::tracker::Tracker;

use super::{Game, LEVELS, Playing, beacons, block_events, border, entities, spawning, treasure};

/// `DimensionType.coordinateScale` of the dimension of this rank in [`LEVELS`]: eight blocks
/// of the overworld to one of the nether.
pub(super) fn coordinate_scale(rank: usize) -> f64 {
    if rank == 1 { 8.0 } else { 1.0 }
}

/// `DimensionType.minY` and the highest block of a dimension, by its rank in [`LEVELS`].
pub(super) fn heights(rank: usize) -> RangeInclusive<i32> {
    match rank {
        0 => -64..=319,
        // The nether and the end.
        _ => 0..=255,
    }
}

/// `has_skylight` of the type of the dimension of this name, as clients are sent it.
fn has_skylight(name: &str) -> bool {
    let id = DIMENSION_TYPE.registry.id(name);
    let entry = id.and_then(|id| DIMENSION_TYPE.values.get(usize::from(id)));
    let read = entry.and_then(|entry| read_network(entry.nbt, u64::MAX).ok());
    let Some((Some(Tag::Compound(kind)), _)) = read else {
        // The registry is generated: the three are always in it, and readable.
        return true;
    };
    kind.get("has_skylight").and_then(Tag::as_int) != Some(0)
}

/// What one dimension has of its own.
#[derive(Debug)]
pub(super) struct Level {
    /// Its rank in [`LEVELS`].
    pub(super) dimension: usize,
    /// Those who are in it, and their order (`ServerLevel.players`).
    pub(super) players: BTreeMap<i32, Playing>,
    pub(super) listed: Vec<i32>,
    pub(super) chunks: LoadedChunks,
    pub(super) tickets: ChunkTickets,
    pub(super) entities: entities::Entities,
    pub(super) block_events: block_events::BlockEvents,
    pub(super) tracker: Tracker,
    pub(super) spawning: spawning::Spawning,
    pub(super) border: border::WorldBorder,
    pub(super) noise_sea_level: Option<i32>,
    pub(super) hunts: treasure::Hunts,
    /// What the beacons have measured, by their position.
    pub(super) beacons: HashMap<[i32; 3], beacons::Beacon>,
    /// `Level.randValue`, which draws the positions of random ticks.
    pub(super) random_position: i32,
    /// `Level.random`.
    pub(super) random: LegacyRandom,
    /// The levels of rain and of thunder.
    pub(super) weather: [f32; 2],
    /// `SleepStatus`: the players who count for the night, and the sleepers among them.
    pub(super) sleepers: [i32; 2],
}

/// What opening a dimension gave the game: what its `world_border.dat` holds, if it has one.
#[derive(Debug)]
pub struct Opened {
    pub border: Option<Tag>,
    /// What its `chunk_tickets.dat` holds, if there is one.
    pub tickets: Option<Tag>,
}

/// Opens the files of a dimension. `None` if that cannot be done now: it is asked again the
/// next time.
pub type Opener = Box<dyn FnMut() -> Option<Opened> + Send>;

pub(super) struct Openable {
    rank: usize,
    noise_sea_level: Option<i32>,
    opener: Opener,
    /// The last try failed.
    refused: bool,
}

impl std::fmt::Debug for Openable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Openable {
            rank,
            noise_sea_level,
            opener: _,
            refused,
        } = self;
        write!(f, "{rank} {noise_sea_level:?} {refused}")
    }
}

impl Game {
    /// Makes the dimension of this name, with no chunk in it: its chunks are asked for and
    /// given as those of the first one, within [`Self::in_dimension`]. Returns false if there
    /// is no such dimension or it is there already.
    pub fn open_dimension(&mut self, name: &str) -> bool {
        let Some(dimension) = LEVELS.iter().position(|&level| level == name) else {
            return false;
        };
        if dimension == self.dimension || self.other(dimension).is_some() {
            return false;
        }
        let level = self.new_level(dimension);
        self.others.push(level);
        self.others.sort_unstable_by_key(|level| level.dimension);
        true
    }

    /// Runs `run` with the dimension of this name in the fields of the game. `None`, and
    /// nothing run, if it is not open.
    pub fn in_dimension<T>(&mut self, name: &str, run: impl FnOnce(&mut Game) -> T) -> Option<T> {
        let dimension = LEVELS.iter().position(|&level| level == name)?;
        self.in_level(dimension, run)
    }

    /// The name of the dimension in the fields.
    #[must_use]
    pub fn dimension(&self) -> &'static str {
        LEVELS[self.dimension]
    }

    /// Exchanges the dimension in the fields for the one of this name, which stays until
    /// another is asked: false if it is not open. For what cannot be run inside
    /// [`Self::in_dimension`], as the server's files have to follow.
    pub fn turn_to(&mut self, name: &str) -> bool {
        match LEVELS.iter().position(|&level| level == name) {
            Some(dimension) if dimension == self.dimension => true,
            Some(dimension) => self.bring(dimension).is_some(),
            None => false,
        }
    }

    /// Whether the dimension in the fields holds nothing: nobody, no ticket, no chunk
    /// loaded, asked for or to be handed over, no entity.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.players.is_empty()
            && self.tickets.is_empty()
            && self.chunks.is_idle()
            && self.entities.store.live().next().is_none()
    }

    /// Forgets the dimension of this name if it is open, not the one in the fields and holds
    /// nothing ([`Self::is_idle`]).
    pub fn close_idle_dimension(&mut self, name: &str) -> bool {
        let at = LEVELS.iter().position(|&level| level == name);
        let Some(dimension) = at.filter(|&at| at != self.dimension) else {
            return false;
        };
        if self.in_level(dimension, |game| game.is_idle()) != Some(true) {
            return false;
        }
        self.others.retain(|level| level.dimension != dimension);
        true
    }

    /// `Level.getMinY` of the dimension in the fields.
    pub(super) fn min_y(&self) -> i32 {
        *heights(self.dimension).start()
    }

    /// `Level.getMaxY`.
    pub(super) fn max_y(&self) -> i32 {
        *heights(self.dimension).end()
    }

    /// The rank of the dimension in the fields.
    pub(super) fn rank(&self) -> usize {
        self.dimension
    }

    /// Says that the dimension of this name can be opened when a player needs it, with the
    /// sea level of its terrain if that is noise. `opener` is asked first for its files.
    pub fn set_openable(&mut self, name: &str, noise_sea_level: Option<i32>, opener: Opener) {
        if let Some(rank) = LEVELS.iter().position(|&level| level == name) {
            self.openable.push(Openable {
                rank,
                noise_sea_level,
                opener,
                refused: false,
            });
        }
    }

    /// Whether the server said that this dimension can be opened.
    pub(super) fn can_open(&self, name: &str) -> bool {
        let rank = LEVELS.iter().position(|&level| level == name);
        self.openable.iter().any(|o| Some(o.rank) == rank)
    }

    /// Whether the dimension of this name is there, opened now if it can be.
    pub fn reach_dimension(&mut self, name: &str) -> bool {
        self.reach_rank(name).is_some()
    }

    /// [`Self::reach_dimension`], with the rank.
    pub(super) fn reach_rank(&mut self, name: &str) -> Option<usize> {
        let rank = LEVELS.iter().position(|&level| level == name)?;
        let open = rank == self.dimension || self.others.iter().any(|l| l.dimension == rank);
        if open {
            return Some(rank);
        }
        let openable = self.openable.iter_mut().find(|o| o.rank == rank)?;
        let opened = (openable.opener)();
        openable.refused = opened.is_none();
        let Opened { border, tickets } = opened?;
        self.open_dimension(name);
        // Before anybody arrives and is told of it.
        if let Some(data) = border {
            self.in_level(rank, |level| level.load_border(&data));
        }
        if let Some(data) = tickets {
            self.in_level(rank, |level| level.load_chunk_tickets(&data));
        }
        Some(rank)
    }

    /// [`Self::reach_rank`] for what asks at each tick: one which could not be opened is not
    /// tried again before [`Self::forget_refusals`] or another asks.
    pub(super) fn reach_once(&mut self, name: &str) -> Option<usize> {
        let rank = LEVELS.iter().position(|&level| level == name)?;
        let refused = self.openable.iter().any(|o| o.rank == rank && o.refused);
        match refused && rank != self.dimension {
            true => None,
            false => self.reach_rank(name),
        }
    }

    /// What could not be opened is tried again.
    pub(super) fn forget_refusals(&mut self) {
        self.openable.iter_mut().for_each(|o| o.refused = false);
    }

    /// The names of the open dimensions beside the one in the fields.
    #[must_use]
    pub fn open_dimensions(&self) -> Vec<&'static str> {
        self.others.iter().map(|l| LEVELS[l.dimension]).collect()
    }

    /// [`Self::in_dimension`] by rank.
    pub(super) fn in_level<T>(
        &mut self,
        dimension: usize,
        run: impl FnOnce(&mut Game) -> T,
    ) -> Option<T> {
        let back = self.dimension;
        if dimension == back {
            return Some(run(self));
        }
        self.bring(dimension)?;
        let result = run(self);
        // It is among the others since the first exchange.
        let _ = self.bring(back);
        Some(result)
    }

    /// The ranks of the dimensions beside the one in the fields, in vanilla's order.
    pub(super) fn other_levels(&self) -> Vec<usize> {
        self.others.iter().map(|level| level.dimension).collect()
    }

    fn other(&self, dimension: usize) -> Option<usize> {
        self.others
            .iter()
            .position(|level| level.dimension == dimension)
    }

    /// Exchanges the dimension in the fields for that one.
    pub(super) fn bring(&mut self, dimension: usize) -> Option<()> {
        let at = self.other(dimension)?;
        let mut level = self.others.remove(at);
        self.swap_level(&mut level);
        self.others.push(level);
        self.others.sort_unstable_by_key(|level| level.dimension);
        Some(())
    }

    /// A dimension with nothing in it yet, under the settings of this game.
    pub(super) fn new_level(&self, dimension: usize) -> Level {
        let mut chunks = LoadedChunks::default();
        chunks.max_chained = self.chunks.max_chained;
        chunks.tnt_inert = self.chunks.tnt_inert;
        chunks.no_sky = !has_skylight(LEVELS[dimension]);
        chunks.no_portals = LEVELS[dimension] == "minecraft:the_end";
        // The game rules are the server's; what else the fluids follow is the dimension's.
        let (here, fluids) = (&self.chunks.fluid_rules, &mut chunks.fluid_rules);
        fluids.water_sources = here.water_sources;
        fluids.lava_sources = here.lava_sources;
        // `minecraft:gameplay/fast_lava` and `water_evaporates`.
        let nether = LEVELS[dimension] == "minecraft:the_nether";
        (fluids.fast_lava, fluids.water_evaporates) = (nether, nether);
        chunks.time = self.time;
        chunks.set_tick_time(self.time);
        // Any seed will do: vanilla's is not fixed.
        let seed = RandomState::new().hash_one(0);
        chunks.shape_random = Some(LegacyRandom::new(seed as i64));
        Level {
            dimension,
            players: BTreeMap::new(),
            listed: Vec::new(),
            chunks,
            tickets: ChunkTickets::new(self.rules.view_distance, self.rules.simulation_distance),
            entities: entities::Entities::default(),
            block_events: block_events::BlockEvents::default(),
            tracker: Tracker::default(),
            spawning: spawning::Spawning::default(),
            border: border::WorldBorder::new(self.rules.max_world_size),
            noise_sea_level: self
                .openable
                .iter()
                .find(|openable| openable.rank == dimension)
                .and_then(|openable| openable.noise_sea_level),
            hunts: treasure::Hunts::default(),
            beacons: HashMap::new(),
            random_position: (seed >> 32) as i32,
            random: LegacyRandom::new(seed as i64),
            weather: [0.0; 2],
            sleepers: [0; 2],
        }
    }

    /// Exchanges the dimension in the fields of this game with `level`, without copying
    /// anything.
    ///
    /// A new field of [`Game`] does not compile until it is named here. It belongs to a
    /// dimension if vanilla keeps it in `ServerLevel`, `Level` or what these own: swap it,
    /// and add it to [`Level`]. It is global if vanilla keeps it in `MinecraftServer`,
    /// `PlayerList` or a static, or if it is a setting of the whole server: bind it to `_`.
    /// A struct of which only a part belongs to a dimension has its own `swap_level`.
    pub(super) fn swap_level(&mut self, level: &mut Level) {
        let Game {
            // Of the dimension.
            dimension,
            players,
            listed,
            chunks,
            tickets,
            entities,
            block_events,
            tracker,
            spawning,
            border,
            noise_sea_level,
            hunts,
            beacons,
            // In part of the dimension.
            loot,
            random_ticks,
            weather,
            night,
            // Global.
            maps: _,
            portal_searches: _,
            trees: _,
            fire_spread_radius: _,
            natural_regeneration: _,
            damage_rules: _,
            movement_check: _,
            commands: _,
            locating: _,
            stop_requested: _,
            advancement_tree: _,
            rules: _,
            others: _,
            openable: _,
            travels: _,
            natural_strikes: _,
            collider: _,
            load: _,
            queue: _,
            turn: _,
            time: _,
            clocks: _,
            scoreboard: _,
            command_storage: _,
            game_rules: _,
            tick_count: _,
            tick_rate: _,
            latency_ticks: _,
            last_entity_id: _,
            expelled: _,
            dismissed: _,
            saves_asked: _,
            saving_off: _,
            default_mode_set: _,
            world_spawn_moved: _,
            access: _,
        } = self;
        swap(dimension, &mut level.dimension);
        swap(players, &mut level.players);
        swap(listed, &mut level.listed);
        swap(chunks, &mut level.chunks);
        swap(tickets, &mut level.tickets);
        swap(entities, &mut level.entities);
        swap(block_events, &mut level.block_events);
        swap(tracker, &mut level.tracker);
        swap(spawning, &mut level.spawning);
        swap(border, &mut level.border);
        swap(noise_sea_level, &mut level.noise_sea_level);
        swap(hunts, &mut level.hunts);
        swap(beacons, &mut level.beacons);
        loot.swap_level(&mut level.random);
        random_ticks.swap_level(&mut level.random_position);
        weather.swap_level(&mut level.weather);
        night.swap_level(&mut level.sleepers);
    }
}

#[cfg(test)]
mod height_tests;
#[cfg(test)]
pub(super) mod tests;
