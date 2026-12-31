use std::sync::Arc;

use blazerod_data::{Block, EntityType, synced};
use blazerod_world::ChunkPos;
use blazerod_world::flat::{FlatSettings, Layer};

use super::*;
use crate::game::tests::{game_with, join};
use crate::loaded_chunks::LoadedChunk;
use crate::mob::SLIME;

/// Every chunk of the squares of `chunks.txt`, which vanilla's own class filled.
#[test]
fn the_slime_chunks_are_vanillas() {
    let mut asked = 0;
    let lines = include_str!("chunks.txt").lines();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let mut words = line.split(' ');
        let seed: i64 = words.next().unwrap().parse().unwrap();
        for square in words {
            let mut parts = square.splitn(4, ',');
            let [x, z, side] = std::array::from_fn(|_| {
                let part = parts.next().unwrap();
                part.parse::<i32>().unwrap()
            });
            let rows = parts.next().unwrap().as_bytes();
            let digits = usize::try_from(side / 4).unwrap();
            for (row, dz) in rows.chunks(digits).zip(0..side) {
                let bits = std::str::from_utf8(row).unwrap();
                let bits = u64::from_str_radix(bits, 16).unwrap();
                for dx in 0..side {
                    let chosen = bits >> dx & 1 == 1;
                    let at = (x + dx, z + dz);
                    assert_eq!(slime_chunk(seed, at.0, at.1), chosen, "{seed} {at:?}");
                    asked += 1;
                }
            }
        }
    }
    assert_eq!(asked, 8 * (64 * 64 + 4 * 16 * 16));
}

/// A flat world of `biome` whose ground is at y 51, around one player.
fn world(biome: &str) -> Game {
    let biomes = synced::WORLDGEN_BIOME.registry.entries;
    let id = biomes.iter().position(|&name| name == biome).unwrap() as u16;
    let generator = FlatSettings {
        layers: [Layer {
            height: 116,
            block: Block::STONE,
        }]
        .into(),
        biome: id,
    }
    .generator(-64, 384, biomes.len() as u16);
    let light = Arc::new(generator.light(true));
    let mut game = game_with(|_| {});
    join(&mut game, 1);
    for _ in 0..3 {
        for (pos, wanted) in game.take_chunk_requests() {
            if wanted {
                let chunk = LoadedChunk::new(generator.generate(pos), light.clone());
                game.chunk_loaded(pos, Ok(Arc::new(chunk)));
            }
        }
        game.tick();
    }
    assert!(game.chunks.get(ChunkPos { x: 0, z: 0 }).is_some());
    game
}

/// How often the rule of slimes holds at `pos`, in 2000 askings.
fn holds(game: &mut Game, pos: [i32; 3]) -> usize {
    (0..2000).filter(|_| game.rule_holds(&SLIME, pos)).count()
}

/// Midnight of the day `day`: the moon is full on the first, new on the fifth.
fn midnight(day: i64) -> i64 {
    day * 24_000 + 18_000
}

#[test]
fn a_swamp_has_slimes_at_night_as_the_moon_is_full() {
    let mut game = world("minecraft:swamp");
    // A chunk which the seed does not choose: the swamp alone speaks.
    let pos = [8, 52, 8];
    assert!(!slime_chunk(game.world_seed(), 0, 0));
    game.set_day_time(6000);
    assert_eq!(holds(&mut game, pos), 0, "by day");
    // Half of the askings, then a light of 4 under one of 8 draws: a quarter.
    game.set_day_time(midnight(0));
    let full = holds(&mut game, pos);
    assert!((420..=580).contains(&full), "{full}");
    game.set_day_time(midnight(2));
    let half = holds(&mut game, pos);
    assert!((190..=310).contains(&half), "{half}");
    game.set_day_time(midnight(4));
    assert_eq!(holds(&mut game, pos), 0, "a new moon");
    game.set_day_time(midnight(0));
    assert_eq!(holds(&mut game, [8, 50, 8]), 0);
    assert_eq!(holds(&mut game, [8, 70, 8]), 0);
}

#[test]
fn elsewhere_slimes_stay_deep_in_the_chunks_of_the_seed() {
    let mut game = world("minecraft:plains");
    game.set_day_time(midnight(0));
    assert_eq!(holds(&mut game, [8, 52, 8]), 0);
    // Of the seed 0, the chunk 2, 2 is chosen and the chunk 0, 0 is not.
    assert_eq!(game.world_seed(), 0);
    let deep = holds(&mut game, [40, 39, 40]);
    assert!((140..=260).contains(&deep), "{deep}");
    assert_eq!(holds(&mut game, [40, 40, 40]), 0);
    assert_eq!(holds(&mut game, [8, 39, 8]), 0);
}

/// Four times the smallest slime must fit among the blocks.
#[test]
fn a_slime_asks_for_room_around_it() {
    let room = super::super::place::room_bounds(&SLIME, [0.5, 0.0, 0.5]);
    assert_eq!(SLIME.kind, EntityType::SLIME);
    assert!((room.max[0] - room.min[0] - 2.08).abs() < 1e-6);
    assert!((room.max[1] - 2.08).abs() < 1e-6);
}
