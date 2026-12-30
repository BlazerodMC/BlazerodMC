use std::sync::Arc;

use blazerod_data::{Block, ChunkStatus};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::saved_chunk::SavedChunk;

use super::*;
use crate::entities::Entity;
use crate::game::tests::{game_with, join};
use crate::loaded_chunks::LoadedChunk;

/// A game on grassy plains whose chunks were read at `status`, 8 chunks seen, after `ticks`.
fn read_at(status: ChunkStatus, ticks: usize, mobs: bool) -> Game {
    let layers =
        [(3, Block::STONE), (1, Block::GRASS_BLOCK)].map(|(height, block)| Layer { height, block });
    let names = blazerod_data::synced::WORLDGEN_BIOME.registry.entries;
    let plains = names.iter().position(|&name| name == "minecraft:plains");
    let generator = FlatSettings {
        layers: layers.into(),
        biome: plains.and_then(|at| u16::try_from(at).ok()).unwrap(),
    }
    .generator(-64, 384, names.len() as u16);
    let light = Arc::new(generator.light(true));
    let mut game = game_with(|rules| rules.view_distance = 8);
    game.game_rules.values.spawn_mobs = mobs;
    join(&mut game, 1);
    for _ in 0..ticks {
        for (pos, wanted) in game.take_chunk_requests() {
            if wanted {
                let mut saved = SavedChunk::new(generator.generate(pos), (*light).clone());
                saved.status = status;
                let chunk = LoadedChunk::stored(saved, light.clone());
                game.chunk_loaded(pos, Ok(Arc::new(chunk)));
            }
        }
        game.tick();
    }
    game
}

fn cows(game: &Game) -> Vec<[f64; 3]> {
    let entries = game.entities.store.live();
    entries
        .filter_map(|entry| match &entry.entity {
            Entity::Mob(mob) => Some(mob.body.position),
            _ => None,
        })
        .collect()
}

/// How many of the chunks whose entities are listed still await their animals.
fn awaiting(game: &Game) -> usize {
    let chunks = game.chunks.loaded_chunks();
    chunks
        .filter(|&(pos, _)| {
            let listed = crate::game::entities::listed(&game.chunks, &game.tickets, [pos.x, pos.z]);
            let saved = game.chunks.get(pos).and_then(|chunk| chunk.saved());
            listed && saved.is_some_and(SavedChunk::awaits_creatures)
        })
        .count()
}

#[test]
fn a_chunk_read_before_spawn_gets_its_animals_once_and_is_full() {
    let mut game = read_at(ChunkStatus::LIGHT, 2, true);
    let mut checked = 0;
    for _ in 0..200 {
        game.tick();
        // A creature just made has not left its chunk yet, which is written as `full`.
        let made = cows(&game);
        for at in &made[checked..] {
            let [x, z] = [at[0], at[2]].map(|c| (c.floor() as i32) >> 4);
            let chunk = game.chunks.get(ChunkPos { x, z }).unwrap();
            let saved = chunk.saved().unwrap();
            assert_eq!(saved.status, ChunkStatus::FULL);
            assert_eq!(at[1], -60.0);
        }
        checked = made.len();
    }
    let made = cows(&game);
    assert!(!made.is_empty());
    // Sheep, pigs and chickens are not there yet: their chunks are left for vanilla.
    let left = awaiting(&game);
    assert!(left > 0 && left < 100, "{left}");
    for _ in 0..50 {
        game.tick();
    }
    assert_eq!((cows(&game).len(), awaiting(&game)), (made.len(), left));
}

#[test]
fn four_chunks_are_filled_in_a_tick_at_most() {
    // One tick after the chunks arrive: 4 of them have left the list of those which wait.
    let mut game = read_at(ChunkStatus::LIGHT, 3, true);
    let before = game.chunks.unpopulated().len();
    game.populate_chunks();
    assert_eq!(before - game.chunks.unpopulated().len(), 4);
}

#[test]
fn a_full_chunk_and_a_game_without_spawning_get_none() {
    let mut game = read_at(ChunkStatus::FULL, 30, true);
    assert!(cows(&game).is_empty() && game.chunks.unpopulated().is_empty());
    let game = read_at(ChunkStatus::LIGHT, 200, false);
    assert!(cows(&game).is_empty());
    assert_eq!(awaiting(&game), 0);
}

/// Entities of its generation are only added by vanilla, when it takes a chunk to `full`.
#[test]
fn a_chunk_which_holds_entities_of_its_generation_is_left_for_vanilla() {
    let game = read_at(ChunkStatus::LIGHT, 1, true);
    let mut chunks = game.chunks.loaded_chunks();
    let mut saved = chunks
        .find_map(|(pos, _)| {
            let saved = game.chunks.get(pos)?.saved()?;
            saved.awaits_creatures().then(|| saved.clone())
        })
        .unwrap();
    assert!(saved.awaits_creatures());
    let witch = Tag::Compound(Compound::new());
    saved.kept.insert("entities", Tag::List(vec![witch]));
    assert!(!saved.awaits_creatures());
}
