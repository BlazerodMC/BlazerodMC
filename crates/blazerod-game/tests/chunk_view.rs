//! Chunk view and sending, against the outputs of vanilla 26.4.1.
//!
//! The constants come from a Java program outside the repository that plays the same operations in
//! `ChunkMap.updateChunkTracking` and `PlayerChunkSender`. At equal distance, vanilla follows the
//! order of its collections; the program checks its distances then substitutes the tie-break by `x`
//! then `z` (`docs/ARCHITECTURE.md`). One operation per step: `T x z distance view-distance
//! alive`, `B x z` (a send tick), `A rate`, `L` (the player leaves the world), `xN` repeats it.

use std::sync::Arc;

use blazerod_game::chunk_view::{ChunkView, player_view_distance};
use blazerod_game::loaded_chunks::{LoadedChunk, LoadedChunks};
use blazerod_game::player_chunks::{PlayerChunks, ViewChange};
use blazerod_world::ChunkPos;
use blazerod_world::flat::FlatSettings;

/// Makes the chunks of a view arrive: what loading does on the server.
fn load(chunks: &mut LoadedChunks, center: ChunkPos, distance: i32) {
    let generator = FlatSettings::default_with(0).generator(-64, 384, 64);
    let light = Arc::new(generator.light(true));
    let view = ChunkView { center, distance };
    ChunkView::difference(None, Some(view), |pos, _| {
        chunks.want(pos, true);
        let chunk = LoadedChunk::new(generator.generate(pos), light.clone());
        chunks.insert(pos, Ok(Arc::new(chunk)));
    });
}

/// Follows the player, with the chunks of their view ready.
fn track(
    player: &mut PlayerChunks,
    center: ChunkPos,
    requested: i32,
    server: i32,
    alive: bool,
    chunks: &mut LoadedChunks,
) -> ViewChange {
    load(chunks, center, player_view_distance(requested, server));
    player.track(center, requested, server, alive)
}

fn pos(x: i32, z: i32) -> ChunkPos {
    ChunkPos { x, z }
}

