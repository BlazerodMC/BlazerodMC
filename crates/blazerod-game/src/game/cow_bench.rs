//! What a tick of many cows costs, to be run in release:
//! `cargo test --release -p blazerod-game --lib cow_bench -- --ignored --nocapture --test-threads=1`

use std::time::Instant;

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_worldgen::random::LegacyRandom;

use super::entity_files::EntityJob;
use super::tests::{advance, game_with, join};
use super::{Game, Out};

/// A game of cows: `spread` over a square of one for nine blocks, else in a pen of 24 by 24.
/// `players` stand on a grid over the cows.
fn herd(cows: usize, spread: bool, players: u128) -> (Game, Vec<i32>) {
    let mut game = game_with(|rules| rules.view_distance = 10);
    game.entities.random = LegacyRandom::new(819);
    let ids: Vec<i32> = (1..=players).map(|uuid| join(&mut game, uuid)).collect();
    for _ in 0..40 {
        advance(&mut game);
        for job in game.take_entity_jobs() {
            if let EntityJob::Read { pos, request } = job {
                game.entities_read(pos, request, Vec::new());
            }
        }
    }
    let side = (cows as f64).sqrt().ceil() as usize;
    let half = side as f64 * 3.0 / 2.0;
    let across = (players as f64).sqrt() as u128;
    if across > 1 {
        for at in 0..players {
            let place = |i: u128| (i as f64 + 0.5) / across as f64 * 2.0 * half - half;
            let (x, z) = (place(at % across), place(at / across));
            game.run_console(&format!("tp p{} {x:.1} -60 {z:.1}", at + 1), false);
        }
    }
    if !spread {
        for fence in [
            "fill -13 -60 -13 13 -60 -13",
            "fill -13 -60 13 13 -60 13",
            "fill -13 -60 -13 -13 -60 13",
            "fill 13 -60 -13 13 -60 13",
        ] {
            game.run_console(&format!("{fence} oak_fence"), false);
        }
    }
    for at in 0..cows {
        let (x, z) = if spread {
            (
                (at % side) as f64 * 3.0 - half,
                (at / side) as f64 * 3.0 - half,
            )
        } else {
            (
                (at % side) as f64 / side as f64 * 24.0 - 12.0,
                (at / side) as f64 / side as f64 * 24.0 - 12.0,
            )
        };
        let line = format!("summon cow {x:.2} -60 {z:.2}");
        game.run_console(&line, false);
    }
    assert_eq!(game.mobs().len(), cows, "all summoned");
    for _ in 0..200 {
        tick(&mut game, &ids);
    }
    (game, ids)
}

/// One tick of the entities: its time in ms, and the packets and bytes each player is sent.
fn tick(game: &mut Game, players: &[i32]) -> (f64, usize, usize) {
    let start = Instant::now();
    game.tick_entities();
    let time = start.elapsed().as_secs_f64() * 1e3;
    let (mut packets, mut bytes) = (0, 0);
    for &player in players {
        for out in game.take_out(player) {
            if let Out::Packet(body) = out {
                packets += 1;
                bytes += body.len();
            }
        }
    }
    game.time += 1;
    (time, packets, bytes)
}

fn measure(what: &str, game: &mut Game, players: &[i32], ticks: usize) {
    let all: Vec<_> = (0..ticks).map(|_| tick(game, players)).collect();
    let mut times: Vec<f64> = all.iter().map(|t| t.0).collect();
    times.sort_unstable_by(f64::total_cmp);
    let mean = times.iter().sum::<f64>() / ticks as f64;
    let packets = all.iter().map(|t| t.1).sum::<usize>() / ticks;
    let bytes = all.iter().map(|t| t.2).sum::<usize>() / ticks;
    println!(
        "{what}: median {:.3} ms, mean {mean:.3}, p95 {:.3}, worst {:.3}, {packets} packets and {} KiB a tick, {} cows",
        times[ticks / 2],
        times[ticks * 95 / 100],
        times[ticks - 1],
        bytes / 1024,
        game.mobs().len(),
    );
}

/// A hundred cows hit at once by the first player, then the ticks while they run.
fn frighten(what: &str, game: &mut Game, players: &[i32]) {
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    let hit: Vec<i32> = game.mobs().iter().map(|mob| mob.id).take(100).collect();
    for id in hit {
        assert!(game.hurt_mob(id, kind, 1.0, Some(players[0])));
    }
    measure(what, game, players, 100);
}

#[test]
#[ignore = "a measurement"]
fn cow_bench() {
    let only = std::env::var("COWS").ok();
    for (cows, spread, players) in [
        (200, true, 1),
        (1000, true, 1),
        (3000, true, 1),
        (200, false, 1),
        (1000, false, 1),
        (3000, false, 1),
        (1000, true, 16),
        (3000, true, 16),
    ] {
        let name = format!(
            "{cows} {}, {players} player(s)",
            if spread { "spread" } else { "penned" }
        );
        if only
            .as_ref()
            .is_some_and(|only| !name.starts_with(only.as_str()))
        {
            continue;
        }
        let (mut game, ids) = herd(cows, spread, players);
        measure(&name, &mut game, &ids, 600);
        frighten(&format!("{name}, 100 hit"), &mut game, &ids);
    }
}
