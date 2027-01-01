//! Spawning in the Nether: its light, its piglins and the weight of what is there.

use std::sync::Arc;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, EntityType};
use blazerod_world::ChunkPos;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::save::Difficulty;
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::game::Input;
use crate::game::tests::{advance, game, join, wild};
use crate::loaded_chunks::LoadedChunk;
use crate::mob::{HOGLIN, PIGLIN, SKELETON, SpawnRule, ZOMBIFIED_PIGLIN};
use crate::world_change::UPDATE_ALL;

const NETHER: &str = "minecraft:the_nether";

fn biome(name: &str) -> u16 {
    let entries = WORLDGEN_BIOME.registry.entries;
    let found = entries.iter().position(|&entry| entry == name).unwrap();
    u16::try_from(found).unwrap()
}

/// Gives the chunks which the dimension asks for: netherrack four deep from height -64, of the
/// biome `named`, with no light of the sky.
fn give(game: &mut Game, named: &str) {
    give_over(game, named, Block::NETHERRACK);
}

/// [`give`] whose top layer is `top`.
fn give_over(game: &mut Game, named: &str, top: Block) {
    let biomes = WORLDGEN_BIOME.registry.entries.len() as u16;
    let layer = |height, block| Layer { height, block };
    let layers = vec![layer(3, Block::NETHERRACK), layer(1, top)];
    let settings = FlatSettings {
        layers,
        biome: biome(named),
    };
    let generator = settings.generator(-64, 384, biomes);
    let light = Arc::new(generator.light(false));
    for (pos, wanted) in game.take_chunk_requests() {
        if wanted {
            let chunk = LoadedChunk::new(generator.generate(pos), light.clone());
            game.chunk_loaded(pos, Ok(Arc::new(chunk)));
        }
    }
}

/// A game whose Nether is open with the chunks about the origin.
fn nether(named: &str) -> Game {
    let mut game = game();
    wild(&mut game);
    assert!(game.open_dimension(NETHER));
    game.in_dimension(NETHER, |nether| {
        nether.entities.random = LegacyRandom::new(7);
        for x in -2..=2 {
            for z in -2..=2 {
                nether.tickets.set_forced(ChunkPos { x, z }, true);
            }
        }
        give(nether, named);
    })
    .unwrap();
    game.tick();
    game
}

#[test]
fn zombified_piglins_appear_in_the_wastes_about_a_player_there() {
    let mut game = visited();
    let piglins = |game: &mut Game| {
        game.in_dimension(NETHER, |nether| {
            let mobs = nether.mobs();
            let kind = EntityType::ZOMBIFIED_PIGLIN;
            mobs.iter().filter(|mob| mob.species.kind == kind).count()
        })
        .unwrap()
    };
    let mut found = 0;
    for _ in 0..600 {
        game.in_dimension(NETHER, |nether| {
            give(nether, "minecraft:nether_wastes");
        });
        game.tick();
        found = piglins(&mut game);
        if found > 0 {
            break;
        }
    }
    assert!(found > 0);
    assert!(game.mobs().iter().next().is_none());
}

#[test]
fn a_zombified_piglin_appears_on_anything_but_nether_wart() {
    let mut game = nether("minecraft:nether_wastes");
    game.in_dimension(NETHER, |nether| {
        let at = [3, -60, 3];
        assert!(nether.rule_holds(&ZOMBIFIED_PIGLIN, at));
        let wart = Block::NETHER_WART_BLOCK.default_state();
        assert!(nether.chunks.change_block([3, -61, 3], wart, UPDATE_ALL));
        assert!(!nether.rule_holds(&ZOMBIFIED_PIGLIN, at));
        assert!(nether.rule_holds(&ZOMBIFIED_PIGLIN, [5, -60, 5]));
        nether.rules.difficulty = Difficulty::Peaceful;
        assert!(!nether.rule_holds(&ZOMBIFIED_PIGLIN, [5, -60, 5]));
    })
    .unwrap();
    assert_eq!(
        ZOMBIFIED_PIGLIN.spawn_rule,
        Some(SpawnRule::ZombifiedPiglin)
    );
}

#[test]
fn a_piglin_appears_on_anything_but_nether_wart_even_in_peace() {
    let mut game = nether("minecraft:crimson_forest");
    game.in_dimension(NETHER, |nether| {
        let at = [3, -60, 3];
        nether.rules.difficulty = Difficulty::Peaceful;
        assert!(nether.rule_holds(&PIGLIN, at));
        let wart = Block::NETHER_WART_BLOCK.default_state();
        assert!(nether.chunks.change_block([3, -61, 3], wart, UPDATE_ALL));
        assert!(!nether.rule_holds(&PIGLIN, at));
    })
    .unwrap();
    assert_eq!(PIGLIN.spawn_rule, Some(SpawnRule::Piglin));
}

/// A spawner asks nothing of the ground, which is `ON_GROUND`'s.
#[test]
fn the_rules_of_the_piglins_ask_for_no_ground() {
    let mut game = nether("minecraft:nether_wastes");
    game.in_dimension(NETHER, |nether| {
        for species in [&PIGLIN, &ZOMBIFIED_PIGLIN] {
            assert!(nether.rule_holds(species, [3, -55, 3]), "{}", species.name);
            assert!(!nether.on_ground(species, [3, -55, 3]));
        }
    })
    .unwrap();
}

