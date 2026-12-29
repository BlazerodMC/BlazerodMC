//! Chunk tickets, replayed against the vanilla classes (`TicketStorage`, `DistanceManager`) and
//! against a naive level computation.
//!
//! `data/chunk_tickets.txt` comes from a Java program we wrote, outside the repository, which runs
//! these classes on random sequences: operations, then after each step the count and the FNV-1a
//! hash of all the levels. `BLAZEROD_TICKET_VECTORS` provides another file of the same format.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use blazerod_data::{ChunkStatus, TicketType};
use blazerod_game::chunk_levels::{
    FullStatus, MAX_LEVEL, NOT_SIMULATED, UNLOADED, full_status, generation_status,
};
use blazerod_game::chunk_tickets::{ChunkLevels, ChunkTickets, LevelChange, flags, timeout};
use blazerod_game::loaded_chunks::{LoadedChunk, LoadedChunks};
use blazerod_world::ChunkPos;
use blazerod_world::flat::FlatSettings;

type Map = HashMap<(i32, i32), u8>;

fn pos(x: i32, z: i32) -> ChunkPos {
    ChunkPos { x, z }
}

fn kind(id: i64) -> TicketType {
    TicketType::from_id(u16::try_from(id).unwrap()).unwrap()
}

/// The number of entries and their hash, sorted by `x` then `z`.
fn digest(entries: impl Iterator<Item = (ChunkPos, u8)>) -> String {
    let mut entries: Vec<_> = entries.map(|(pos, level)| (pos.x, pos.z, level)).collect();
    entries.sort_unstable();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &(x, z, level) in &entries {
        let bytes = [x, z, i32::from(level)].map(i32::to_le_bytes);
        for &byte in bytes.as_flattened() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{} {hash:x}", entries.len())
}

fn snapshot(tickets: &ChunkTickets) -> (Map, Map) {
    let map = |(pos, level): (ChunkPos, u8)| ((pos.x, pos.z), level);
    (
        tickets.loading_levels().map(map).collect(),
        tickets.simulation_levels().map(map).collect(),
    )
}

/// `update`, checking that the returned changes are exactly those of the levels, in the announced
/// order.
fn checked_update(tickets: &mut ChunkTickets) {
    let (loading, simulation) = snapshot(tickets);
    let changes = tickets.update();
    let (new_loading, new_simulation) = snapshot(tickets);
    let level = |map: &Map, key, none| map.get(&key).copied().unwrap_or(none);
    let keys: HashSet<_> = [&loading, &simulation, &new_loading, &new_simulation]
        .into_iter()
        .flat_map(|map| map.keys().copied())
        .collect();
    let expected: HashSet<_> = keys
        .into_iter()
        .filter(|&key| {
            level(&loading, key, UNLOADED) != level(&new_loading, key, UNLOADED)
                || level(&simulation, key, NOT_SIMULATED)
                    != level(&new_simulation, key, NOT_SIMULATED)
        })
        .collect();
    let mut got = HashSet::new();
    for change in &changes {
        let key = (change.pos.x, change.pos.z);
        assert!(got.insert(key), "{key:?} returned twice");
        let old = ChunkLevels {
            loading: level(&loading, key, UNLOADED),
            simulation: level(&simulation, key, NOT_SIMULATED),
        };
        assert_eq!((change.old, change.new), (old, tickets.levels(change.pos)));
    }
    assert_eq!(got, expected);
    assert!(changes.is_sorted_by_key(|change| {
        let near = (change.new.loading <= 31).then(|| tickets.player_distance(change.pos));
        let distance = near.flatten().unwrap_or(u32::MAX);
        (change.new.loading, distance, change.pos.x, change.pos.z)
    }));
}

#[test]
fn matches_vanilla() {
    let vectors = match std::env::var("BLAZEROD_TICKET_VECTORS") {
        Ok(path) => std::fs::read_to_string(path).unwrap(),
        Err(_) => include_str!("data/chunk_tickets.txt").to_owned(),
    };
    let mut tickets = ChunkTickets::new(2, 2);
    let mut players: Vec<Option<ChunkPos>> = Vec::new();
    let mut unready = HashSet::new();
    let mut checked = 0;
    for (number, line) in vectors.lines().enumerate() {
        let (op, rest) = line.split_once(' ').unwrap();
        if op == "=" {
            checked_update(&mut tickets);
            let forced = digest(tickets.forced().map(|pos| (pos, 0)));
            let loading = digest(tickets.loading_levels());
            let simulation = digest(tickets.simulation_levels());
            assert_eq!(
                format!("{loading} {simulation} {forced}"),
                rest,
                "line {}",
                number + 1
            );
            checked += 1;
            continue;
        }
        let n: Vec<i64> = rest.split(' ').map(|word| word.parse().unwrap()).collect();
        let int = |index: usize| i32::try_from(n[index]).unwrap();
        let byte = |index: usize| u8::try_from(n[index]).unwrap();
        match op {
            "L" => {
                let level = byte(0);
                assert_eq!(full_status(level) as u8, byte(1), "level {level}");
                let status = generation_status(level).map(ChunkStatus::id);
                assert_eq!(status, u16::try_from(n[2]).ok(), "level {level}");
            }
            "K" => {
                let kind = kind(n[0]);
                assert_eq!((timeout(kind), flags(kind)), (n[1], byte(2)), "{kind:?}");
            }
            "I" => {
                tickets = ChunkTickets::new(int(0), int(1));
                players.clear();
                unready.clear();
            }
            "A" => {
                tickets.add(kind(n[0]), pos(int(1), int(2)), byte(3));
            }
            "R" => {
                tickets.remove(kind(n[0]), pos(int(1), int(2)), byte(3));
            }
            "F" => {
                tickets.set_forced(pos(int(0), int(1)), n[2] == 1);
            }
            "P" => {
                players.push(Some(pos(int(0), int(1))));
                tickets.add_player(pos(int(0), int(1)));
            }
            "Q" => {
                let at = players[usize::try_from(n[0]).unwrap()].take().unwrap();
                tickets.remove_player(at);
            }
            "M" => {
                let at = players[usize::try_from(n[0]).unwrap()].as_mut().unwrap();
                tickets.move_player(*at, pos(int(1), int(2)));
                *at = pos(int(1), int(2));
            }
            "V" => tickets.set_view_distance(int(0)),
            "S" => tickets.set_simulation_distance(int(0)),
            "U" => {
                if n[2] == 1 {
                    unready.insert((int(0), int(1)));
                } else {
                    unready.remove(&(int(0), int(1)));
                }
            }
            "T" => {
                checked_update(&mut tickets);
                for _ in 0..n[0] {
                    // Vanilla only waits for the chunks in memory.
                    let held: HashSet<_> = unready
                        .iter()
                        .copied()
                        .filter(|&(x, z)| tickets.levels(pos(x, z)).loading < UNLOADED)
                        .collect();
                    tickets.purge_expired(|at| !held.contains(&(at.x, at.z)));
                    checked_update(&mut tickets);
                }
            }
            _ => panic!("unknown operation: {line}"),
        }
    }
    assert!(checked > 0);
}

/// Removing a ticket does not make the expiry or the forcing of the chunk's other tickets be
/// forgotten.
#[test]
fn removal_keeps_the_other_tickets() {
    let mut tickets = ChunkTickets::new(2, 2);
    let at = pos(0, 0);
    tickets.add(TicketType::PORTAL, at, 31);
    tickets.add(TicketType::PLAYER_SPAWN, at, 30);
    tickets.remove(TicketType::PLAYER_SPAWN, at, 30);
    for _ in 0..=300 {
        tickets.purge_expired(|_| true);
    }
    tickets.update();
    assert_eq!(tickets.levels(at).loading, UNLOADED);
    tickets.add(TicketType::FORCED, at, 31);
    tickets.add(TicketType::FORCED, at, 40);
    tickets.remove(TicketType::FORCED, at, 40);
    assert_eq!(tickets.forced().collect::<Vec<_>>(), [at]);
}

/// The priority order comes from `player_distance`: here, values known in advance.
#[test]
fn player_distance_and_view_bounds() {
    let mut tickets = ChunkTickets::new(40, 2);
    tickets.add_player(pos(0, 0));
    assert_eq!(tickets.player_distance(pos(-32, 32)), Some(32));
    assert_eq!(tickets.player_distance(pos(32, -1)), Some(32));
    tickets.update();
    assert_eq!(tickets.levels(pos(32, 0)).loading, 31);
    assert_eq!(tickets.levels(pos(33, 0)).loading, 32);
    tickets.remove_player(pos(0, 0));
    assert_eq!(tickets.player_distance(pos(0, 0)), None);
}

#[test]
fn statuses() {
    assert_eq!(MAX_LEVEL, 44);
    assert_eq!(full_status(31), FullStatus::EntityTicking);
    assert_eq!(generation_status(33), Some(ChunkStatus::FULL));
    assert_eq!(
        generation_status(MAX_LEVEL),
        Some(ChunkStatus::STRUCTURE_STARTS)
    );
    assert_eq!(generation_status(UNLOADED), None);
}

/// A deterministic generator is enough (xorshift).
struct Random(u64);

impl Random {
    fn below(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % bound
    }

    fn int(&mut self, from: i32, to: i32) -> i32 {
        from + i32::try_from(self.below(u64::from(to.abs_diff(from)) + 1)).unwrap()
    }
}

/// The smallest "source level plus distance", computed without increments. Each source is worth its
/// level over the square of radius `flat`.
fn naive(sources: &[(ChunkPos, u8, i32)], none: u8) -> Map {
    let mut map = Map::new();
    for &(source, level, flat) in sources {
        let radius = flat + i32::from(none.saturating_sub(level)) - 1;
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let key = (source.x.wrapping_add(dx), source.z.wrapping_add(dz));
                let distance = (dx.abs().max(dz.abs()) - flat).max(0);
                let level = level.saturating_add(u8::try_from(distance).unwrap());
                if level < none {
                    let lowest = map.entry(key).or_insert(level);
                    *lowest = level.min(*lowest);
                }
            }
        }
    }
    map
}

