mod copper;
mod leaves;
mod melting;
mod speleothems;
mod vines;

use std::sync::Arc;
use std::time::Instant;

use blazerod_data::{Block, BlockState, properties};
use blazerod_world::ChunkPos;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::save::GameType;

use super::*;
use crate::collision::BlockView;
use crate::game::movement::tests::{FLOOR, advance, arrive, game_seeing, world_of};
use crate::loaded_chunks::LoadedChunk;
use crate::world_change::UPDATE_CLIENTS;

/// The first air above the stone of the flat world.
const Y: i32 = -60;

fn wart(age: u8) -> BlockState {
    let wart = Block::NETHER_WART.default_state();
    wart.set(properties::AGE, age).expect("age")
}

/// A floor of 16 by 16 warts, on soul sand, in the chunk of the player.
fn warts() -> Game {
    let cells = (0..256).flat_map(|i| {
        let [x, z] = [i % 16, i / 16];
        let soil = ([x, Y, z], Block::SOUL_SAND.default_state());
        [soil, ([x, Y + 1, z], wart(0))]
    });
    let edits: Vec<_> = cells.collect();
    world_of(GameType::Creative, &edits).0
}

fn grown(game: &Game) -> usize {
    let ages = (0..256).map(|i| game.chunks.block_state(i % 16, Y + 1, i / 16));
    ages.filter(|&state| state != Some(wart(0))).count()
}

/// From vanilla's `Level.getBlockRandomPos` with a mask of 15.
#[test]
fn positions_follow_the_generator_of_vanilla() {
    for (seed, expected) in [
        (
            0,
            [
                [7, 11, 12],
                [15, 14, 3],
                [4, 8, 6],
                [6, 5, 1],
                [9, 12, 1],
                [5, 0, 2],
            ],
        ),
        (
            12345,
            [
                [2, 11, 1],
                [15, 15, 15],
                [5, 9, 12],
                [8, 9, 2],
                [0, 7, 3],
                [9, 2, 7],
            ],
        ),
        (
            -2_000_000_000,
            [
                [7, 3, 13],
                [15, 6, 6],
                [4, 14, 15],
                [6, 8, 12],
                [9, 5, 2],
                [5, 11, 5],
            ],
        ),
    ] {
        let mut ticks = RandomTicks::new(seed);
        assert_eq!(std::array::from_fn(|_| ticks.next()), expected, "{seed}");
    }
}

#[test]
fn warts_grow_at_the_speed_of_the_game_rule() {
    let mut game = warts();
    game.set_random_tick_speed(0);
    for _ in 0..200 {
        game.tick();
    }
    assert_eq!(grown(&game), 0);
    game.set_random_tick_speed(3);
    for _ in 0..400 {
        game.tick();
    }
    // 3 draws in 4096 a tick, one in ten grows: about 7 of the 256 after 400 ticks.
    let slow = grown(&game);
    assert!((1..25).contains(&slow), "{slow}");
    game.set_random_tick_speed(u32::MAX);
    assert_eq!(game.random_tick_speed(), 4096);
    for _ in 0..300 {
        game.tick();
    }
    assert_eq!(grown(&game), 256);
}

#[test]
fn only_chunks_near_a_player_with_something_to_tick_are_ticked() {
    let mut game = game_seeing(8);
    arrive(&mut game, GameType::Creative, 1);
    game.tickets.set_simulation_distance(3);
    // Two warts in two sections of the chunk of the player, and one which is loaded but not
    // simulated.
    let at = [[0, Y + 1, 0], [0, Y + 40, 0], [6 * 16, Y + 1, 0]];
    let soil = Block::SOUL_SAND.default_state();
    let edits = at.map(|[x, y, z]| [([x, y - 1, z], soil), ([x, y, z], wart(0))]);
    // Grass keeps the lower section ticking, whatever the wart does.
    let grass = [([1, Y, 0], Block::GRASS_BLOCK.default_state())];
    advance(&mut game, &[edits.concat(), grass.to_vec()].concat());
    let age = |game: &Game, [x, y, z]: [i32; 3]| game.chunks.block_state(x, y, z);
    assert_eq!(game.chunks.ticking_at_random().count(), 2);
    game.set_random_tick_speed(4096);
    for _ in 0..300 {
        game.tick();
    }
    assert_eq!(age(&game, at[0]), Some(wart(3)));
    assert_eq!(age(&game, at[1]), Some(wart(3)));
    assert_eq!(age(&game, at[2]), Some(wart(0)));
    // A chunk with only grown warts is no longer asked about.
    let air = Block::AIR.default_state();
    game.chunks.change_block([1, Y, 0], air, UPDATE_CLIENTS);
    assert_eq!(game.chunks.ticking_at_random().count(), 1);
}

