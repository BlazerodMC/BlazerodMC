//! The despawning of creatures as a whole game runs it.

use blazerod_world::save::Difficulty;

use super::tests::{advance, game_with, join};
use super::*;
use crate::entities::Entity;
use crate::mob::{COW, Category, Species};

/// A cow which goes as a monster does.
static WILD: Species = Species {
    category: Category::Monster,
    despawns_far: true,
    peaceful: false,
    ..COW
};

/// A game which sees 10 chunks and ticks 3, the chunks of its player loaded.
fn far_sighted() -> (Game, i32) {
    let mut game = game_with(|rules| (rules.view_distance, rules.simulation_distance) = (10, 3));
    let player = join(&mut game, 1);
    for _ in 0..40 {
        advance(&mut game);
    }
    (game, player)
}

/// A creature of `species` this far to the east of the player.
fn put(game: &mut Game, player: i32, species: &'static Species, east: f64) -> i32 {
    let [x, y, z] = game.players[&player].player.position;
    let mob = game.new_mob(species, [x + east, y, z]);
    let id = mob.id;
    game.add_entity(Entity::from(mob));
    id
}

fn there(game: &Game, id: i32) -> bool {
    game.entities.store.index(id).is_some()
}

/// Between the simulation and the view distance a creature does not tick, but leaves as any.
#[test]
fn a_creature_too_far_to_tick_still_leaves() {
    let (mut game, player) = far_sighted();
    let [wild, near, cow] = [(&WILD, 140.0), (&WILD, 100.0), (&COW, 140.0)]
        .map(|(species, east)| put(&mut game, player, species, east));
    game.tick();
    assert!(!there(&game, wild) && there(&game, near) && there(&game, cow));
    let ticks = |game: &Game, id| {
        let at = game.entities.store.index(id).unwrap();
        match &game.entities.store.entry(at).entity {
            Entity::Mob(mob) => mob.ticks,
            _ => unreachable!(),
        }
    };
    assert_eq!((ticks(&game, near), ticks(&game, cow)), (0, 0));
    game.rules.difficulty = Difficulty::Peaceful;
    game.tick();
    assert!(!there(&game, near) && there(&game, cow));
}

#[test]
fn a_game_in_peaceful_removes_what_it_does_not_allow() {
    let (mut game, player) = far_sighted();
    let [wild, cow] = [&WILD, &COW].map(|species| put(&mut game, player, species, 3.0));
    game.tick();
    assert!(there(&game, wild) && there(&game, cow));
    game.rules.difficulty = Difficulty::Peaceful;
    game.tick();
    assert!(!there(&game, wild) && there(&game, cow));
}

/// `NaturalSpawner.createState` counts every entity of the level, ticking or not.
#[test]
fn a_creature_too_far_to_tick_counts_against_the_caps() {
    let (mut game, player) = far_sighted();
    put(&mut game, player, &COW, 140.0);
    put(&mut game, player, &WILD, 100.0);
    game.tick();
    let total = game.entities.store.census().total;
    // One of each category.
    assert_eq!(total, [1, 1, 0]);
}