/// Random sequences, up to the limits of an `int` where vanilla stops on an error.
#[test]
fn matches_naive_levels_up_to_int_limits() {
    for seed in 1..=30 {
        let mut random = Random(0x2545_f491_4f6c_dd1d_u64.wrapping_mul(seed));
        let (mut view, mut simulation) = (random.int(2, 4), random.int(0, 4));
        let mut tickets = ChunkTickets::new(view, simulation);
        let origin = [0, -31, i32::MAX, i32::MIN][usize::try_from(random.below(4)).unwrap()];
        let mut players: Vec<ChunkPos> = Vec::new();
        let mut added: Vec<(ChunkPos, u8)> = Vec::new();
        for _ in 0..25 {
            for _ in 0..random.int(1, 3) {
                let at = pos(
                    origin.wrapping_add(random.int(-12, 12)),
                    origin.wrapping_add(random.int(-12, 12)),
                );
                match random.below(12) {
                    0 | 1 => {
                        let level = u8::try_from(random.int(25, 50)).unwrap();
                        if tickets.add(TicketType::FORCED, at, level) {
                            added.push((at, level));
                        }
                    }
                    2 if !added.is_empty() => {
                        let index = random.below(added.len() as u64);
                        let (at, level) = added.swap_remove(usize::try_from(index).unwrap());
                        assert!(tickets.remove(TicketType::FORCED, at, level));
                    }
                    3 | 4 if players.len() < 5 => {
                        players.push(at);
                        tickets.add_player(at);
                    }
                    5 if !players.is_empty() => {
                        tickets.remove_player(players.pop().unwrap());
                    }
                    6 => {
                        view = random.int(0, 8);
                        tickets.set_view_distance(view);
                    }
                    7 => {
                        simulation = random.int(-3, 40);
                        tickets.set_simulation_distance(simulation);
                    }
                    _ if !players.is_empty() => {
                        let index = usize::try_from(random.below(players.len() as u64)).unwrap();
                        let near = random.below(4) != 0;
                        let to = if near {
                            pos(
                                players[index].x.wrapping_add(random.int(-1, 1)),
                                players[index].z.wrapping_add(random.int(-1, 1)),
                            )
                        } else {
                            at
                        };
                        tickets.move_player(players[index], to);
                        players[index] = to;
                    }
                    _ => {}
                }
            }
            checked_update(&mut tickets);

            let plain = |&(at, level): &(ChunkPos, u8)| (at, level, 0);
            let mut loading: Vec<_> = added.iter().map(plain).collect();
            let mut simulated = loading.clone();
            for &player in &players {
                // The player simulates at level 31 minus the distance, and requests a square at 31.
                let level = (31 - simulation).max(0);
                simulated.push((player, u8::try_from(level).unwrap(), 0));
                loading.push((player, 31, view.clamp(2, 32)));
            }
            let expected = (naive(&loading, UNLOADED), naive(&simulated, NOT_SIMULATED));
            assert_eq!(snapshot(&tickets), expected, "seed {seed}");
        }
    }
}

