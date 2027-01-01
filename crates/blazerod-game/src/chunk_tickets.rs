//! The chunk tickets of a dimension and the levels derived from them (`TicketStorage`,
//! `server/level/DistanceManager`).
//!
//! Changes are applied (tickets, players, distances, expiry), then [`update`] returns the chunks
//! whose level changed. When a lot changes at once, the loading levels are spread over several
//! updates, closest first. Nothing is loaded here. Regions read the levels in parallel through
//! `&self`; changes are applied between two phases.
//!
//! [`update`]: ChunkTickets::update

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;

use blazerod_data::TicketType;
use blazerod_world::ChunkPos;

use crate::chunk_levels::{
    ENTITY_TICKING_LEVEL, FULL_LEVEL, Levels, NOT_SIMULATED, PosHasher, PosMap, Source, UNLOADED,
};

/// Flags of `TicketType`.
const PERSIST: u8 = 1;
const LOADING: u8 = 2;
const SIMULATION: u8 = 4;
const KEEP_DIMENSION_ACTIVE: u8 = 8;
const CAN_EXPIRE_IF_UNLOADED: u8 = 16;

/// Side, in chunks, of the cells that group the players: the largest view distance.
const CELL_BITS: u32 = 5;

/// The duration in ticks (0: endless) and the flags of a type (`TicketType.register`).
fn spec(kind: TicketType) -> (i64, u8) {
    match kind {
        TicketType::PLAYER_SPAWN => (20, LOADING),
        TicketType::SPAWN_SEARCH => (1, LOADING),
        TicketType::DRAGON => (0, LOADING | SIMULATION),
        TicketType::PLAYER_LOADING => (0, LOADING),
        TicketType::PLAYER_SIMULATION => (0, SIMULATION | KEEP_DIMENSION_ACTIVE),
        TicketType::FORCED => (0, PERSIST | LOADING | SIMULATION | KEEP_DIMENSION_ACTIVE),
        TicketType::PORTAL => (300, PERSIST | LOADING | SIMULATION | KEEP_DIMENSION_ACTIVE),
        TicketType::ENDER_PEARL => (40, LOADING | SIMULATION | KEEP_DIMENSION_ACTIVE),
        // `unknown`, the last type of the registry.
        _ => (1, LOADING | CAN_EXPIRE_IF_UNLOADED),
    }
}

/// `TicketType.timeout`: 0 for an endless ticket.
#[must_use]
pub fn timeout(kind: TicketType) -> i64 {
    spec(kind).0
}

/// `TicketType.flags`.
#[must_use]
pub fn flags(kind: TicketType) -> u8 {
    spec(kind).1
}

#[derive(Debug, Clone, Copy)]
struct Ticket {
    kind: TicketType,
    level: u8,
    ticks_left: i64,
}

/// The tickets that have the flag `flag`, as level sources.
fn ticket_sources(tickets: &PosMap<Vec<Ticket>>, flag: u8) -> impl Iterator<Item = Source> {
    tickets.iter().flat_map(move |(&pos, tickets)| {
        let tickets = tickets.iter();
        let tickets = tickets.filter(move |ticket| flags(ticket.kind) & flag != 0);
        tickets.map(move |ticket| Source {
            pos,
            level: ticket.level,
            flat: 0,
        })
    })
}

/// The two lists of changes, each by `x` then `z`, merged into one.
fn merge(
    mut levels: impl FnMut(ChunkPos) -> ChunkLevels,
    loading: Vec<(ChunkPos, u8)>,
    simulation: Vec<(ChunkPos, u8)>,
) -> Vec<LevelChange> {
    let key = |&(pos, _): &(ChunkPos, u8)| (pos.x, pos.z);
    let mut changes = Vec::with_capacity(loading.len().max(simulation.len()));
    let mut loading = loading.into_iter().peekable();
    let mut simulation = simulation.into_iter().peekable();
    loop {
        let pos = match (loading.peek(), simulation.peek()) {
            (Some(a), Some(b)) => {
                if key(a) <= key(b) {
                    a.0
                } else {
                    b.0
                }
            }
            (Some(a), None) => a.0,
            (None, Some(b)) => b.0,
            (None, None) => return changes,
        };
        let new = levels(pos);
        let old = ChunkLevels {
            loading: loading.next_if(|a| a.0 == pos).map_or(new.loading, |a| a.1),
            simulation: simulation
                .next_if(|b| b.0 == pos)
                .map_or(new.simulation, |b| b.1),
        };
        changes.push(LevelChange { pos, old, new });
    }
}

