use std::sync::Arc;

use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::light::{ChunkLight, SectionLight};
use blazerod_worldgen::random::LegacyRandom;

use super::super::slime::slime_chunk;
use super::super::tests::lay;
use super::*;
use crate::game::tests::{game_with, join, wild};
use crate::game::{Input, Rules};
use crate::loaded_chunks::LoadedChunk;
use crate::mob::{CHICKEN, COW, DROWNED, PIG, Pack, SHEEP, SLIME, ZOMBIE};
use crate::world_change::UPDATE_ALL;
use blazerod_data::EntityType;
use blazerod_world::save::Difficulty;

fn plains() -> u16 {
    let names = blazerod_data::synced::WORLDGEN_BIOME.registry.entries;
    let at = names.iter().position(|&name| name == "minecraft:plains");
    at.and_then(|at| u16::try_from(at).ok()).unwrap()
}

/// A game on plains of `top` over stone, with a loaded player at the world spawn, at a tick at
/// which creatures are tried. The ground of the player is at y -60.
fn on(top: Block) -> (Game, i32) {
    seeing(top, |_| {}, 3)
}

/// [`on`] with rules changed, after `rounds` of chunks.
fn seeing(top: Block, change: impl FnOnce(&mut Rules), rounds: usize) -> (Game, i32) {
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
    let mut game = game_with(change);
    wild(&mut game);
    // The tests of the cows count the work of the creatures alone.
    game.game_rules.values.spawn_monsters = false;
    let player = join(&mut game, 1);
    for _ in 0..rounds {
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
fn animals_appear_on_grass_far_from_the_player_and_the_spawn_up_to_the_cap() {
    let (mut game, player) = on(Block::GRASS_BLOCK);
    // The draws of this test: with others, the ten may all be of one kind.
    game.entities.random = LegacyRandom::new(15);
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
    // The animals of the plains which the server has.
    let animals = [CHICKEN.kind, COW.kind, PIG.kind, SHEEP.kind];
    for kind in animals {
        assert!(cows.iter().any(|one| one.species.kind == kind), "{kind:?}");
    }
    for cow in cows {
        assert!(animals.contains(&cow.species.kind));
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
        // Not a full cube, so the cell is free, but the box meets it.
        (0, Block::STONE_SLAB, false),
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
    // Not listed where the creature would be.
    let other = lists::Listed {
        kind: "minecraft:cow".to_owned(),
        weight: 999,
        count: [4, 4],
    };
    assert!(!game.spawns_at(&COW, &other, at));
    let cow = game.new_mob(&COW, [30.5, -60.0, 0.5]);
    let bounds = spawn_bounds(&COW, [30.5, -60.0, 0.5]);
    assert!(game.unobstructed(&COW, bounds));
    game.add_entity(Entity::from(cow));
    assert!(!game.unobstructed(&COW, bounds));
    assert!(game.unobstructed(&COW, spawn_bounds(&COW, [32.5, -60.0, 0.5])));
}

#[test]
fn the_first_of_a_pack_is_an_adult_and_one_in_twenty_of_the_others_a_baby() {
    let (mut game, _) = on(Block::GRASS_BLOCK);
    let mut babies = [0, 0];
    for others in [0, 1] {
        for _ in 0..2000 {
            let mob = game.new_mob_of_pack(&COW, [30.5, -60.0, 0.5], others, &mut Pack::default());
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
    let mut random = LegacyRandom::new(2);
    let mut cows = 0;
    for _ in 0..5000 {
        cows += usize::from(lists::pick(creatures, &mut random).unwrap().kind == "minecraft:cow");
        assert!((2..=6).contains(&of("minecraft:horse").pack(&mut random)));
    }
    // 8 of the 50 of the list.
    assert!((700..=900).contains(&cows), "{cows}");
    assert!(lists::pick(&[], &mut random).is_none());
}

/// Every section under a sky of `level`, where the cow would be.
fn under(game: &mut Game, level: u8) {
    let pos = ChunkPos { x: 1, z: 0 };
    let chunk = game.chunks.get(pos).unwrap().chunk.clone();
    let mut light = ChunkLight::absent(chunk.sections().len());
    light.sky.fill(SectionLight::Uniform(level));
    let lit = LoadedChunk::new(chunk, Arc::new(light));
    game.chunks.lit(pos, Ok(Arc::new(lit)), true, false);
}

#[test]
fn an_animal_wants_more_light_than_8() {
    let (mut game, _) = on(Block::GRASS_BLOCK);
    for (level, allowed) in [(8, false), (9, true)] {
        under(&mut game, level);
        assert_eq!(game.on_ground(&COW, [30, -60, 0]), allowed, "{level}");
    }
}

/// `canSpawnEntitiesInChunk` goes by the loading level, not by the simulation distance.
#[test]
fn a_pack_may_wander_into_a_chunk_which_does_not_tick() {
    let change = |rules: &mut Rules| (rules.view_distance, rules.simulation_distance) = (10, 3);
    let (game, _) = seeing(Block::GRASS_BLOCK, change, 40);
    assert!(game.far_enough([7 * 16, -60, 0], ChunkPos { x: 6, z: 0 }));
}

#[test]
fn a_spectator_is_no_player_to_be_far_from() {
    let (mut game, player) = on(Block::GRASS_BLOCK);
    game.rules.spawn.pos = [900, -60, 0];
    let at = [40, -60, 0];
    let chunk = ChunkPos { x: 2, z: 0 };
    let second = join(&mut game, 2);
    let watching = &mut game.players.get_mut(&second).unwrap().player;
    (watching.game_mode, watching.position) = (GameType::Spectator, [40.5, -60.0, 0.5]);
    assert!(game.far_enough(at, chunk));
    let first = &mut game.players.get_mut(&player).unwrap().player;
    first.game_mode = GameType::Spectator;
    assert!(!game.far_enough(at, chunk));
}

/// A column of stone: of the 5 heights drawn, the lowest is dropped, the 3 in the stone
/// are conductors, and only the air above it is walked from.
#[test]
fn a_column_which_starts_in_a_redstone_conductor_is_dropped() {
    let (mut game, _) = on(Block::STONE);
    let mut walked = 0;
    for _ in 0..500 {
        let places = game.spawning.places;
        game.spawn_in(
            ChunkPos { x: 2, z: 0 },
            Category::Creature,
            &mut Round::default(),
        );
        walked += usize::from(game.spawning.places > places);
    }
    assert!((50..200).contains(&walked), "{walked}");
}

const MIDNIGHT: i64 = 18_000;

/// The creatures of `kind` after a second of natural spawning.
fn after_a_second(game: &mut Game, kind: EntityType) -> usize {
    for _ in 0..20 {
        game.tick();
    }
    let found = creatures(game);
    found.iter().filter(|mob| mob.species.kind == kind).count()
}

#[test]
fn zombies_appear_in_the_night_and_not_by_day_nor_in_peaceful() {
    let (mut game, _) = on(Block::STONE);
    game.game_rules.values.spawn_monsters = true;
    assert_eq!(after_a_second(&mut game, EntityType::ZOMBIE), 0);
    game.set_day_time(MIDNIGHT);
    game.rules.difficulty = Difficulty::Peaceful;
    assert_eq!(after_a_second(&mut game, EntityType::ZOMBIE), 0);
    game.rules.difficulty = Difficulty::Easy;
    game.game_rules.values.spawn_monsters = false;
    assert_eq!(after_a_second(&mut game, EntityType::ZOMBIE), 0);
    game.game_rules.values.spawn_monsters = true;
    assert!(after_a_second(&mut game, EntityType::ZOMBIE) > 0);
}

/// The round itself, and the look at each place, follow the list of a structure.
#[test]
fn in_a_swamp_hut_in_the_dark_witches_appear_and_nothing_else() {
    let (mut game, _) = on(Block::STONE);
    game.game_rules.values.spawn_monsters = true;
    game.set_day_time(MIDNIGHT);
    // A hut as large as all that a chunk here may refer to.
    let source = ChunkPos { x: 0, z: 0 };
    let near = |pos: &ChunkPos| pos.x.abs().max(pos.z.abs()) <= 8;
    let loaded = game.chunks.loaded_chunks().map(|(pos, _)| pos);
    let around: Vec<_> = loaded.filter(near).collect();
    let piece = [-200, -64, -200, 200, 0, 200];
    lay(&mut game, "minecraft:swamp_hut", &[piece], source, &around);
    after_a_second(&mut game, EntityType::WITCH);
    let found = creatures(&game);
    let inside: Vec<_> = found
        .iter()
        .filter(|mob| {
            let [x, _, z] = mob.position.map(|c| c.floor() as i32);
            around.contains(&ChunkPos {
                x: x >> 4,
                z: z >> 4,
            })
        })
        .map(|mob| mob.species.kind)
        .collect();
    assert!(!inside.is_empty(), "nothing appeared");
    let witches = inside.iter().all(|&kind| kind == EntityType::WITCH);
    assert!(witches, "{inside:?}");
}

/// How often [`Game::dark_enough`] is asked by [`dark`].
const DRAWS: usize = 10_000;

/// How often [`Game::dark_enough`] agrees, in [`DRAWS`] draws.
fn dark(game: &mut Game) -> usize {
    (0..DRAWS)
        .filter(|_| game.dark_enough([30, -60, 0]))
        .count()
}

#[test]
fn a_monster_wants_the_dark_of_vanillas_draws() {
    let (mut game, _) = on(Block::STONE);
    under(&mut game, 0);
    assert_eq!(dark(&mut game), DRAWS);
    under(&mut game, 15);
    assert_eq!(dark(&mut game), 0);
    // At midnight the open sky leaves a light of 4: 17 in 32 pass the sky, then 4 in 8. That is
    // 2656 on average, give or take six standard deviations of 44.
    game.set_day_time(MIDNIGHT);
    let night = dark(&mut game);
    assert!((2391..=2921).contains(&night), "{night}");
    // A torch is enough: the overworld lets no light of blocks in.
    game.chunks
        .change_block([30, -60, 0], Block::TORCH.default_state(), UPDATE_ALL);
    under(&mut game, 0);
    let pos = ChunkPos { x: 1, z: 0 };
    let chunk = game.chunks.get(pos).unwrap().chunk.clone();
    let mut light = ChunkLight::absent(chunk.sections().len());
    light.block.fill(SectionLight::Uniform(1));
    light.sky.fill(SectionLight::Uniform(0));
    let lit = LoadedChunk::new(chunk, Arc::new(light));
    game.chunks.lit(pos, Ok(Arc::new(lit)), true, true);
    assert_eq!(dark(&mut game), 0);
}

#[test]
fn a_thunderstorm_darkens_the_day_for_the_monsters() {
    let (mut game, _) = on(Block::STONE);
    assert_eq!(dark(&mut game), 0);
    game.set_weather(0, 100_000, true, true);
    for _ in 0..150 {
        game.tick();
    }
    // A light of 5 under the open sky: 17 in 32, then 3 in 8. That is 1992 on average, give or
    // take six standard deviations of 40.
    let storm = dark(&mut game);
    assert!((1753..=2232).contains(&storm), "{storm}");
}

#[test]
fn a_monster_takes_no_glass_and_does_not_appear_far() {
    let (mut game, player) = on(Block::STONE);
    under(&mut game, 0);
    let at = [30, -60, 0];
    let listed = |kind: &str, category| {
        let list = lists::list(plains(), category);
        list.iter().find(|one| one.kind == kind).unwrap()
    };
    let zombie = listed("minecraft:zombie", Category::Monster);
    assert!(game.spawns_at(&ZOMBIE, zombie, at));
    for (ground, allowed) in [(Block::GLASS, false), (Block::OAK_LEAVES, false)] {
        game.chunks
            .change_block([30, -61, 0], ground.default_state(), UPDATE_ALL);
        under(&mut game, 0);
        assert_eq!(game.spawns_at(&ZOMBIE, zombie, at), allowed, "{ground:?}");
    }
    game.chunks
        .change_block([30, -61, 0], Block::GRASS_BLOCK.default_state(), UPDATE_ALL);
    // 180 blocks from the only player.
    game.players.get_mut(&player).unwrap().player.position = [-150.0, -60.0, 0.5];
    under(&mut game, 0);
    assert!(!game.spawns_at(&ZOMBIE, zombie, at));
    under(&mut game, 15);
    let cow = listed("minecraft:cow", Category::Creature);
    assert!(game.spawns_at(&COW, cow, at));
}

/// `ZombieGroupData`.
#[test]
fn the_zombies_of_a_pack_are_young_or_grown_together() {
    let (mut game, _) = on(Block::STONE);
    let mut young_packs = 0;
    for _ in 0..1000 {
        let mut pack_data = Pack::default();
        let pack: Vec<bool> = (0..3)
            .map(|others| {
                let at = [30.5, -60.0, 0.5];
                game.new_mob_of_pack(&ZOMBIE, at, others, &mut pack_data)
                    .baby()
            })
            .collect();
        assert!(pack.iter().all(|&baby| baby == pack[0]), "{pack:?}");
        young_packs += usize::from(pack[0]);
    }
    assert!((25..=80).contains(&young_packs), "{young_packs}");
}

/// By day no other monster appears: slimes do, deep down, in the chunks of the seed.
#[test]
fn slimes_appear_by_day_deep_in_their_chunks_alone() {
    let (mut game, _) = on(Block::STONE);
    game.game_rules.values.spawn_monsters = true;
    let monsters = |game: &Game| -> Vec<(EntityType, [i32; 3])> {
        let found = creatures(game).into_iter();
        let found = found.filter(|mob| mob.species.category == Category::Monster);
        found
            .map(|mob| {
                let block = mob.position.map(|c| c.floor() as i32);
                (mob.species.kind, block)
            })
            .collect()
    };
    let first = (0..2000).find_map(|_| {
        game.tick();
        Some(monsters(&game)).filter(|found| !found.is_empty())
    });
    for (kind, [x, _, z]) in first.expect("a slime") {
        assert_eq!(kind, EntityType::SLIME);
        assert!(slime_chunk(game.world_seed(), x >> 4, z >> 4), "{x} {z}");
    }
}

/// Among the blocks, a slime asks for four times the room of the smallest one.
#[test]
fn a_block_beside_the_place_keeps_a_slime_from_appearing() {
    let (mut game, _) = on(Block::STONE);
    // A place of the chunk 2, 2, which the seed 0 chooses.
    let pos = [40, -60, 40];
    let list = game.mobs_at(Category::Monster, pos).expect("loaded");
    let entry = list.iter().find(|entry| entry.kind == "minecraft:slime");
    let entry = entry.expect("slimes");
    let appears = |game: &mut Game| (0..200).any(|_| game.spawns_at(&SLIME, entry, pos));
    assert!(appears(&mut game));
    game.chunks
        .change_block([41, -60, 40], Block::STONE.default_state(), UPDATE_ALL);
    assert!(!appears(&mut game));
}

/// A drowned takes no ground: it takes water, which nothing else does.
#[test]
fn a_drowned_is_placed_in_water_and_not_on_the_ground() {
    let (mut game, _) = on(Block::STONE);
    game.set_noise_terrain(63);
    game.set_day_time(MIDNIGHT);
    let pos = [30, -60, 0];
    let stands = |game: &mut Game| (0..3000).any(|_| game.on_ground(&DROWNED, pos));
    assert!(!stands(&mut game));
    for y in [-60, -59] {
        let state = Block::WATER.default_state();
        game.chunks.change_block([30, y, 0], state, UPDATE_ALL);
    }
    assert!(!stands(&mut game), "dry below");
    let state = Block::WATER.default_state();
    game.chunks.change_block([30, -61, 0], state, UPDATE_ALL);
    assert!(stands(&mut game));
}