/// Median and range, in milliseconds, of `count` steps after `warmup` warmup steps.
fn measure(
    name: &str,
    tickets: &mut ChunkTickets,
    warmup: i32,
    count: i32,
    mut step: impl FnMut(&mut ChunkTickets, i32),
) {
    let mut times = Vec::new();
    let mut changes = 0;
    for k in 0..warmup + count {
        let start = std::time::Instant::now();
        step(tickets, k);
        changes = 0;
        while {
            changes += tickets.update().len();
            !tickets.is_settled()
        } {}
        if k >= warmup {
            times.push(start.elapsed().as_secs_f64() * 1e3);
        }
    }
    times.sort_unstable_by(f64::total_cmp);
    let (low, mid, high) = (times[0], times[times.len() / 2], times[times.len() - 1]);
    let chunks = tickets.loading_levels().count();
    println!("{name}: {mid:.3} ms ({low:.3} to {high:.3}); {changes} changes, {chunks} chunks");
}

/// The scenarios of `docs/PERF.md`, the same as those of the Java program on vanilla.
#[test]
#[ignore = "measurement"]
fn measures() {
    let home = |i: i32| (i % 25 * 100, i / 25 * 100);
    for players in [100, 500] {
        let mut tickets = ChunkTickets::new(10, 10);
        let start = std::time::Instant::now();
        for i in 0..players {
            tickets.add_player(pos(home(i).0, home(i).1));
        }
        settle(&mut tickets);
        let joined = start.elapsed().as_secs_f64() * 1e3;
        println!("entry of {players} players: {joined:.1} ms");
        let count = if players == 100 { 20 } else { 11 };
        let name = format!("{players} players, one one-chunk step each");
        measure(&name, &mut tickets, 5, count, |tickets, k| {
            for i in 0..players {
                let (x, z) = home(i);
                tickets.move_player(pos(x + k, z), pos(x + k + 1, z));
            }
        });
        let mut at = pos(5 + count, 0);
        let name = format!("{players} players, one teleport");
        measure(&name, &mut tickets, 5, 20, |tickets, k| {
            let to = pos(-1000 - 100 * k, -1000);
            tickets.move_player(at, to);
            at = to;
        });
        if players == 100 {
            let name = "view distance 10 -> 32, 100 players";
            measure(name, &mut tickets, 1, 5, |tickets, _| {
                tickets.set_view_distance(10);
                tickets.update();
                settle(tickets);
                tickets.set_view_distance(32);
            });
        }
    }
    // Players coming and going among forced chunks (`/forceload`).
    for (players, side) in [(1, 100), (25, 200)] {
        let mut tickets = ChunkTickets::new(10, 10);
        for x in 0..side {
            for z in 0..side {
                tickets.set_forced(pos(x, z), true);
            }
        }
        let home = |i: i32| (i % 5 * 40 + 20, i / 5 * 40 + 20);
        for i in 0..players {
            tickets.add_player(pos(home(i).0, home(i).1));
        }
        settle(&mut tickets);
        let name = format!("{players} in {side} x {side} forced, one step");
        measure(&name, &mut tickets, 4, 20, |tickets, k| {
            for i in 0..players {
                let (x, z) = home(i);
                tickets.move_player(pos(x + k % 2, z), pos(x + (k + 1) % 2, z));
            }
        });
    }
    let mut tickets = ChunkTickets::new(10, 10);
    tickets.add_player(pos(0, 0));
    tickets.update();
    let name = "view distance 10 -> 32 -> 10, 1 player";
    measure(name, &mut tickets, 10, 30, |tickets, _| {
        tickets.set_view_distance(32);
        tickets.update();
        settle(tickets);
        tickets.set_view_distance(10);
    });
}

