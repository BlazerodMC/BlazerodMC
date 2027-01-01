use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;
use blazerod_worldgen::structure::nbt;

use std::sync::Arc;

use blazerod_world::light::ChunkLight;
use blazerod_world::saved_chunk::Unfinished;

use super::*;
use crate::entities::Entity;
use crate::game::Input;
use crate::game::tests::{advance, game, game_with, join, wild};
use crate::loaded_chunks::LoadedChunk;
use crate::mob::COW;
use crate::world_change::UPDATE_ALL;

/// A game with a loaded player at the spawn, at a tick at which creatures are tried.
fn ready() -> (Game, i32) {
    let mut game = game();
    wild(&mut game);
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    game.time = 800;
    (game, player)
}

/// `count` cows beside the player.
fn cows(game: &mut Game, player: i32, count: usize) {
    let [x, y, z] = game.players[&player].player.position;
    for _ in 0..count {
        let mob = game.new_mob(&COW, [x + 1.0, y, z]);
        game.add_entity(Entity::from(mob));
    }
}

#[test]
fn creatures_are_tried_every_400_ticks_and_under_both_rules_monsters() {
    let (mut game, _) = ready();
    assert_eq!(
        game.spawn_round().categories,
        [Category::Monster, Category::Creature]
    );
    game.time = 801;
    assert_eq!(game.spawn_round().categories, [Category::Monster]);
    game.game_rules.values.spawn_monsters = false;
    assert!(game.spawn_round().categories.is_empty());
    game.time = 800;
    assert_eq!(game.spawn_round().categories, [Category::Creature]);
    game.game_rules.values.spawn_mobs = false;
    assert!(game.spawn_round().categories.is_empty());
}

#[test]
fn a_player_has_the_square_of_17_chunks_and_the_ticking_ones_near_them_are_tried() {
    let (mut game, player) = ready();
    assert_eq!(game.spawn_chunk_count(), 289);
    let round = game.spawn_round();
    assert!(!round.chunks.is_empty());
    let position = game.players[&player].player.position;
    for &chunk in &round.chunks {
        assert!(close(chunk, position), "{chunk:?}");
        assert!(round.allows(chunk, Category::Creature));
    }
    let mut once = round.chunks.clone();
    once.sort_unstable_by_key(|at| (at.x, at.z));
    once.dedup();
    assert_eq!(once.len(), round.chunks.len());
}

/// The cap of the creatures with one player: 10, of which each spawn counts.
#[test]
fn at_the_cap_no_chunk_is_looked_at() {
    let (mut game, player) = ready();
    game.game_rules.values.spawn_monsters = false;
    cows(&mut game, player, 9);
    let mut round = game.spawn_round();
    assert_eq!(round.categories, [Category::Creature]);
    let chunk = round.chunks[0];
    assert!(round.allows(chunk, Category::Creature));
    round.spawned(chunk, Category::Creature);
    assert!(!round.allows(chunk, Category::Creature));
    cows(&mut game, player, 1);
    let round = game.spawn_round();
    assert!(round.categories.is_empty() && round.chunks.is_empty());
    assert!(round.near.is_empty());
}

/// Over the local cap for one player, under it for another, far away: only the chunks of the
/// second are tried.
#[test]
fn a_player_at_the_cap_brings_no_chunk() {
    let (mut game, first) = ready();
    game.game_rules.values.spawn_monsters = false;
    cows(&mut game, first, 10);
    let second = join(&mut game, 2);
    game.players.get_mut(&second).unwrap().player.position = [4000.0, -60.0, 0.0];
    let round = game.spawn_round();
    // Two squares of chunks: the global cap is 20.
    assert_eq!(game.spawn_chunk_count(), 578);
    assert_eq!(round.categories, [Category::Creature]);
    assert_eq!(round.players.len(), 1);
    assert!(round.near.keys().all(|chunk| chunk.x > 200));
}

#[test]
fn a_spectator_counts_its_chunks_but_brings_none_to_spawn_in() {
    let (mut game, player) = ready();
    game.players.get_mut(&player).unwrap().player.game_mode = GameType::Spectator;
    assert_eq!(game.spawn_chunk_count(), 289);
    assert!(game.spawn_round().chunks.is_empty());
}