#[test]
fn a_chunk_without_its_neighbours_is_not_ticked() {
    let mut game = game_seeing(4);
    arrive(&mut game, GameType::Creative, 1);
    // Farmland with nothing on it, which turns to dirt at its first random tick.
    let layer = |block, height| Layer { height, block };
    let settings = FlatSettings {
        layers: vec![layer(Block::BEDROCK, 1), layer(Block::FARMLAND, 1)],
        biome: 0,
    };
    let generator = settings.generator(-64, 384, 1);
    let light = Arc::new(generator.light(true));
    let centre = ChunkPos { x: 0, z: 0 };
    let near = |at: &ChunkPos| at.x.abs() <= 1 && at.z.abs() <= 1;
    let mut waiting = Vec::new();
    for _ in 0..20 {
        for (pos, wanted) in game.take_chunk_requests() {
            if wanted {
                waiting.push(pos);
            }
        }
        game.tick();
    }
    assert!(waiting.iter().filter(|at| near(at)).count() == 9);
    let arrive = |game: &mut Game, pos| {
        let chunk = LoadedChunk::new(generator.generate(pos), light.clone());
        game.chunk_loaded(pos, Ok(Arc::new(chunk)));
    };
    let (last, others): (Vec<_>, Vec<_>) = waiting
        .into_iter()
        .filter(near)
        .partition(|&at| at == ChunkPos { x: 1, z: 1 });
    for pos in others {
        arrive(&mut game, pos);
    }
    game.set_random_tick_speed(4096);
    let farmland = |game: &Game| {
        let chunk = game.chunks.get(centre).expect("arrived");
        (0..256)
            .filter(|i| chunk.chunk.block(i % 16, -63, i / 16).block() == Block::FARMLAND)
            .count()
    };
    for _ in 0..50 {
        game.tick();
    }
    assert_eq!(farmland(&game), 256);
    for pos in last {
        arrive(&mut game, pos);
    }
    for _ in 0..50 {
        game.tick();
    }
    assert!(farmland(&game) < 256);
}

/// 100 players 100 chunks apart over a flat plain, view and simulation distance 10. Run with
/// `cargo test --release -p blazerod-game --lib random_ticks_of_100_players -- --ignored --nocapture`.
#[test]
#[ignore = "measurement, in release"]
fn random_ticks_of_100_players() {
    random_ticks_on(Block::GRASS_BLOCK);
}

/// The same with no block which ticks at random: what the precipitation alone costs.
#[test]
#[ignore = "measurement, in release"]
fn random_ticks_of_100_players_on_stone() {
    random_ticks_on(Block::STONE);
}

fn random_ticks_on(top: Block) {
    let mut game = game_seeing(10);
    for i in 0..100u32 {
        let id = arrive(&mut game, GameType::Creative, u128::from(i) + 1);
        let at = |n: u32| f64::from(n) * 1600.0 + 0.5;
        game.players.get_mut(&id).unwrap().player.position = [at(i % 10), FLOOR, at(i / 10)];
        game.update_view(id);
    }
    let layer = |block, height| Layer { height, block };
    let plains = vec![
        layer(Block::BEDROCK, 1),
        layer(Block::DIRT, 2),
        layer(top, 1),
    ];
    let settings = FlatSettings {
        layers: plains,
        biome: 0,
    };
    let generator = settings.generator(-64, 384, 1);
    let light = Arc::new(generator.light(true));
    let mut loaded = 0;
    for _ in 0..200 {
        for (pos, wanted) in game.take_chunk_requests() {
            if wanted {
                let chunk = LoadedChunk::new(generator.generate(pos), light.clone());
                game.chunk_loaded(pos, Ok(Arc::new(chunk)));
                loaded += 1;
            }
        }
        game.tick();
    }
    let ticking = game.chunks.ticking_at_random().count();
    println!("{loaded} chunks loaded, {ticking} with a block which ticks at random");
    for speed in [0, 3, 0, 3] {
        game.set_random_tick_speed(speed);
        let mut whole = Vec::new();
        let mut alone = Vec::new();
        for _ in 0..600 {
            let start = Instant::now();
            game.tick();
            whole.push(start.elapsed().as_secs_f64() * 1000.0);
            let start = Instant::now();
            game.tick_random();
            alone.push(start.elapsed().as_secs_f64() * 1000.0);
            let ids: Vec<i32> = game.players.keys().copied().collect();
            for id in ids {
                game.take_out(id);
            }
        }
        for (name, times) in [("tick", &mut whole), ("random ticks alone", &mut alone)] {
            times.sort_by(f64::total_cmp);
            let (p50, p99) = (times[300], times[594]);
            println!("speed {speed}, {name}: p50 {p50:.3} ms, p99 {p99:.3} ms");
        }
    }
}