/// 100 players 100 chunks apart from each other, `shift` chunks further.
fn spread_out(shift: i32) -> Vec<ChunkPos> {
    (0..100)
        .map(|i| pos(i % 10 * 100 + shift, i / 10 * 100))
        .collect()
}

/// Moves the players from `at` to `to`.
fn move_all(tickets: &mut ChunkTickets, at: &[ChunkPos], to: &[ChunkPos]) {
    for (&from, &to) in at.iter().zip(to) {
        tickets.move_player(from, to);
    }
}

/// Updates until rest and returns the number of updates.
fn settle(tickets: &mut ChunkTickets) -> usize {
    let mut updates = 0;
    while !tickets.is_settled() {
        tickets.update();
        updates += 1;
    }
    updates
}

/// A mass teleport is spread out (#355), but the first update serves every player, closest first,
/// and rest gives the levels of a single computation.
#[test]
fn a_mass_teleport_serves_the_nearest_first() {
    let (home, away) = (spread_out(0), spread_out(100_000));
    let mut tickets = ChunkTickets::new(10, 10);
    add_all(&mut tickets, &home);
    settle(&mut tickets);
    move_all(&mut tickets, &home, &away);
    // An entry being prepared in the middle of all this.
    let spawn = pos(50_000, 31);
    tickets.add_with_radius(TicketType::PLAYER_SPAWN, spawn, 3);
    let first = tickets.update();
    assert!(!tickets.is_settled(), "nothing was spread out");
    // The chunks with players come first, then those one chunk away from them, and so on.
    let players = first.iter().filter(|change| change.pos.x > 60_000);
    let heads: HashSet<_> = players.take(away.len()).map(|change| change.pos).collect();
    assert_eq!(heads, away.iter().copied().collect());
    for x in -3..=3 {
        for z in -3..=3 {
            let at = pos(spawn.x + x, spawn.z + z);
            assert!(tickets.levels(at).loading <= 33, "entry delayed at {at:?}");
        }
    }
    // The areas left, far from everyone, do not go before the areas joined. Simulation itself is
    // not spread out.
    let moved = |changes: &[LevelChange], x: fn(i32) -> bool| {
        let mut loading = changes.iter().filter(|c| c.old.loading != c.new.loading);
        loading.any(|c| x(c.pos.x))
    };
    let departed = |changes: &[LevelChange]| moved(changes, |x| x < 40_000);
    let arrived = |changes: &[LevelChange]| moved(changes, |x| x > 60_000);
    let mut left_started = departed(&first);
    while !tickets.is_settled() {
        let changes = tickets.update();
        assert!(
            !(left_started && arrived(&changes)),
            "the far one before the near one"
        );
        left_started |= departed(&changes);
    }
    let mut at_once = ChunkTickets::new(10, 10);
    add_all(&mut at_once, &away);
    at_once.add_with_radius(TicketType::PLAYER_SPAWN, spawn, 3);
    settle(&mut at_once);
    assert_eq!(snapshot(&tickets), snapshot(&at_once));
}