#[test]
fn the_middle_of_a_chunk_less_than_128_blocks_away_makes_it_close() {
    let chunk = ChunkPos { x: 8, z: 0 };
    assert!(close(chunk, [8.1, 0.0, 8.0]));
    assert!(!close(chunk, [8.0, 0.0, 8.0]));
    assert!(around([8.1, 0.0, 8.0]).any(|at| at == chunk));
    assert!(around([8.0, 0.0, 8.0]).count() <= 225);
    assert!(!within([-32.0, -32.0, 32.0, 32.0], ChunkPos { x: 2, z: 0 }));
    assert!(within([-32.0, -32.0, 32.0, 32.0], ChunkPos { x: -2, z: 1 }));
}

/// A game which sees 10 chunks and ticks 3, the chunks of its player loaded.
fn far_sighted() -> Game {
    let mut game = game_with(|rules| (rules.view_distance, rules.simulation_distance) = (10, 3));
    wild(&mut game);
    let player = join(&mut game, 1);
    for _ in 0..40 {
        advance(&mut game);
    }
    game.input(player, Input::Loaded).unwrap();
    game.tick();
    game.time = 800;
    game
}

/// How far in chunks the farthest chunk of a round is from the player, at the origin.
fn farthest(round: &Round) -> i32 {
    let far = round.chunks.iter().map(|at| at.x.abs().max(at.z.abs()));
    far.max().unwrap_or(0)
}

/// `collectSpawningChunks` and `canSpawnEntitiesInChunk` go by the loading level, which
/// reaches the view distance, not by the simulation distance.
#[test]
fn the_chunks_of_a_round_reach_beyond_the_simulation_distance() {
    let mut game = far_sighted();
    let round = game.spawn_round();
    assert!(farthest(&round) >= 7, "{}", farthest(&round));
}

#[test]
fn a_round_takes_listed_chunks_inside_the_border_in_no_order() {
    // Chunks are wanted farther than the 2 which this game sees.
    let (mut game, _) = ready();
    let round = game.spawn_round();
    assert!(!round.chunks.is_empty() && round.chunks.len() < round.near.len());
    for &at in &round.chunks {
        assert!(crate::game::entities::listed(
            &game.chunks,
            &game.tickets,
            [at.x, at.z]
        ));
    }
    let order = |at: &ChunkPos| (at.x, at.z);
    assert!(!round.chunks.is_sorted_by_key(order));
    // 48 blocks wide: the chunks which reach past an edge are left out.
    game.border.resize(48.0);
    let inside = game.spawn_round().chunks;
    assert!(!inside.is_empty() && inside.len() < round.chunks.len());
    assert!(inside.iter().all(|&at| within(game.border.edges(), at)));
}

fn chunk_at([x, _, z]: [i32; 3]) -> ChunkPos {
    ChunkPos {
        x: x >> 4,
        z: z >> 4,
    }
}

/// The `structures` of a chunk where the structure `name` starts, of these pieces.
fn started(name: &str, pieces: &[[i32; 6]]) -> Compound {
    let children = pieces.iter().map(|bounds| {
        let mut piece = Compound::new();
        piece.insert("BB", Tag::IntArray(bounds.to_vec()));
        Tag::Compound(piece)
    });
    let mut start = Compound::new();
    start.insert("Children", Tag::List(children.collect()));
    let mut starts = Compound::new();
    starts.insert(name, Tag::Compound(start));
    let mut structures = Compound::new();
    structures.insert("starts", Tag::Compound(starts));
    structures
}

/// Has the structure `name` start in the chunk `source`, and every chunk of `referring`
/// name it.
pub(super) fn lay(
    game: &mut Game,
    name: &str,
    pieces: &[[i32; 6]],
    source: ChunkPos,
    referring: &[ChunkPos],
) {
    for &chunk in referring.iter().chain([&source]) {
        let mut structures = if chunk == source {
            started(name, pieces)
        } else {
            Compound::new()
        };
        if referring.contains(&chunk) {
            nbt::add_reference(&mut structures, name, [source.x, source.z]);
        }
        game.chunks.set_structures(chunk, structures);
    }
}

fn kinds(game: &Game, category: Category, at: [i32; 3]) -> Vec<String> {
    let list = game.mobs_at(category, at).expect("loaded");
    list.iter().map(|entry| entry.kind.clone()).collect()
}

fn feet(game: &Game, player: i32) -> [i32; 3] {
    let position = game.players[&player].player.position;
    position.map(|c| c.floor() as i32)
}