#[test]
fn a_monster_of_the_nether_bears_a_light_of_blocks_of_seven() {
    // Glowstone for a floor: fifteen at height -61, one less a block over it. The chunk has
    // no layer for a light of the sky, which would read as the open one.
    let mut game = game();
    assert!(game.open_dimension(NETHER));
    game.in_dimension(NETHER, |nether| {
        nether.entities.random = LegacyRandom::new(7);
        nether.tickets.set_forced(ChunkPos { x: 0, z: 0 }, true);
        give_over(nether, "minecraft:nether_wastes", Block::GLOWSTONE);
        for (over, dark) in [(1, false), (7, false), (8, true), (14, true)] {
            // Asked again and again: no draw lets the sky in.
            for _ in 0..40 {
                assert_eq!(nether.dark_enough([3, -61 + over, 3]), dark, "{over}");
            }
        }
    })
    .unwrap();
}

#[test]
fn skeletons_of_the_soul_sand_valley_leave_room_around_each_other() {
    let mut game = nether("minecraft:soul_sand_valley");
    game.in_dimension(NETHER, |nether| {
        let at = [0, -60, 0];
        let afford = |nether: &Game, at| nether.afforded(&SKELETON, at, &mut Round::default());
        assert_eq!(afford(nether, at), Some(0.7));
        let mob = nether.new_mob(&SKELETON, [0.5, -60.0, 0.5]);
        nether.add_entity(mob);
        // The weight is 0.7 by 0.7 over the way, and 0.15 at most.
        for (far, taken) in [(0, false), (3, false), (4, true), (-3, false), (-4, true)] {
            let found = afford(nether, [far, -60, 0]);
            assert_eq!(found.is_some(), taken, "{far}");
        }
        // One kept for good weighs nothing, and a zombified piglin costs nothing there.
        let mut kept = nether.mobs().iter().next().unwrap().clone();
        kept.persistent = true;
        let id = kept.id;
        *nether.entities.store.get_mut::<Mob>(id).unwrap() = kept;
        assert_eq!(afford(nether, at), Some(0.7));
        assert_eq!(
            nether.afforded(&ZOMBIFIED_PIGLIN, at, &mut Round::default()),
            Some(0.0)
        );
        // What a round makes counts for the rest of it.
        let mut round = Round::default();
        assert_eq!(nether.afforded(&SKELETON, at, &mut round), Some(0.7));
        round.charged(at, 0.7);
        assert_eq!(nether.afforded(&SKELETON, at, &mut round), None);
    })
    .unwrap();
}

/// A game whose Nether is open, with a player there, its chunks still to be given.
fn visited() -> Game {
    let mut game = game();
    wild(&mut game);
    game.entities.random = LegacyRandom::new(7);
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    assert!(game.open_dimension(NETHER));
    game.run_console(
        "execute in minecraft:the_nether run tp @a 0.5 -60 0.5",
        true,
    );
    game
}

#[test]
fn skeletons_of_the_valley_appear_apart_from_each_other() {
    let mut game = visited();
    let mut seen: Vec<i32> = Vec::new();
    for _ in 0..600 {
        game.in_dimension(NETHER, |nether| give(nether, "minecraft:soul_sand_valley"));
        game.tick();
        game.in_dimension(NETHER, |nether| {
            let all: Vec<Mob> = nether.mobs().iter().cloned().collect();
            let cell = |mob: &Mob| mob.position.map(|c| c.floor() as i32);
            for one in all.iter().filter(|mob| !seen.contains(&mob.id)) {
                let before = all.iter().filter(|other| other.id < one.id);
                let weight: f64 = before
                    .map(|other| 0.7 / squared(cell(one), cell(other)).sqrt())
                    .sum();
                // Each has had a step since: a little more than the budget.
                assert!(weight * 0.7 <= 0.25, "{weight}");
            }
            seen = all.iter().map(|mob| mob.id).collect();
        });
    }
    assert!(seen.len() > 5, "{}", seen.len());
}

#[test]
fn hoglins_appear_in_the_crimson_forest_and_not_on_nether_wart() {
    let mut game = visited();
    let mut found = 0;
    for _ in 0..600 {
        game.in_dimension(NETHER, |nether| give(nether, "minecraft:crimson_forest"));
        game.tick();
        found = game
            .in_dimension(NETHER, |nether| {
                let mobs = nether.mobs();
                let kind = EntityType::HOGLIN;
                mobs.iter().filter(|mob| mob.species.kind == kind).count()
            })
            .unwrap();
        if found > 0 {
            break;
        }
    }
    assert!(found > 0);

    let mut game = nether("minecraft:crimson_forest");
    game.in_dimension(NETHER, |nether| {
        let at = [3, -60, 3];
        assert!(nether.rule_holds(&HOGLIN, at));
        let wart = Block::NETHER_WART_BLOCK.default_state();
        assert!(nether.chunks.change_block([3, -61, 3], wart, UPDATE_ALL));
        assert!(!nether.rule_holds(&HOGLIN, at));
    })
    .unwrap();
}