/// When the players' tiles alone exceed the budget, an entry being prepared is still served from
/// the first update, and simulation is never spread out.
#[test]
fn a_spread_update_still_serves_every_entry_and_all_of_the_simulation() {
    let crowd = |shift: i32| -> Vec<ChunkPos> {
        (0..300)
            .map(|i| pos(i % 20 * 100, i / 20 * 100 + shift))
            .collect()
    };
    let (home, away) = (crowd(0), crowd(100_000));
    // The entry square extends three chunks onto the neighboring tiles.
    let spawn = pos(200_002, 29);
    let mut tickets = ChunkTickets::new(10, 10);
    add_all(&mut tickets, &home);
    settle(&mut tickets);
    move_all(&mut tickets, &home, &away);
    tickets.add_with_radius(TicketType::PLAYER_SPAWN, spawn, 3);
    tickets.update();
    assert!(!tickets.is_settled(), "nothing was spread out");
    let late = (-3..=3)
        .flat_map(|x| (-3..=3).map(move |z| pos(spawn.x + x, spawn.z + z)))
        .filter(|&at| tickets.levels(at).loading > 33)
        .count();
    assert_eq!(late, 0, "entry chunks late");
    let mut at_once = ChunkTickets::new(10, 10);
    add_all(&mut at_once, &away);
    settle(&mut at_once);
    assert_eq!(snapshot(&tickets).1, snapshot(&at_once).1);
}

