use blazerod_world::ChunkPos;

use super::*;
use crate::entities::Entity;
use crate::game::Input;
use crate::game::tests::{advance, game, join};
use crate::mob::COW;

/// A game with a loaded player at the spawn, at a tick at which creatures are tried.
fn ready() -> (Game, i32) {
    let mut game = game();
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
    assert_eq!(game.spawn_round().categories, Category::ALL);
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