/// `changes` sorted by `key`, less than `keys`, without changing the order of equal ones. No
/// comparisons: a mass teleport yields hundreds of thousands of changes.
fn sorted_by(
    changes: Vec<LevelChange>,
    keys: usize,
    key: impl Fn(&LevelChange) -> usize,
) -> Vec<LevelChange> {
    let of: Vec<usize> = changes.iter().map(key).collect();
    // The next slot of each key.
    let mut next = vec![0; keys];
    for &key in &of {
        next[key] += 1;
    }
    let mut start = 0;
    for slot in &mut next {
        (*slot, start) = (start, start + *slot);
    }
    let mut sorted = changes.clone();
    for (change, key) in changes.into_iter().zip(of) {
        sorted[next[key]] = change;
        next[key] += 1;
    }
    sorted
}

/// The two levels of a chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkLevels {
    /// What must be loaded or generated ([`UNLOADED`]: nothing).
    pub loading: u8,
    /// What ticks ([`NOT_SIMULATED`]: nothing).
    pub simulation: u8,
}

/// A chunk for which a level changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelChange {
    pub pos: ChunkPos,
    pub old: ChunkLevels,
    pub new: ChunkLevels,
}

#[derive(Debug)]
pub struct ChunkTickets {
    tickets: PosMap<Vec<Ticket>>,
    /// The chunks that carry a time-limited ticket.
    timed: HashSet<ChunkPos>,
    forced: HashSet<ChunkPos>,
    /// A ticket which is saved came or went since [`Self::take_unsaved`].
    unsaved: bool,
    /// The number of players in each chunk that has any.
    players: PosMap<u32>,
    /// Those chunks, grouped by cells, to find the closest player.
    cells: HashMap<(i32, i32), Vec<ChunkPos>, BuildHasherDefault<PosHasher>>,
    /// How many of these chunks have `pos` within `view_distance`: those carry vanilla's
    /// `player_loading`, with no ticket stored here.
    watched: PosMap<u32>,
    view_distance: i32,
    simulation_distance: i32,
    loading: Levels,
    simulation: Levels,
}

impl ChunkTickets {
    /// The distances from `server.properties`.
    #[must_use]
    pub fn new(view_distance: i32, simulation_distance: i32) -> Self {
        Self {
            tickets: PosMap::default(),
            timed: HashSet::new(),
            forced: HashSet::new(),
            unsaved: false,
            players: PosMap::default(),
            cells: HashMap::default(),
            watched: PosMap::default(),
            view_distance: view_distance.clamp(2, 32),
            simulation_distance,
            loading: Levels::new(UNLOADED),
            simulation: Levels::new(NOT_SIMULATED),
        }
    }

    /// `TicketStorage.addTicket`: a ticket of the same type and level is only refreshed. True if
    /// the ticket is new.
    pub fn add(&mut self, kind: TicketType, pos: ChunkPos, level: u8) -> bool {
        let tickets = self.tickets.entry(pos).or_default();
        let ticks_left = timeout(kind);
        if let Some(ticket) = tickets
            .iter_mut()
            .find(|ticket| ticket.kind == kind && ticket.level == level)
        {
            ticket.ticks_left = ticks_left;
            return false;
        }
        tickets.push(Ticket {
            kind,
            level,
            ticks_left,
        });
        if ticks_left != 0 {
            self.timed.insert(pos);
        }
        if kind == TicketType::FORCED {
            self.forced.insert(pos);
        }
        self.unsaved |= flags(kind) & PERSIST != 0;
        self.touch(kind, pos, level);
        true
    }

    /// `TicketStorage.removeTicket`. True if the ticket existed.
    pub fn remove(&mut self, kind: TicketType, pos: ChunkPos, level: u8) -> bool {
        let Some(tickets) = self.tickets.get_mut(&pos) else {
            return false;
        };
        let Some(index) = tickets
            .iter()
            .position(|ticket| ticket.kind == kind && ticket.level == level)
        else {
            return false;
        };
        tickets.remove(index);
        if kind == TicketType::FORCED && !tickets.iter().any(|ticket| ticket.kind == kind) {
            self.forced.remove(&pos);
        }
        if !tickets.iter().any(|ticket| timeout(ticket.kind) != 0) {
            self.timed.remove(&pos);
        }
        if tickets.is_empty() {
            self.tickets.remove(&pos);
        }
        self.unsaved |= flags(kind) & PERSIST != 0;
        self.touch(kind, pos, level);
        true
    }