/// `None` goes after the largest distance `player_distance` returns, 63.
#[test]
fn the_farthest_known_distance_comes_before_none() {
    let mut tickets = ChunkTickets::new(2, 2);
    tickets.add_player(pos(95, 0));
    settle(&mut tickets);
    let (near, far) = (pos(32, 0), pos(-1000, 0));
    tickets.set_forced(far, true);
    tickets.set_forced(near, true);
    assert_eq!(tickets.player_distance(near), Some(63));
    assert_eq!(tickets.player_distance(far), None);
    let changes = tickets.update();
    let order = changes.iter().map(|change| change.pos);
    let order: Vec<_> = order.filter(|&at| at == near || at == far).collect();
    assert_eq!(order, [near, far]);
}

fn add_all(tickets: &mut ChunkTickets, at: &[ChunkPos]) {
    for &at in at {
        tickets.add_player(at);
    }
}

/// Even when teleports arrive faster than the spread work drains, each player's chunk is requested
/// at the following update, and is never released.
#[test]
fn nobody_waits_for_the_chunk_below_them() {
    let mut tickets = ChunkTickets::new(10, 10);
    let mut chunks = LoadedChunks::default();
    let mut at = spread_out(0);
    add_all(&mut tickets, &at);
    for round in 0..6 {
        chunks.follow(&tickets.update());
        for &player in &at {
            assert!(chunks.is_pending(player), "round {round}, {player:?}");
            assert_eq!(tickets.levels(player).loading, 31);
        }
        let to = spread_out(if round % 2 == 0 { 100_000 } else { 7 * round });
        move_all(&mut tickets, &at, &to);
        at = to;
    }
}

/// A single player is never spread out, even at the largest view distance.
#[test]
fn a_lone_player_is_never_deferred() {
    let mut tickets = ChunkTickets::new(32, 10);
    tickets.add_player(pos(0, 0));
    assert_eq!(settle(&mut tickets), 1);
    tickets.move_player(pos(0, 0), pos(1000, 1000));
    assert_eq!(settle(&mut tickets), 1);
}

/// The durations of the ticks following an event, until rest: per tick, in milliseconds, the player
/// movement, `update`, then the requests.
#[derive(Default)]
struct Events(Vec<Vec<[f64; 3]>>);

impl Events {
    /// The ticks as `Game::take_chunk_requests` does them, with the requested chunks arriving
    /// between two.
    fn run(
        &mut self,
        tickets: &mut ChunkTickets,
        chunks: &mut LoadedChunks,
        loaded: &Arc<LoadedChunk>,
        moves: impl FnOnce(&mut ChunkTickets),
    ) {
        let mut ticks = Vec::new();
        let mut start = Instant::now();
        moves(tickets);
        loop {
            let moved = Instant::now();
            let changes = tickets.update();
            let updated = Instant::now();
            chunks.follow(&changes);
            let requests = chunks.take_requests();
            drop((changes, chunks.take_unloaded()));
            let done = Instant::now();
            let ms = |from: Instant, to: Instant| (to - from).as_secs_f64() * 1e3;
            ticks.push([ms(start, moved), ms(moved, updated), ms(updated, done)]);
            for (at, wanted) in requests {
                if wanted {
                    chunks.insert(at, Ok(loaded.clone()));
                }
            }
            if tickets.is_settled() {
                break;
            }
            start = Instant::now();
        }
        self.0.push(ticks);
    }

