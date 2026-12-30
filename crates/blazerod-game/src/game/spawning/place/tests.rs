use std::sync::Arc;

use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::game::Input;
use crate::game::tests::{game, join};
use crate::loaded_chunks::LoadedChunk;
use crate::mob::COW;
use crate::world_change::UPDATE_ALL;

fn plains() -> u16 {
    let names = blazerod_data::synced::WORLDGEN_BIOME.registry.entries;
    let at = names.iter().position(|&name| name == "minecraft:plains");
    at.and_then(|at| u16::try_from(at).ok()).unwrap()
}

/// A game on plains of `top` over stone, with a loaded player at the world spawn, at a tick at
/// which creatures are tried. The ground of the player is at y -60.
fn on(top: Block) -> (Game, i32) {
    let layers = [(3, Block::STONE), (1, top)].map(|(height, block)| Layer { height, block });
    let generator = FlatSettings {
        layers: layers.into(),
        biome: plains(),
    }
    .generator(
        -64,
        384,
        blazerod_data::synced::WORLDGEN_BIOME.registry.entries.len() as u16,
    );
    let light = Arc::new(generator.light(true));
    let mut game = game();
    let player = join(&mut game, 1);
    for _ in 0..3 {
        for (pos, wanted) in game.take_chunk_requests() {
            if wanted {
                let chunk = LoadedChunk::new(generator.generate(pos), light.clone());
                game.chunk_loaded(pos, Ok(Arc::new(chunk)));
            }
        }
        game.tick();
    }
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    game.time = 800;
    (game, player)
}

fn creatures(game: &Game) -> Vec<&crate::mob::Mob> {
    let entries = game.entities.store.live();
    entries
        .filter_map(|entry| match &entry.entity {
            Entity::Mob(mob) => Some(&**mob),
            _ => None,
        })
        .collect()
}

fn far(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>() > 576.0
}

#[test]
fn cows_appear_on_grass_far_from_the_player_and_the_spawn_up_to_the_cap() {
    let (mut game, player) = on(Block::GRASS_BLOCK);
    let tried = game.spawn_round().chunks.len();
    let mut most_columns = 0;
    for _ in 0..600 {
        let (columns, places) = (game.spawning.columns, game.spawning.places);
        game.spawn_naturally();
        let drawn = game.spawning.columns - columns;
        most_columns = most_columns.max(drawn);
        // One column for a chunk and a category, 3 packs of 4 places at most for each.
        assert!(drawn <= tried);
        assert!(game.spawning.places - places <= 12 * drawn);
    }
    assert!(most_columns > 0);
    let cows = creatures(&game);
    // The cap of 10, which the last column may pass by 3.
    assert!((10..=13).contains(&cows.len()), "{}", cows.len());
    let spawn = game.rules.spawn.pos.map(|c| f64::from(c) + 0.5);
    let at = game.players[&player].player.position;
    for cow in cows {
        assert_eq!(cow.species.kind, COW.kind);
        let position = cow.body.position;
        assert_eq!(position[1], -60.0);
        assert_eq!(position.map(|c| c.rem_euclid(1.0))[0], 0.5);
        assert!(far(position, at) && far(position, spawn), "{position:?}");
    }
    // At the cap no column is drawn.
    let columns = game.spawning.columns;
    game.spawn_naturally();
    assert_eq!(game.spawning.columns, columns);
}

#[test]
fn the_tick_spawns_at_the_multiples_of_400_only() {
    let (mut game, _) = on(Block::GRASS_BLOCK);
    game.time = 900;
    game.tick();
    assert_eq!(game.spawning.columns, 0);
    game.time = 1199;
    game.tick();
    assert!(game.spawning.columns > 0);
}

#[test]
fn nothing_appears_on_stone_and_nothing_with_the_rule_off() {
    let (mut game, _) = on(Block::STONE);
    for _ in 0..100 {
        game.spawn_naturally();
    }
    assert!(game.spawning.places > 0 && creatures(&game).is_empty());
    let (mut game, _) = on(Block::GRASS_BLOCK);
    game.game_rules.values.spawn_mobs = false;
    game.spawn_naturally();
    assert_eq!(game.spawning.columns, 0);
}