    fn touch(&mut self, kind: TicketType, pos: ChunkPos, level: u8) {
        if flags(kind) & LOADING != 0 {
            self.loading.touch(pos, level);
        }
        if flags(kind) & SIMULATION != 0 {
            self.simulation.touch(pos, level);
        }
    }

    /// `addTicketWithRadius`: full chunks up to `radius` from `pos`.
    pub fn add_with_radius(&mut self, kind: TicketType, pos: ChunkPos, radius: u8) -> bool {
        self.add(kind, pos, FULL_LEVEL.saturating_sub(radius))
    }

    /// `removeTicketWithRadius`.
    pub fn remove_with_radius(&mut self, kind: TicketType, pos: ChunkPos, radius: u8) -> bool {
        self.remove(kind, pos, FULL_LEVEL.saturating_sub(radius))
    }

    /// `TicketStorage.updateChunkForced`. True if something changed.
    /// Whether no chunk is held: no ticket and no player.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tickets.is_empty() && self.players.is_empty()
    }

    pub fn set_forced(&mut self, pos: ChunkPos, forced: bool) -> bool {
        if forced {
            self.add(TicketType::FORCED, pos, ENTITY_TICKING_LEVEL)
        } else {
            self.remove(TicketType::FORCED, pos, ENTITY_TICKING_LEVEL)
        }
    }

    /// The tickets which are saved (`TicketStorage.packTickets`), each with the ticks it
    /// has left, by chunk.
    #[must_use]
    pub fn persisted(&self) -> Vec<(ChunkPos, TicketType, u8, i64)> {
        let mut found: Vec<_> = self
            .tickets
            .iter()
            .flat_map(|(&pos, tickets)| {
                let saved = tickets.iter().filter(|t| flags(t.kind) & PERSIST != 0);
                saved.map(move |t| (pos, t.kind, t.level, t.ticks_left))
            })
            .collect();
        found.sort_by_key(|&(pos, _, level, _)| (pos.x, pos.z, level));
        found
    }

    /// Whether [`Self::persisted`] gained or lost a ticket since the last call.
    pub fn take_unsaved(&mut self) -> bool {
        std::mem::take(&mut self.unsaved)
    }

    /// A ticket as it was saved. Nothing for a type which is not saved.
    pub fn restore(&mut self, kind: TicketType, pos: ChunkPos, level: u8, ticks_left: i64) {
        if flags(kind) & PERSIST == 0 {
            return;
        }
        let unsaved = self.unsaved;
        self.add(kind, pos, level);
        self.unsaved = unsaved;
        let tickets = self.tickets.get_mut(&pos).into_iter().flatten();
        for ticket in tickets.filter(|t| t.kind == kind && t.level == level) {
            if timeout(kind) != 0 {
                ticket.ticks_left = ticks_left.clamp(0, timeout(kind));
            }
        }
    }

    /// `getForceLoadedChunks`, unordered.
    pub fn forced(&self) -> impl Iterator<Item = ChunkPos> {
        self.forced.iter().copied()
    }

    /// `TicketStorage.purgeStaleTickets`, once per tick when the game is not frozen, before
    /// [`Self::update`]. `ready` is false for a chunk in memory whose saving is not finished: its
    /// tickets wait, except `unknown`.
    pub fn purge_expired(&mut self, ready: impl Fn(ChunkPos) -> bool) {
        let timed: Vec<ChunkPos> = self.timed.iter().copied().collect();
        for pos in timed {
            let Some(tickets) = self.tickets.get_mut(&pos) else {
                continue;
            };
            let ready = ready(pos);
            let mut expired = Vec::new();
            for ticket in tickets {
                let (timeout, flags) = spec(ticket.kind);
                if timeout != 0 && (ready || flags & CAN_EXPIRE_IF_UNLOADED != 0) {
                    ticket.ticks_left -= 1;
                    if ticket.ticks_left < 0 {
                        expired.push((ticket.kind, ticket.level));
                    }
                }
            }
            for (kind, level) in expired {
                self.remove(kind, pos, level);
            }
        }
    }

    /// `DistanceManager.addPlayer`: a player enters the chunk `pos`. A spectator excluded by
    /// `spectatorsGenerateChunks` is not added.
    pub fn add_player(&mut self, pos: ChunkPos) {
        self.move_players(None, Some(pos));
    }

    /// `DistanceManager.removePlayer`, with the chunk given when it was added.
    pub fn remove_player(&mut self, pos: ChunkPos) {
        self.move_players(Some(pos), None);
    }

    /// A player moves from one chunk to another (`ChunkMap.move`).
    pub fn move_player(&mut self, from: ChunkPos, to: ChunkPos) {
        if from != to {
            self.move_players(Some(from), Some(to));
        }
    }

    fn move_players(&mut self, from: Option<ChunkPos>, to: Option<ChunkPos>) {
        // Only the chunks that gain their first player or lose their last one count.
        let entered = to.filter(|&pos| {
            let count = self.players.entry(pos).or_insert(0);
            *count += 1;
            *count == 1
        });
        let left = from.filter(|&pos| match self.players.entry(pos) {
            Entry::Occupied(mut entry) => {
                *entry.get_mut() -= 1;
                let last = *entry.get() == 0;
                if last {
                    entry.remove();
                }
                last
            }
            Entry::Vacant(_) => false,
        });
        let cell = |pos: ChunkPos| (pos.x >> CELL_BITS, pos.z >> CELL_BITS);
        let (radius, level) = (self.view_distance, self.player_level());
        if let Some(pos) = entered {
            self.cells.entry(cell(pos)).or_default().push(pos);
            self.add(TicketType::PLAYER_SIMULATION, pos, level);
            // Enter before leaving: the overlap of the two squares does not change.
            square_without(pos, radius, left.map(|old| (old, radius)), |pos| {
                self.watch(pos, true);
            });
        }
        if let Some(pos) = left {
            if let Entry::Occupied(mut entry) = self.cells.entry(cell(pos)) {
                entry.get_mut().retain(|&other| other != pos);
                if entry.get().is_empty() {
                    entry.remove();
                }
            }
            self.remove(TicketType::PLAYER_SIMULATION, pos, level);
            square_without(pos, radius, entered.map(|new| (new, radius)), |pos| {
                self.watch(pos, false);
            });
        }
    }

    fn watch(&mut self, pos: ChunkPos, enters: bool) {
        if enters {
            let count = self.watched.entry(pos).or_insert(0);
            *count += 1;
            if *count == 1 {
                self.loading.touch(pos, ENTITY_TICKING_LEVEL);
            }
        } else if let Entry::Occupied(mut entry) = self.watched.entry(pos) {
            *entry.get_mut() -= 1;
            if *entry.get() == 0 {
                entry.remove();
                self.loading.touch(pos, ENTITY_TICKING_LEVEL);
            }
        }
    }

    /// `DistanceManager.getPlayerTicketLevel`, that of the simulation tickets.
    fn player_level(&self) -> u8 {
        let level = i32::from(ENTITY_TICKING_LEVEL).saturating_sub(self.simulation_distance);
        level.clamp(0, i32::from(u8::MAX)) as u8
    }

    /// `ChunkMap.setServerViewDistance`.
    pub fn set_view_distance(&mut self, distance: i32) {
        let (old, new) = (self.view_distance, distance.clamp(2, 32));
        if old == new {
            return;
        }
        self.view_distance = new;
        let players: Vec<ChunkPos> = self.players.keys().copied().collect();
        for center in players {
            square_without(center, new, Some((center, old)), |pos| {
                self.watch(pos, true)
            });
            square_without(center, old, Some((center, new)), |pos| {
                self.watch(pos, false);
            });
        }
    }

    /// `DistanceManager.updateSimulationDistance`.
    pub fn set_simulation_distance(&mut self, distance: i32) {
        let old = self.player_level();
        self.simulation_distance = distance;
        let new = self.player_level();
        if old == new {
            return;
        }
        let players: Vec<ChunkPos> = self.players.keys().copied().collect();
        for pos in players {
            self.remove(TicketType::PLAYER_SIMULATION, pos, old);
            self.add(TicketType::PLAYER_SIMULATION, pos, new);
        }
    }

    /// The levels of `pos` at the last update.
    #[must_use]
    pub fn levels(&self, pos: ChunkPos) -> ChunkLevels {
        ChunkLevels {
            loading: self.loading.get(pos),
            simulation: self.simulation.get(pos),
        }
    }

    /// All the chunks requested for loading, with their level, unordered.
    pub fn loading_levels(&self) -> impl Iterator<Item = (ChunkPos, u8)> {
        self.loading.iter()
    }

    /// All the simulated chunks, with their level, unordered.
    pub fn simulation_levels(&self) -> impl Iterator<Item = (ChunkPos, u8)> {
        self.simulation.iter()
    }

    /// The chunks with players and those where an entry is being prepared: loading starts with
    /// those closest to them.
    pub fn centers(&self) -> impl Iterator<Item = ChunkPos> {
        let spawns = self.timed.iter().filter(|pos| {
            let mut tickets = self.tickets.get(pos).into_iter().flatten();
            tickets.any(|ticket| ticket.kind == TicketType::PLAYER_SPAWN)
        });
        self.players.keys().chain(spawns).copied()
    }

    /// The Chebyshev distance to the closest player, up to at least 32: beyond that, `None` is
    /// possible.
    #[must_use]
    pub fn player_distance(&self, pos: ChunkPos) -> Option<u32> {
        let (x, z) = (pos.x >> CELL_BITS, pos.z >> CELL_BITS);
        let cells = (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (x + dx, z + dz)));
        cells
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .map(|player| {
                let x = player.x.wrapping_sub(pos.x).unsigned_abs();
                x.max(player.z.wrapping_sub(pos.z).unsigned_abs())
            })
            .min()
    }

    /// False while part of the loading levels is waiting for a later update.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.loading.is_settled() && self.simulation.is_settled()
    }

    /// `DistanceManager.runAllUpdates`, for levels: the chunks for which a level changed, most
    /// requested first: loading level, then, up to level 31 (beyond that it already grows with
    /// distance), distance to the closest player.
    pub fn update(&mut self) -> Vec<LevelChange> {
        // A chunk seen by a player carries `player_loading`: each chunk with players therefore
        // holds this level over the whole view square.
        let flat = self.view_distance as u8;
        let players = self.players.keys().map(|&pos| Source {
            pos,
            level: ENTITY_TICKING_LEVEL,
            flat,
        });
        let sources = ticket_sources(&self.tickets, LOADING).chain(players);
        // Only loading is spread out: vanilla does not spread simulation.
        let centers: Vec<_> = if self.loading.is_settled() {
            Vec::new()
        } else {
            self.centers().collect()
        };
        let loading = self.loading.update(sources, Some(&centers));
        let sources = ticket_sources(&self.tickets, SIMULATION);
        let simulation = self.simulation.update(sources, None);
        let mut loaded = self.loading.reader();
        let mut simulated = self.simulation.reader();
        let levels = |pos| ChunkLevels {
            loading: loaded(pos),
            simulation: simulated(pos),
        };
        let changes = merge(levels, loading, simulation);
        // One slot per level and per distance (0 to 63), the last of each level for `None`.
        const DISTANCES: usize = (2 << CELL_BITS) + 1;
        sorted_by(changes, usize::from(UNLOADED + 1) * DISTANCES, |change| {
            let level = change.new.loading;
            let near = (level <= ENTITY_TICKING_LEVEL).then(|| self.player_distance(change.pos));
            let distance = near.flatten().map_or(DISTANCES - 1, |d| d as usize);
            usize::from(level) * DISTANCES + distance
        })
    }
}

/// The chunks of the square of radius `radius` around `center` that are not in the square `other`.
/// Coordinates and differences overflow like vanilla's `int`.
fn square_without(
    center: ChunkPos,
    radius: i32,
    other: Option<(ChunkPos, i32)>,
    mut chunk: impl FnMut(ChunkPos),
) {
    for dx in -radius..=radius {
        let x = center.x.wrapping_add(dx);
        // The slice of `dz` that the other square covers in this column.
        let covered = other
            .filter(|(other, r)| x.wrapping_sub(other.x).unsigned_abs() <= r.unsigned_abs())
            .map(|(other, r)| {
                let shift = i64::from(other.z.wrapping_sub(center.z));
                (shift - i64::from(r), shift + i64::from(r))
            });
        for dz in -radius..=radius {
            if covered.is_none_or(|(from, to)| i64::from(dz) < from || i64::from(dz) > to) {
                let z = center.z.wrapping_add(dz);
                chunk(ChunkPos { x, z });
            }
        }
    }
}
