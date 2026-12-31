use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;
use blazerod_worldgen::structure::nbt;

use super::*;
use crate::entities::Entity;
use crate::game::Input;
use crate::game::tests::{advance, game, game_with, join, wild};
use crate::mob::COW;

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

/// The chunk of `at` with a structure of one piece, 5 blocks around it, which starts there.
fn lay(game: &mut Game, name: &str, at: [i32; 3]) {
    let chunk = ChunkPos {
        x: at[0] >> 4,
        z: at[2] >> 4,
    };
    let mut piece = Compound::new();
    let [x, y, z] = at;
    let bounds = vec![x - 2, y, z - 2, x + 2, y + 4, z + 2];
    piece.insert("BB", Tag::IntArray(bounds));
    let mut start = Compound::new();
    let children = vec![Tag::Compound(piece)];
    start.insert("Children", Tag::List(children.into()));
    let mut starts = Compound::new();
    starts.insert(name, Tag::Compound(start));
    let mut structures = Compound::new();
    structures.insert("starts", Tag::Compound(starts));
    nbt::add_reference(&mut structures, name, [chunk.x, chunk.z]);
    game.chunks.set_structures(chunk, structures);
}

#[test]
fn a_structure_with_its_own_list_replaces_that_of_the_biome() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    let kinds = |game: &Game, category, at| -> Vec<String> {
        let list = game.mobs_at(category, at).expect("loaded");
        list.iter().map(|entry| entry.kind.clone()).collect()
    };
    let cows = "minecraft:cow".to_owned();
    assert!(kinds(&game, Category::Creature, [x, y, z]).contains(&cows));

    lay(&mut game, "minecraft:swamp_hut", [x, y, z]);
    assert_eq!(
        kinds(&game, Category::Monster, [x, y, z]),
        ["minecraft:witch"]
    );
    assert_eq!(
        kinds(&game, Category::Creature, [x, y, z]),
        ["minecraft:cat"]
    );
    // Above its only piece, the biome again.
    assert!(kinds(&game, Category::Creature, [x, y + 5, z]).contains(&cows));

    // An ancient city lets nothing appear.
    lay(&mut game, "minecraft:ancient_city", [x, y, z]);
    assert!(kinds(&game, Category::Monster, [x, y, z]).is_empty());
}