/// FNV-1a.
fn fnv(bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The requested packets, one per element: `O` center, `D` forget, `S` batch start, `C` chunk, `F`
/// batch end.
fn run(script: &str) -> Vec<String> {
    let (mut chunks, mut player) = (LoadedChunks::default(), PlayerChunks::default());
    let mut sent = Vec::new();
    for step in script.split([';', '\n']) {
        let mut words: Vec<&str> = step.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        let repeat = words.last().and_then(|word| word.strip_prefix('x'));
        let repeat: usize = repeat.map_or(1, |n| n.parse().unwrap());
        words.truncate(if words[0] == "A" { 2 } else { 6 });
        let n = |i: usize| words[i].parse::<i32>().unwrap();
        for _ in 0..repeat {
            match words[0] {
                "T" => {
                    let alive = n(5) != 0;
                    let at = pos(n(1), n(2));
                    let change = track(&mut player, at, n(3), n(4), alive, &mut chunks);
                    sent.extend(change.center.map(|p| format!("O {} {}", p.x, p.z)));
                    sent.extend(change.forget.iter().map(|p| format!("D {} {}", p.x, p.z)));
                }
                "B" => {
                    let batch = player.next_batch(pos(n(1), n(2)), &chunks);
                    if !batch.is_empty() {
                        sent.push("S".into());
                        sent.extend(batch.iter().map(|loaded| {
                            let p = loaded.chunk.pos();
                            format!("C {} {}", p.x, p.z)
                        }));
                        sent.push(format!("F {}", batch.len()));
                    }
                }
                "A" => player.batch_received(words[1].parse().unwrap()),
                "L" => player.leave(),
                other => panic!("{other}"),
            }
        }
    }
    sent
}

/// Joins at distance 2 (chunk 0, 0 and ties included), requested rate, two steps, then leave:
/// packet by packet.
#[test]
fn packets_match_vanilla() {
    const SCRIPT: &str = "
T 0 0 2 10 1
B 0 0
B 0 0
A 3.5
B 0 0 x2
T 1 1 2 10 1
A 64
B 1 1 x3
T 2 1 2 10 1
L
";
    const EXPECTED: &str = "\
    O 0 0;S;C 0 0;C -1 0;C 0 -1;C 0 1;C 1 0;C -1 -1;C -1 1;C 1 -1;C 1 1;F 9;S;C -2 0;\
    C 0 -2;C 0 2;F 3;S;C 2 0;C -2 -1;C -2 1;F 3;O 1 1;S;C 1 2;C 2 1;C 2 2;C 1 3;C 3 1;\
    C -1 2;C 0 3;C 2 -1;C 2 3;C 3 0;C 3 2;C -1 3;C 3 -1;C 3 3;C 1 -2;C 1 4;C 4 1;C -2 2;\
    C 0 4;C 2 -2;C 2 4;C 4 0;C 4 2;C -2 3;C -1 -2;C -1 4;C 3 -2;C 3 4;C 4 -1;C 4 3;\
    C -2 -2;C -2 4;C 4 -2;C 4 4;F 34;O 2 1;D -2 -2;D -2 -1;D -2 0;D -2 1;D -2 2;D -2 3;\
    D -2 4;\
    ";
    let expected: Vec<&str> = EXPECTED
        .split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    assert_eq!(run(SCRIPT), expected);
}

/// Distances up to 32 and out of bounds, non-finite rates, dead player, teleport: the hash (FNV-1a)
/// of vanilla's 3,096 packets.
#[test]
fn long_session_matches_vanilla() {
    const SCRIPT: &str = "
T 3 -2 10 10 1; B 3 -2 x2; A 25; B 3 -2 x12; A 7.5 x4; T 4 -2 10 10 1; T 5 -1 10 10 1; B 5 -1 x3
T 1 1 12 10 1; A NaN; B 1 1 x3; A Infinity x6; B 1 1 x3; T 0 0 127 32 1; B 0 0 x8; A 40 x8; B 2 -3 x8
T 14 9 10 32 1; A -Infinity; B 14 9; A 64; B 14 9 x10; A 33 x3; T 14 9 -128 32 1; B 14 9 x3
T 500 500 8 6 1; A 5 x4; B 500 500 x9; T 501 500 8 6 0; T 500 501 8 40 1; B 500 501 x2; L; T 0 0 10 10 1; A 50 x10; B 0 0 x12
";
    let sent = run(SCRIPT);
    let count = |kind: char| sent.iter().filter(|p| p.starts_with(kind)).count();
    assert_eq!(
        (sent.len(), count('C'), count('D'), count('F')),
        (3096, 1748, 1240, 49)
    );
    let hash = sent
        .iter()
        .flat_map(|p| p.bytes().chain(*b";"))
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    assert_eq!(hash, 0x87d2_6b9c_34cb_1fb7);
}

#[test]
fn view_distance_bounds() {
    for (requested, server, expected) in [
        (-128, 10, 2),
        (2, 10, 2),
        (3, 10, 3),
        (11, 10, 10),
        (12, 1, 2),
        (12, 3, 3),
        (127, 32, 32),
        (127, 33, 32),
    ] {
        let got = player_view_distance(requested, server);
        assert_eq!(got, expected, "{requested} {server}");
    }
}

#[test]
fn view_has_rounded_corners_and_a_neighbour_ring() {
    let view = ChunkView {
        center: pos(0, 0),
        distance: 10,
    };
    // 2 of border, then the squared distance strictly under 100.
    assert!(view.contains(pos(11, 0)) && !view.contains(pos(12, 0)));
    assert!(view.contains(pos(-11, 6)) && !view.contains(pos(-11, -7)));
    assert!(view.contains(pos(9, 9)) && !view.contains(pos(10, 9)));
}

/// Two views of distance 2 that just touch or not at all, on all four sides: the leaving chunks in
/// the order of `ChunkTrackingView.difference`, that of the forget packets, as a hash; the entering
/// ones, whose order is not observable, each once.
#[test]
fn difference_order_matches_vanilla() {
    let view = |center| ChunkView {
        center,
        distance: 2,
    };
    let old = view(pos(0, 0));
    for (to, expected) in [
        ((6, 1), 0xa006_b0e9_8b08_95db),
        ((-6, 1), 0xac06_eca0_211a_56f1),
        ((1, 6), 0x8a2b_1995_8412_3091),
        ((1, -6), 0xd03d_4d33_849c_95c7),
        ((7, 1), 0x2c51_9fc3_2771_cdbe),
        ((-7, 1), 0x2c51_9fc3_2771_cdbe),
        ((1, 7), 0x2c51_9fc3_2771_cdbe),
        ((1, -7), 0x2c51_9fc3_2771_cdbe_u64),
    ] {
        let new = view(pos(to.0, to.1));
        let (mut gone, mut entered) = (String::new(), Vec::new());
        ChunkView::difference(Some(old), Some(new), |p, enters| {
            if enters {
                entered.push((p.x, p.z));
            } else {
                gone += &format!("{},{};", p.x, p.z);
            }
        });
        assert_eq!(fnv(gone.bytes()), expected, "{to:?}");
        entered.sort_unstable();
        let all: Vec<(i32, i32)> = (-20..=20)
            .flat_map(|x| (-20..=20).map(move |z| (x, z)))
            .filter(|&(x, z)| new.contains(pos(x, z)) && !old.contains(pos(x, z)))
            .collect();
        assert_eq!(entered, all, "{to:?}");
    }
}

/// Vanilla sends no forget to a dead player.
#[test]
fn dead_players_get_no_forget() {
    for (alive, forgets) in [(true, true), (false, false)] {
        let mut chunks = LoadedChunks::default();
        let mut player = PlayerChunks::default();
        track(&mut player, pos(0, 0), 2, 2, true, &mut chunks);
        while !player.next_batch(pos(0, 0), &chunks).is_empty() {
            player.batch_received(64.0);
        }
        let change = track(&mut player, pos(1, 0), 2, 2, alive, &mut chunks);
        assert_eq!(!change.forget.is_empty(), forgets);
    }
}

fn view_count(distance: i32) -> usize {
    let mut count = 0;
    let view = ChunkView {
        center: pos(0, 0),
        distance,
    };
    ChunkView::difference(None, Some(view), |_, _| count += 1);
    count
}

/// A batch does not exceed the quota when a single chunk too many remains.
#[test]
fn batch_stops_one_short() {
    let mut chunks = LoadedChunks::default();
    let mut player = PlayerChunks::default();
    track(&mut player, pos(0, 0), 2, 2, true, &mut chunks);
    let rest = view_count(2) - player.next_batch(pos(0, 0), &chunks).len();
    player.batch_received((rest - 1) as f32);
    assert_eq!(player.next_batch(pos(0, 0), &chunks).len(), rest - 1);
}

/// Centers at the limits of an `int` (a player loaded by vanilla is bounded to 30,000,512 blocks,
/// that is chunk 1,875,032): neither overflow nor long loop.
#[test]
fn extreme_positions_are_supported() {
    let mut chunks = LoadedChunks::default();
    let mut player = PlayerChunks::default();
    let far = [1_875_032, -1_875_032, i32::MAX, i32::MIN, i32::MAX - 1];
    for (x, z) in far
        .into_iter()
        .flat_map(|x| far.map(|z| (x, z)))
        .chain([(0, 0)])
    {
        for step in [0, -1] {
            let center = pos(x.saturating_add(step), z);
            track(&mut player, center, 32, 32, true, &mut chunks);
            assert!(!player.next_batch(center, &chunks).is_empty());
            player.batch_received(64.0);
        }
    }
    player.leave();
    assert!(player.next_batch(pos(0, 0), &chunks).is_empty());
}

/// A chunk whose neighbors are not lit is not sent, until they are.
#[test]
fn a_chunk_not_yet_sendable_waits() {
    let mut chunks = LoadedChunks::default();
    load(&mut chunks, pos(0, 0), 2);
    let mut player = PlayerChunks::default();
    player.track(pos(0, 0), 2, 10, true);
    let held = chunks.get(pos(0, 0)).unwrap().clone();
    chunks.lit(pos(0, 0), Ok(held.clone()), false, false);
    let mut sent = Vec::new();
    loop {
        let batch = player.next_batch(pos(0, 0), &chunks);
        if batch.is_empty() {
            break;
        }
        sent.extend(batch.iter().map(|c| c.chunk.pos()));
        player.batch_received(64.0);
    }
    assert!(!sent.is_empty() && !sent.contains(&pos(0, 0)));
    chunks.lit(pos(0, 0), Ok(held), true, false);
    let late = player.next_batch(pos(0, 0), &chunks);
    assert_eq!(late[0].chunk.pos(), pos(0, 0));
}

/// Far from the view, the distance overflows as an `int`: from chunk 65,536, 0, the square of
/// 65,533 is negative, and chunk 3, 0 goes before all the others.
#[test]
fn batch_distance_wraps_like_java() {
    let mut chunks = LoadedChunks::default();
    let mut player = PlayerChunks::default();
    track(&mut player, pos(0, 0), 2, 2, true, &mut chunks);
    let batch = player.next_batch(pos(65_536, 0), &chunks);
    assert_eq!(batch[0].chunk.pos(), pos(3, 0));
}

/// A chunk not yet arrived does not stop the others, and goes out when it arrives; two players
/// receive the same one.
#[test]
fn a_chunk_not_there_yet_waits_alone() {
    let mut chunks = LoadedChunks::default();
    load(&mut chunks, pos(0, 0), 2);
    chunks.want(pos(0, 0), false);
    chunks.want(pos(0, 0), true);
    let (mut a, mut b) = (PlayerChunks::default(), PlayerChunks::default());
    a.track(pos(0, 0), 2, 10, true);
    b.track(pos(0, 0), 2, 10, true);
    let batch = a.next_batch(pos(0, 0), &chunks);
    assert_eq!(batch.len(), 9);
    assert!(batch.iter().all(|c| c.chunk.pos() != pos(0, 0)));
    assert!(Arc::ptr_eq(&batch[0], &b.next_batch(pos(0, 0), &chunks)[0]));
    assert!(!a.is_tracked(pos(0, 0)));
    a.batch_received(64.0);
    while !a.next_batch(pos(0, 0), &chunks).is_empty() {
        a.batch_received(64.0);
    }
    load(&mut chunks, pos(0, 0), 2);
    let late = a.next_batch(pos(0, 0), &chunks);
    assert_eq!(
        late.iter().map(|c| c.chunk.pos()).collect::<Vec<_>>(),
        [pos(0, 0)]
    );
    assert!(a.is_tracked(pos(0, 0)));
}

/// Requests follow what is wanted; an abandoned or duplicate result is ignored.
#[test]
fn requests_follow_what_is_wanted() {
    let mut chunks = LoadedChunks::default();
    let at = pos(1, 2);
    chunks.want(at, true);
    chunks.want(at, true);
    assert_eq!(chunks.take_requests(), [(at, true)]);
    assert!(chunks.is_pending(at));
    chunks.want(at, false);
    assert_eq!(chunks.take_requests(), [(at, false)]);
    chunks.insert(at, Err("late".into()));
    assert!(chunks.is_empty() && chunks.failure(at).is_none());
    chunks.want(at, true);
    chunks.insert(at, Err("first".into()));
    chunks.insert(at, Err("second".into()));
    assert_eq!(&**chunks.failure(at).unwrap(), "first");
    assert!(!chunks.is_pending(at) && chunks.get(at).is_none());
    chunks.take_requests();
    // Arrived, it is released all the same: the light thread holds it.
    chunks.want(at, false);
    assert_eq!(chunks.take_requests(), [(at, false)]);
    assert!(chunks.is_empty());
}

#[test]
fn one_batch_before_the_first_ack_then_ten() {
    let mut chunks = LoadedChunks::default();
    let mut player = PlayerChunks::default();
    track(&mut player, pos(0, 0), 32, 32, true, &mut chunks);
    let batches = |player: &mut PlayerChunks| {
        (0..20)
            .filter(|_| !player.next_batch(pos(0, 0), &chunks).is_empty())
            .count()
    };
    assert_eq!(batches(&mut player), 1);
    // No batch pending after the acknowledgment: ten go out, and one more per acknowledgment.
    player.batch_received(9.0);
    assert_eq!(batches(&mut player), 10);
    player.batch_received(9.0);
    assert_eq!(batches(&mut player), 1);
}

/// The size of successive batches, the first acknowledgment requesting `rate`.
fn sizes(rate: f32) -> [usize; 3] {
    let mut chunks = LoadedChunks::default();
    let mut player = PlayerChunks::default();
    track(&mut player, pos(0, 0), 32, 32, true, &mut chunks);
    player.next_batch(pos(0, 0), &chunks);
    player.batch_received(rate);
    let mut next = || player.next_batch(pos(0, 0), &chunks).len();
    [next(), next(), next()]
}

#[test]
fn client_rate_is_bounded() {
    // The quota restarts from 1 after the acknowledgment, then caps at the rate.
    for (rate, size) in [(9.0, 9), (64.0, 64), (65.0, 64), (f32::INFINITY, 64)] {
        assert_eq!(sizes(rate), [size; 3], "{rate}");
    }
    assert_eq!(sizes(1.5), [1, 1, 1]);
    // Under 1 chunk per tick, the first goes out immediately, then the quota fills up.
    for rate in [f32::NAN, 0.0, -1.0, f32::NEG_INFINITY] {
        assert_eq!(sizes(rate), [1, 0, 0], "{rate}");
    }
}

/// At 0.01 chunk per tick, it takes a hundred ticks for the next one.
#[test]
fn slowest_rate_is_one_hundredth() {
    let mut chunks = LoadedChunks::default();
    let mut player = PlayerChunks::default();
    track(&mut player, pos(0, 0), 2, 2, true, &mut chunks);
    player.next_batch(pos(0, 0), &chunks);
    player.batch_received(f32::NAN);
    assert_eq!(player.next_batch(pos(0, 0), &chunks).len(), 1);
    let wait = (1..200).find(|_| !player.next_batch(pos(0, 0), &chunks).is_empty());
    assert!(matches!(wait, Some(100..=101)), "{wait:?}");
}

/// Cost for 100 players at distance 10 (`docs/PERF.md`): `cargo test --release -p blazerod-game
/// --test chunk_view -- --ignored --nocapture`.
#[test]
#[ignore = "measurement"]
fn cost_of_a_hundred_players() {
    use std::time::Instant;

    for (name, spacing) in [("grouped", 0), ("scattered", 1000)] {
        let mut chunks = LoadedChunks::default();
        let mut players: Vec<(PlayerChunks, ChunkPos)> = (0..100)
            .map(|i| (PlayerChunks::default(), pos(i * spacing, 0)))
            .collect();
        let start = Instant::now();
        for (player, at) in &mut players {
            track(player, *at, 10, 10, true, &mut chunks);
        }
        println!(
            "{name}: entry {:?}, {} chunks",
            start.elapsed(),
            chunks.len()
        );

        // One tick: the view then each one's batch, with the client acknowledging immediately at
        // 25.
        let mut tick = |step: i32| {
            let mut sent = 0;
            for (player, at) in &mut players {
                at.x += step;
                player.track(*at, 10, 10, true);
                let batch = player.next_batch(*at, &chunks).len();
                if batch != 0 {
                    player.batch_received(25.0);
                }
                sent += batch;
            }
            sent
        };
        // While walking, the discovered chunks do not arrive: only the view and the sorting count.
        let start = Instant::now();
        let (mut ticks, mut sent) = (0, 0);
        loop {
            let batch = tick(0);
            if batch == 0 {
                break;
            }
            (ticks, sent) = (ticks + 1, sent + batch);
        }
        let each = start.elapsed() / ticks;
        println!("{name}: first send, {sent} chunks in {ticks} ticks of {each:?}");
        for (label, step) in [("still", 0), ("walking, one chunk per tick", 1)] {
            let mut times: Vec<_> = (0..1000)
                .map(|_| {
                    let start = Instant::now();
                    std::hint::black_box(tick(step));
                    start.elapsed()
                })
                .collect();
            times.sort_unstable();
            println!(
                "{name}, {label}: p50 {:?}, p99 {:?}",
                times[500], times[990]
            );
        }
    }
}
