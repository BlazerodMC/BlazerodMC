use std::sync::Arc;

use crate::game::entity_files::EntityJob;
use blazerod_data::{Block, ChunkStatus};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::chunk::Chunk;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::saved_chunk::SavedChunk;

use super::*;
use crate::entities::Entity;
use crate::game::tests::{game_with, join, wild};
use crate::loaded_chunks::LoadedChunk;

/// A game on grassy plains whose chunks were read at `status`, 8 chunks seen, after `ticks`.
fn read_at(status: ChunkStatus, ticks: usize, mobs: bool) -> Game {
    ground(status, ticks, mobs, &[], |_| {})
}

/// [`read_at`] with layers added on the grass and each chunk edited.
fn ground(
    status: ChunkStatus,
    ticks: usize,
    mobs: bool,
    above: &[Block],
    edit: impl Fn(&mut Chunk),
) -> Game {
    let none = |_| Vec::new();
    ground_with(status, ticks, mobs, above, edit, none, None)
}

/// [`ground`] whose chunks keep the entities `kept` gives. `stored`: what the entity files
/// answer at the origin, empty elsewhere. None: they do not answer.
fn ground_with(
    status: ChunkStatus,
    ticks: usize,
    mobs: bool,
    above: &[Block],
    edit: impl Fn(&mut Chunk),
    kept: impl Fn(ChunkPos) -> Vec<Compound>,
    stored: Option<&[Compound]>,
) -> Game {
    let mut layers = vec![(3, Block::STONE), (1, Block::GRASS_BLOCK)];
    layers.extend(above.iter().map(|&block| (1, block)));
    let layers = layers.into_iter();
    let layers = layers.map(|(height, block)| Layer { height, block });
    let names = blazerod_data::synced::WORLDGEN_BIOME.registry.entries;
    let plains = names.iter().position(|&name| name == "minecraft:plains");
    let generator = FlatSettings {
        layers: layers.collect(),
        biome: plains.and_then(|at| u16::try_from(at).ok()).unwrap(),
    }
    .generator(-64, 384, names.len() as u16);
    let light = Arc::new(generator.light(true));
    let mut game = game_with(|rules| rules.view_distance = 8);
    // A world of noise terrain: a flat one gets no first animals.
    game.set_noise_terrain(63);
    wild(&mut game);
    // Slimes would appear by themselves in a flat world, and be counted.
    game.game_rules.values.spawn_monsters = false;
    game.game_rules.values.spawn_mobs = mobs;
    join(&mut game, 1);
    for _ in 0..ticks {
        for (pos, wanted) in game.take_chunk_requests() {
            if wanted {
                let mut chunk = generator.generate(pos);
                edit(&mut chunk);
                let mut saved = SavedChunk::new(chunk, (*light).clone());
                saved.status = status;
                let entities = kept(pos).into_iter().map(Tag::Compound);
                saved.kept.insert("entities", Tag::List(entities.collect()));
                let chunk = LoadedChunk::stored(saved, light.clone());
                game.chunk_loaded(pos, Ok(Arc::new(chunk)));
            }
        }
        if let Some(stored) = stored {
            for job in game.take_entity_jobs() {
                if let EntityJob::Read { pos, request } = job {
                    let there = if pos == HERE {
                        stored.to_vec()
                    } else {
                        Vec::new()
                    };
                    game.entities_read(pos, request, there);
                }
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

const HERE: ChunkPos = ChunkPos { x: 0, z: 0 };

/// A saved entity of the chunk around the origin.
fn saved(kind: &str, uuid: i32) -> Compound {
    let mut entity = Compound::new();
    entity.insert("id", Tag::String(kind.into()));
    let pos = [8.5, -60.0, 8.5].map(Tag::Double);
    entity.insert("Pos", Tag::List(pos.to_vec()));
    entity.insert("UUID", Tag::IntArray(vec![0, 0, 0, uuid]));
    entity
}

/// A cow, which we hold, and a villager, which we do not.
fn pair() -> Vec<Compound> {
    vec![saved("minecraft:cow", 1), saved("minecraft:warden", 2)]
}

/// The chunk at the origin keeps [`pair`] from its generation, and no chunk makes animals.
/// The files of the entities hold `stored` there, once they answer.
fn woken(read: bool, stored: &[Compound]) -> Game {
    let kept = |pos| if pos == HERE { pair() } else { Vec::new() };
    let stored = read.then_some(stored);
    ground_with(ChunkStatus::LIGHT, 20, false, &[], |_| {}, kept, stored)
}

fn status(game: &Game) -> (ChunkStatus, bool) {
    let chunk = game.chunks.get(HERE).unwrap().saved().unwrap();
    (chunk.status, chunk.keeps_entities())
}

/// What the autosave writes in the entity file of the chunk at the origin.
fn written(game: &mut Game) -> Vec<Compound> {
    game.save_entities();
    let jobs = game.take_entity_jobs().into_iter();
    let mut found = jobs.filter_map(|job| match job {
        EntityJob::Write { pos, entities, .. } if pos == HERE => Some(entities),
        _ => None,
    });
    found.next().unwrap_or_default()
}

fn ids(entities: &[Compound]) -> Vec<String> {
    let id = |entity: &Compound| format!("{:?}", entity.get("id"));
    let mut ids: Vec<_> = entities.iter().map(id).collect();
    ids.sort();
    ids
}

#[test]
fn the_entities_of_a_generation_enter_the_world_and_unknown_ones_are_kept() {
    let mut game = woken(true, &[]);
    // Where it was saved, or a few steps from there: it has lived since.
    let made = cows(&game);
    let [[x, y, z]] = made[..] else {
        panic!("{made:?}");
    };
    assert!((x - 8.5).abs() < 2.0 && y == -60.0 && (z - 8.5).abs() < 2.0);
    assert_eq!(status(&game), (ChunkStatus::FULL, false));
    let file = written(&mut game);
    assert_eq!(ids(&file), ids(&pair()));
    assert!(file.contains(&pair()[1]), "{file:?}");
}

#[test]
fn they_wait_for_the_entity_file_of_their_chunk() {
    let game = woken(false, &[]);
    assert!(cows(&game).is_empty());
    assert_eq!(status(&game), (ChunkStatus::LIGHT, true));
}

/// The server stopped after the entity file was written and before the chunk was.
#[test]
fn none_is_made_twice_if_the_file_has_them_already() {
    let mut game = woken(true, &pair());
    assert_eq!(cows(&game).len(), 1);
    assert_eq!(ids(&written(&mut game)), ids(&pair()));
}

#[test]
fn a_chunk_whose_entities_are_taken_is_to_be_written() {
    let mut game = woken(false, &[]);
    assert_eq!(game.chunks.take_entities(HERE), pair());
    assert!(game.chunks.get(HERE).unwrap().is_unsaved());
    assert!(game.chunks.take_entities(HERE).is_empty());
}

#[test]
fn one_saved_without_a_uuid_is_kept_beside_another() {
    let nameless = |kind: &str| {
        let mut entity = Compound::new();
        entity.insert("id", Tag::String(kind.into()));
        entity
    };
    let kept = |pos| {
        let villager = nameless("minecraft:villager");
        if pos == HERE {
            vec![villager]
        } else {
            Vec::new()
        }
    };
    let stored = [nameless("minecraft:camel")];
    let stored = Some(&stored[..]);
    let mut game = ground_with(ChunkStatus::LIGHT, 20, false, &[], |_| {}, kept, stored);
    assert_eq!(written(&mut game).len(), 2);
}

/// Position and yaw, by position.
fn made(game: &Game) -> Vec<[f64; 4]> {
    let entries = game.entities.store.live();
    let mut found: Vec<[f64; 4]> = entries
        .filter_map(|entry| match &entry.entity {
            Entity::Mob(mob) => {
                let [x, y, z] = mob.body.position;
                Some([x, y, z, f64::from(mob.yaw)])
            }
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[2].total_cmp(&b[2])));
    found
}

/// The cows of the seed 0 on grassy plains, by a model of `spawnMobsForChunkGeneration`
/// written apart from this code: chunk, then `x`, `z` and yaw of each.
type Expected = ([i32; 2], &'static [[f64; 3]]);
const VANILLA: [Expected; 5] = [
    (
        [-7, -5],
        &[
            [-100.0, -79.1, 72.934],
            [-100.0, -76.0, 121.644],
            [-98.0, -77.0, 259.686],
            [-97.0, -75.0, 148.476],
        ],
    ),
    (
        [-6, -5],
        &[
            [-95.0, -73.0, 131.687],
            [-94.0, -65.0, 89.523],
            [-93.0, -67.0, 138.212],
            [-92.0, -75.0, 321.045],
            [-92.0, -71.0, 4.36],
            [-92.0, -67.0, 77.389],
            [-91.0, -77.0, 71.771],
            [-89.0, -78.0, 80.938],
        ],
    ),
    (
        [1, 6],
        &[
            [23.0, 110.0, 215.546],
            [24.0, 107.0, 208.347],
            [25.0, 107.0, 314.235],
            [25.0, 110.0, 110.268],
        ],
    ),
    ([0, 0], &[]),
    // Its first draw is above the 0.1 of plains: a higher probability would fill it.
    ([1, -5], &[]),
];

#[test]
fn the_cows_of_a_chunk_are_where_the_seed_puts_them() {
    for ([x, z], expected) in VANILLA {
        let mut game = read_at(ChunkStatus::FULL, 30, true);
        game.populate(ChunkPos { x, z });
        let found = made(&game);
        assert_eq!(found.len(), expected.len(), "{x} {z}: {found:?}");
        for (cow, wanted) in found.iter().zip(expected) {
            let off = [cow[0] - wanted[0], cow[2] - wanted[1], cow[3] - wanted[2]];
            assert!(off.iter().all(|d| d.abs() < 0.01), "{cow:?} {wanted:?}");
            assert_eq!(cow[1], -60.0);
        }
    }
}

/// `getTopNonCollidingPos` goes down into a block which can be walked through.
#[test]
fn a_cow_stands_in_a_banner_on_the_grass() {
    let game = ground(
        ChunkStatus::LIGHT,
        200,
        true,
        &[Block::WHITE_BANNER],
        |_| {},
    );
    let made = made(&game);
    assert!(!made.is_empty());
    assert!(made.iter().all(|cow| cow[1] == -60.0));
}

/// `checkSpawnObstruction`: no creature whose box meets a liquid. Every other block is wet
/// here, and a cow at a whole coordinate reaches two.
#[test]
fn no_cow_is_made_in_water_or_lava() {
    for liquid in [Block::WATER, Block::LAVA] {
        let game = ground(ChunkStatus::LIGHT, 200, true, &[], |chunk| {
            for x in 0..16 {
                for z in (0..16).filter(|z| (x + z) % 2 == 1) {
                    chunk.set_block(x, -60, z, liquid.default_state());
                }
            }
        });
        assert_eq!(made(&game), Vec::<[f64; 4]>::new(), "{liquid:?}");
    }
}

#[test]
fn a_chunk_waits_for_its_light() {
    let mut game = read_at(ChunkStatus::LIGHT, 1, true);
    // The light thread takes them all back: nothing may be told of them yet.
    let chunks: Vec<_> = game.chunks.loaded_chunks().map(|(pos, _)| pos).collect();
    for pos in chunks {
        let chunk = game.chunks.get(pos).unwrap().clone();
        game.chunks.lit(pos, Ok(chunk), false, false);
    }
    let found = made(&game).len();
    for _ in 0..200 {
        game.tick();
    }
    assert_eq!(made(&game).len(), found);
    assert!(!game.chunks.unpopulated().is_empty());
}

#[test]
fn a_flat_world_gets_no_first_animals() {
    let mut game = read_at(ChunkStatus::FULL, 30, true);
    game.noise_sea_level = None;
    game.populate(ChunkPos { x: -6, z: -5 });
    assert!(made(&game).is_empty());
}