    /// The worst tick of each event (median, p95, max), its breakdown, then the time and ticks
    /// until rest.
    fn report(&self, name: &str) {
        let rank = |mut values: Vec<f64>, percent: usize| {
            values.sort_unstable_by(f64::total_cmp);
            values[(values.len() - 1) * percent / 100]
        };
        let sum = |tick: &[f64; 3]| tick.iter().sum::<f64>();
        let worst: Vec<[f64; 3]> = self
            .0
            .iter()
            .filter_map(|ticks| {
                ticks
                    .iter()
                    .copied()
                    .max_by(|a, b| sum(a).total_cmp(&sum(b)))
            })
            .collect();
        let part = |i: usize| rank(worst.iter().map(|tick| tick[i]).collect(), 50);
        let worst_sums: Vec<f64> = worst.iter().map(sum).collect();
        let whole = |ticks: &Vec<[f64; 3]>| ticks.iter().map(sum).sum();
        println!(
            "{name:<28} worst tick p50 {:>7.3} p95 {:>7.3} max {:>7.3} (move {:.3}, update {:.3}, requests {:.3}); rest {:>7.3} ms in {} ticks; {} times",
            rank(worst_sums.clone(), 50),
            rank(worst_sums.clone(), 95),
            rank(worst_sums, 100),
            part(0),
            part(1),
            part(2),
            rank(self.0.iter().map(whole).collect(), 50),
            self.0.iter().map(Vec::len).max().unwrap_or(0),
            self.0.len(),
        );
    }
}

/// Mass arrivals and teleports (#355), in `docs/PERF.md`.
#[test]
#[ignore = "measurement"]
fn mass_moves() {
    let generator = FlatSettings::default_with(0).generator(0, 16, 1);
    let loaded = Arc::new(LoadedChunk::new(
        generator.generate(pos(0, 0)),
        Arc::new(generator.light(true)),
    ));
    type Home = fn(i32) -> (i32, i32);
    let cases: [(&str, i32, Home); 3] = [
        ("1 player", 1, |_| (0, 0)),
        ("100 grouped", 100, |i| (i % 10 / 5, i / 50)),
        ("100 scattered", 100, |i| (i % 10 * 100, i / 10 * 100)),
    ];
    for (name, players, home) in cases {
        let [mut arrivals, mut teleports, mut steps] = <[Events; 3]>::default();
        for _ in 0..8 {
            let mut tickets = ChunkTickets::new(10, 10);
            let mut chunks = LoadedChunks::default();
            let mut at: Vec<_> = (0..players).map(home).map(|(x, z)| pos(x, z)).collect();
            arrivals.run(&mut tickets, &mut chunks, &loaded, |tickets| {
                for &at in &at {
                    tickets.add_player(at);
                }
            });
            let mut jump = |events: &mut Events, at: &mut Vec<ChunkPos>, by: i32| {
                events.run(&mut tickets, &mut chunks, &loaded, |tickets| {
                    for at in at.iter_mut() {
                        let to = pos(at.x + by, at.z);
                        tickets.move_player(*at, to);
                        *at = to;
                    }
                });
            };
            for _ in 0..2 {
                jump(&mut teleports, &mut at, 100_000);
                jump(&mut teleports, &mut at, -100_000);
            }
            for _ in 0..8 {
                jump(&mut steps, &mut at, 1);
            }
        }
        arrivals.report(&format!("{name}, arrival"));
        teleports.report(&format!("{name}, teleport"));
        steps.report(&format!("{name}, one step"));
    }
}