#[test]
fn nothing_within_24_blocks_of_a_player_or_of_the_world_spawn() {
    let (mut game, player) = on(Block::GRASS_BLOCK);
    // The world spawn on the ground, the player beside it.
    let spawn = [0, -60, 0];
    game.rules.spawn.pos = spawn;
    let far = |game: &Game, x: i32| {
        let at = [x, spawn[1], spawn[2]];
        let (cx, cz) = chunk_of(at.map(f64::from));
        game.far_enough(at, ChunkPos { x: cx, z: cz })
    };
    // The player away: the world spawn alone keeps its surroundings.
    game.players.get_mut(&player).unwrap().player.position = [200.5, -60.0, 0.5];
    assert!(!far(&game, 10) && far(&game, 30));
    // The world spawn away: the player alone does.
    game.rules.spawn.pos = [900, -60, 0];
    assert!(!far(&game, 190) && far(&game, 170));
}

#[test]
fn a_place_needs_grass_two_free_blocks_light_and_nobody_in_it() {
    let (mut game, _) = on(Block::GRASS_BLOCK);
    let listed = lists::list(plains(), Category::Creature)
        .iter()
        .find(|one| one.kind == "minecraft:cow")
        .unwrap();
    let at = [30, -60, 0];
    assert!(game.spawns_at(&COW, listed, at));
    let set = |game: &mut Game, dy: i32, block: Block| {
        let pos = [at[0], at[1] + dy, at[2]];
        game.chunks
            .change_block(pos, block.default_state(), UPDATE_ALL);
    };
    for (dy, block, allowed) in [
        (-1, Block::DIRT, false),
        (0, Block::SHORT_GRASS, true),
        (0, Block::RAIL, false),
        (0, Block::FIRE, false),
        (0, Block::WATER, false),
        (1, Block::STONE, false),
        (1, Block::REDSTONE_TORCH, false),
        (1, Block::CACTUS, false),
        (0, Block::WITHER_ROSE, false),
    ] {
        set(&mut game, dy, block);
        assert_eq!(game.spawns_at(&COW, listed, at), allowed, "{block:?}");
        set(&mut game, -1, Block::GRASS_BLOCK);
        set(&mut game, 0, Block::AIR);
        set(&mut game, 1, Block::AIR);
    }
    let cow = game.new_mob(&COW, [30.5, -60.0, 0.5]);
    let bounds = spawn_bounds(&COW, [30.5, -60.0, 0.5]);
    assert!(game.unobstructed(bounds));
    game.add_entity(Entity::from(cow));
    assert!(!game.unobstructed(bounds));
    assert!(game.unobstructed(spawn_bounds(&COW, [32.5, -60.0, 0.5])));
}

#[test]
fn the_first_of_a_pack_is_an_adult_and_one_in_twenty_of_the_others_a_baby() {
    let (mut game, _) = on(Block::GRASS_BLOCK);
    let mut babies = [0, 0];
    for others in [0, 1] {
        for _ in 0..2000 {
            let mob = game.new_mob_of_pack(&COW, [30.5, -60.0, 0.5], others);
            babies[others as usize] += usize::from(mob.baby());
        }
    }
    assert_eq!(babies[0], 0);
    assert!((60..=140).contains(&babies[1]), "{babies:?}");
}

#[test]
fn the_list_of_a_biome_and_the_draws_from_it() {
    let creatures = lists::list(plains(), Category::Creature);
    let of = |kind: &str| creatures.iter().find(|one| one.kind == kind).unwrap();
    assert_eq!(
        (of("minecraft:cow").weight, of("minecraft:cow").count),
        (8, [4, 4])
    );
    assert_eq!(of("minecraft:horse").count, [2, 6]);
    let mut random = LegacyRandom::new(1);
    let mut cows = 0;
    for _ in 0..5000 {
        cows += usize::from(lists::pick(creatures, &mut random).unwrap().kind == "minecraft:cow");
        assert!((2..=6).contains(&of("minecraft:horse").pack(&mut random)));
    }
    // 8 of the 50 of the list.
    assert!((700..=900).contains(&cows), "{cows}");
    assert!(lists::pick(&[], &mut random).is_none());
}