#[test]
fn a_structure_with_its_own_list_replaces_that_of_the_biome() {
    let (mut game, player) = ready();
    let [x, y, z] = feet(&game, player);
    let cows = "minecraft:cow".to_owned();
    assert!(kinds(&game, Category::Creature, [x, y, z]).contains(&cows));

    let here = chunk_at([x, y, z]);
    let small = [x - 2, y, z - 2, x + 2, y + 4, z + 2];
    let apart = [x + 10, y, z - 2, x + 12, y + 4, z + 2];
    let there = chunk_at([x + 12, y, z]);
    lay(
        &mut game,
        "minecraft:swamp_hut",
        &[small, apart],
        here,
        &[here, there],
    );
    assert_eq!(
        kinds(&game, Category::Monster, [x, y, z]),
        ["minecraft:witch"]
    );
    assert_eq!(
        kinds(&game, Category::Creature, [x, y, z]),
        ["minecraft:cat"]
    );
    // Above its pieces and between them, the biome: the list is that of a piece.
    assert!(kinds(&game, Category::Creature, [x, y + 5, z]).contains(&cows));
    assert!(kinds(&game, Category::Creature, [x + 6, y, z]).contains(&cows));

    // An ancient city lets nothing appear.
    lay(&mut game, "minecraft:ancient_city", &[small], here, &[here]);
    assert!(kinds(&game, Category::Monster, [x, y, z]).is_empty());
}

/// An outpost shapes the ground: its box is 12 blocks wider than its pieces, and is found
/// from another chunk than that where it starts.
#[test]
fn the_list_of_an_outpost_holds_twelve_blocks_around_its_pieces() {
    let (mut game, player) = ready();
    let [x, y, z] = feet(&game, player);
    let piece = [x, y, z - 2, x + 4, y + 4, z + 2];
    let (edge, past) = ([x + 16, y, z], [x + 17, y, z]);
    let here = chunk_at([x, y, z]);
    assert_ne!(here, chunk_at(edge));
    let around = [here, chunk_at(edge), chunk_at(past)];
    lay(
        &mut game,
        "minecraft:pillager_outpost",
        &[piece],
        here,
        &around,
    );
    assert_eq!(
        kinds(&game, Category::Monster, edge),
        ["minecraft:pillager"]
    );
    assert_ne!(
        kinds(&game, Category::Monster, past),
        ["minecraft:pillager"]
    );
}

/// A chunk just generated has no saved form yet.
#[test]
fn a_chunk_not_yet_saved_has_its_structures() {
    let (game, player) = ready();
    let here = chunk_at(feet(&game, player));
    let chunk = game.chunks.get(here).unwrap().chunk.clone();
    let light = Arc::new(ChunkLight::absent(chunk.sections().len()));
    let unfinished = Unfinished {
        noise_biomes: Vec::new(),
        post_processing: Vec::new(),
        structures: started("minecraft:swamp_hut", &[[0, 0, 0, 1, 1, 1]]),
    };
    let loaded = LoadedChunk::generated(chunk, light, Some(Arc::new(unfinished)));
    let held = loaded.structures().expect("structures");
    assert!(nbt::has_start(held, "minecraft:swamp_hut"));
}

/// Between the pieces of a fortress, a monster over its bricks is one of the fortress.
#[test]
fn over_nether_bricks_a_fortress_has_its_own_monsters_out_of_its_pieces() {
    let (mut game, player) = ready();
    let [x, y, z] = feet(&game, player);
    let here = chunk_at([x, y, z]);
    let pieces = [
        [x - 6, y, z, x - 4, y + 4, z],
        [x + 4, y, z, x + 6, y + 4, z],
    ];
    lay(&mut game, "minecraft:fortress", &pieces, here, &[here]);
    let blaze = "minecraft:blaze".to_owned();
    let at = [x, y + 1, z];
    assert!(!kinds(&game, Category::Monster, at).contains(&blaze));
    let bricks = Block::NETHER_BRICKS.default_state();
    assert!(game.chunks.change_block([x, y, z], bricks, UPDATE_ALL));
    assert!(kinds(&game, Category::Monster, at).contains(&blaze));
    // Monsters only, and inside the box of the whole fortress.
    assert!(!kinds(&game, Category::Creature, at).contains(&blaze));
    assert!(!kinds(&game, Category::Monster, [x, y + 9, z]).contains(&blaze));
}