/// A shoot becomes a stalk which grows to at most 16 blocks and stops by itself.
#[test]
fn bamboo_grows_to_its_height_and_stops() {
    let shoot = Block::BAMBOO_SAPLING.default_state();
    let edits = [
        ([8, Y, 8], Block::DIRT.default_state()),
        ([8, Y + 1, 8], shoot),
    ];
    let mut game = world_of(GameType::Creative, &edits).0;
    game.set_random_tick_speed(4096);
    for _ in 0..300 {
        game.tick();
    }
    let block = |y| game.chunks.block_state(8, Y + y, 8).unwrap();
    let height = (1..30)
        .take_while(|&y| block(y).block() == Block::BAMBOO)
        .count() as i32;
    assert!((11..=16).contains(&height), "{height}");
    let top = block(height);
    assert_eq!(top.get(properties::STAGE), Some(1));
    assert_eq!(top.get(properties::LEAVES), Some(properties::Leaves::Large));
    assert_eq!(
        block(1).get(properties::LEAVES),
        Some(properties::Leaves::None)
    );
    assert!(!block(1).random_ticks() || block(1).get(properties::STAGE) == Some(0));
}

/// Under a roof and on a plant which stands on its soil, a young flower puts out at least one
/// flower beside it: each is heard.
#[test]
fn every_flower_a_chorus_branches_into_is_heard() {
    use blazerod_protocol::play::Clientbound;
    let soil = [8, -60, 8];
    let at = [8, -58, 8];
    let flower = Block::CHORUS_FLOWER.default_state();
    let edits = [
        (soil, Block::END_STONE.default_state()),
        ([8, -59, 8], Block::CHORUS_PLANT.default_state()),
        (at, flower),
        ([8, -56, 8], Block::STONE.default_state()),
    ];
    let (mut game, id) = world_of(GameType::Creative, &edits);
    game.set_random_tick_speed(0);
    game.players.get_mut(&id).expect("player").out.clear();
    game.random_tick(at, flower);
    let beside = [[7, 8], [9, 8], [8, 7], [8, 9]]
        .into_iter()
        .filter(|&[x, z]| {
            let state = game.chunks.block_state(x, -58, z).expect("loaded");
            state.block() == Block::CHORUS_FLOWER
        });
    let branches = beside.count();
    assert!(branches > 0);
    let heard: Vec<i32> = game.players[&id]
        .out
        .iter()
        .filter_map(|out| match out {
            crate::game::Out::Packet(body) => match Clientbound::decode(body) {
                Ok(Clientbound::LevelEvent(sent)) => Some(sent.event),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(heard, vec![1033; branches]);
}

/// `placeGrownFlower` and `placeDeadFlower` are heard, and the plant takes the flower's place.
#[test]
fn a_chorus_flower_is_heard_as_it_grows_and_as_it_dies() {
    use blazerod_protocol::play::Clientbound;
    let soil = [8, -60, 8];
    let at = [8, -59, 8];
    for (age, roofed, event) in [(0, false, 1033), (4, false, 1033), (4, true, 1034)] {
        let flower = Block::CHORUS_FLOWER.default_state();
        let flower = flower.set(properties::AGE, age).expect("age");
        let mut edits = vec![(soil, Block::END_STONE.default_state()), (at, flower)];
        // Nothing to grow up into: the oldest flower dies where it is.
        if roofed {
            edits.push(([8, -57, 8], Block::STONE.default_state()));
        }
        let (mut game, id) = world_of(GameType::Creative, &edits);
        game.set_random_tick_speed(0);
        game.players.get_mut(&id).expect("player").out.clear();
        game.random_tick(at, flower);
        let state = |y| game.chunks.block_state(8, y, 8).expect("loaded");
        if roofed {
            assert_eq!(state(-59).get(properties::AGE), Some(5));
        } else {
            assert_eq!(state(-59).block(), Block::CHORUS_PLANT, "{age}");
            assert_eq!(state(-59).get(properties::UP), Some(true), "{age}");
            assert_eq!(state(-58).block(), Block::CHORUS_FLOWER, "{age}");
        }
        let heard: Vec<i32> = game.players[&id]
            .out
            .iter()
            .filter_map(|out| match out {
                crate::game::Out::Packet(body) => match Clientbound::decode(body) {
                    Ok(Clientbound::LevelEvent(sent)) => Some(sent.event),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(heard, [event], "{age}");
    }
}

/// Without the game rule `spread_vines` a vine stays alone.
#[test]
fn vines_spread_only_with_their_rule() {
    let vine = Block::VINE.default_state();
    let vine = vine.set(properties::NORTH, true).expect("north");
    for spread in [false, true] {
        // A wall of stone behind the vine, and room under it.
        let wall = (-3..=3).flat_map(|x| {
            let stone = Block::STONE.default_state();
            (1..=6).map(move |y| ([8 + x, Y + y, 7], stone))
        });
        let mut edits: Vec<_> = wall.collect();
        edits.push(([8, Y + 4, 8], vine));
        let mut game = world_of(GameType::Creative, &edits).0;
        game.set_vine_spread(spread);
        game.set_random_tick_speed(4096);
        for _ in 0..100 {
            game.tick();
        }
        let cells = (-3..=3).flat_map(|x| (1..=6).map(move |y| [8 + x, Y + y, 8]));
        let vines = cells.filter(|&[x, y, z]| {
            let state = game.chunks.block_state(x, y, z).unwrap();
            state.block() == Block::VINE
        });
        let vines = vines.count();
        assert_eq!(vines > 1, spread, "{vines}");
    }
}

#[test]
fn grass_stops_spreading_when_the_light_of_the_evening_falls_under_9() {
    let (mut game, _) = world_of(GameType::Creative, &[]);
    let (grass, dirt) = ([8, -60, 8], [9, -60, 8]);
    let grass_state = Block::GRASS_BLOCK.default_state();
    game.chunks.change_block(grass, grass_state, UPDATE_CLIENTS);
    // The tick at which the sky loses its seventh level of light is 13015.
    for (time, spreads) in [(13_020, false), (18_000, false), (13_000, true)] {
        game.set_day_time(time);
        game.chunks
            .change_block(dirt, Block::DIRT.default_state(), UPDATE_CLIENTS);
        for _ in 0..200 {
            game.random_tick(grass, grass_state);
        }
        let there = game.chunks.block_state(dirt[0], dirt[1], dirt[2]);
        let there = there.expect("loaded").block();
        assert_eq!(there == Block::GRASS_BLOCK, spreads, "{time}");
    }
}

/// Until the last mark of a chunk is done, nothing in it ticks at random and nothing spawns.
#[test]
fn a_chunk_with_marks_left_is_neither_ticked_at_random_nor_spawned_in() {
    let (mut game, _) = world_of(GameType::Creative, &[]);
    // The round of spawning looks at no chunk when nothing may spawn.
    crate::game::tests::wild(&mut game);
    let pos = ChunkPos { x: 0, z: 0 };
    let farmland = Block::FARMLAND.default_state();
    let chunk =
        crate::post_processing::tests::with_marks(pos, &[([3, -60, 3], farmland)], &[[0, -59, 0]]);
    game.chunks.want(pos, false);
    game.chunks.want(pos, true);
    game.chunk_loaded(pos, Ok(chunk));
    game.set_random_tick_speed(4096);
    let at = |game: &Game| game.chunks.block_state(3, -60, 3);
    for _ in 0..20 {
        game.tick_random();
    }
    assert_eq!(at(&game), Some(farmland));
    let spawns = game.spawn_round().chunks;
    assert!(!spawns.contains(&pos));
    assert!(spawns.contains(&ChunkPos { x: 1, z: 0 }));

    game.post_process_chunks();
    for _ in 0..20 {
        game.tick_random();
    }
    assert_eq!(at(&game), Some(Block::DIRT.default_state()));
    assert!(game.spawn_round().chunks.contains(&pos));
}
