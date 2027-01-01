use std::sync::Arc;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, Item};
use blazerod_nbt::Compound;
use blazerod_protocol::play::Clientbound;
use blazerod_world::ChunkPos;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::chunk_tickets::ChunkTickets;
use crate::entities::Of;
use crate::game::Game;
use crate::game::movement::tests::{packets, world};
use crate::game::tests::{game, game_with};
use crate::inventory::Stack;
use crate::item_entity::ItemEntity;
use crate::loaded_chunks::LoadedChunk;

/// A mark in each thing a dimension has of its own.
fn mark(game: &mut Game) {
    game.chunks.time = 77;
    game.tickets.set_forced(ChunkPos { x: 3, z: -4 }, true);
    game.entities.weighed = 5;
    game.block_events.mark();
    game.tracker.insert(1, [0.0; 3]);
    game.tracker.insert(2, [0.0; 3]);
    game.tracker.set(2, 1, true);
    game.spawning.columns = 6;
    game.border.absolute_max = 1234;
    game.noise_sea_level = Some(63);
    game.hunts.queue.push_back([1, 2, 3]);
    game.loot.level = LegacyRandom::new(42);
    game.random_ticks.position = 9;
    game.weather.rain_level = 0.5;
    game.weather.thunder_level = 0.25;
    game.night.active = 4;
    game.night.sleeping = 2;
    game.listed.push(31);
    game.dimension = 2;
}

/// Which of the marks of [`mark`] the game has.
fn marks(game: &mut Game) -> [bool; 17] {
    let mut random = game.loot.level.clone();
    [
        game.chunks.time == 77,
        game.tickets
            .forced()
            .any(|pos| pos == ChunkPos { x: 3, z: -4 }),
        game.entities.weighed == 5,
        game.block_events.marked(),
        game.tracker.seen_by(1).next() == Some(2),
        game.spawning.columns == 6,
        game.border.absolute_max == 1234,
        game.noise_sea_level == Some(63),
        game.hunts.queue.front() == Some(&[1, 2, 3]),
        random.next_int() == LegacyRandom::new(42).next_int(),
        game.random_ticks.position == 9,
        game.weather.rain_level == 0.5,
        game.weather.thunder_level == 0.25,
        game.night.active == 4,
        game.night.sleeping == 2,
        game.listed == [31],
        game.dimension == 2,
    ]
}

#[test]
fn a_dimension_swapped_out_leaves_nothing_and_swapped_back_is_as_before() {
    let mut game = game();
    mark(&mut game);
    assert_eq!(marks(&mut game), [true; 17]);
    let mut other = game.new_level(1);
    game.swap_level(&mut other);
    assert_eq!(marks(&mut game), [false; 17]);
    game.swap_level(&mut other);
    assert_eq!(marks(&mut game), [true; 17]);
}

/// What is global stays where it is, and a new dimension is under the settings of the game.
#[test]
fn what_is_global_stays_and_a_new_dimension_has_the_settings() {
    let mut game = game_with(|rules| {
        rules.view_distance = 5;
        rules.simulation_distance = 4;
        rules.max_world_size = 1000;
    });
    game.time = 500;
    game.last_entity_id = 12;
    game.chunks.tnt_inert = true;
    game.chunks.max_chained = Some(7);
    // Neither is what a world starts with.
    game.set_source_conversion(false, true);
    let mut other = game.new_level(1);
    game.swap_level(&mut other);
    assert_eq!((game.time, game.last_entity_id), (500, 12));
    assert!(game.chunks.tnt_inert);
    assert_eq!(game.chunks.max_chained, Some(7));
    assert!(game.chunks.shape_random.is_some());
    assert!(!game.chunks.fluid_rules.water_sources);
    assert!(game.chunks.fluid_rules.lava_sources);
    assert_eq!(game.chunks.time, 500);
    assert_eq!(game.border.absolute_max, 1000);
    let mut tickets = ChunkTickets::new(5, 4);
    let player = ChunkPos { x: 0, z: 0 };
    for held in [&mut tickets, &mut game.tickets] {
        held.add_player(player);
        held.update();
    }
    for x in 0..8 {
        let at = ChunkPos { x, z: 0 };
        assert_eq!(game.tickets.levels(at), tickets.levels(at), "{x}");
    }
}

const NETHER: &str = "minecraft:the_nether";

/// Keeps the chunk at the origin of the dimension in the fields, and gives it, flat.
pub(in crate::game) fn load(game: &mut Game) {
    let biomes = WORLDGEN_BIOME.registry.entries.len() as u16;
    let layers = vec![Layer {
        height: 4,
        block: Block::STONE,
    }];
    let generator = FlatSettings { layers, biome: 0 }.generator(-64, 384, biomes);
    let light = Arc::new(generator.light(true));
    game.tickets.set_forced(ChunkPos { x: 0, z: 0 }, true);
    for (pos, wanted) in game.take_chunk_requests() {
        if wanted {
            let chunk = LoadedChunk::new(generator.generate(pos), light.clone());
            game.chunk_loaded(pos, Ok(Arc::new(chunk)));
        }
    }
}

/// How high the items of the dimension in the fields are.
fn heights(game: &Game) -> Vec<f64> {
    let items: Of<'_, ItemEntity> = game.entities.store.of();
    items.iter().map(|item| item.position[1]).collect()
}

/// A game with a player in the overworld and an item falling in the nether.
fn two_dimensions() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert!(game.open_dimension(NETHER));
    game.in_dimension(NETHER, |nether| {
        load(nether);
        nether.spawn_item(
            // In the middle of the chunk: its hop takes it a few blocks to any side, and only
            // this chunk ticks its entities.
            [8.5, -50.0, 8.5],
            Stack::new(Item::STICK, 1, Compound::new()),
        );
    })
    .unwrap();
    game.take_out(id);
    (game, id)
}

#[test]
fn a_second_dimension_is_ticked_beside_the_first_and_apart_from_it() {
    let (mut game, id) = two_dimensions();
    let time = game.time;
    let mut ticks = 0;
    // Until it has fallen two blocks under where it was dropped.
    while game
        .in_dimension(NETHER, |nether| heights(nether)[0])
        .unwrap()
        > -52.0
    {
        game.tick();
        ticks += 1;
        assert!(ticks < 100, "the item of the nether does not fall");
    }
    // The game time and the clocks are one.
    assert_eq!(game.time, time + ticks);
    assert_eq!(game.dimension, 0);
    assert!(heights(&game).is_empty());
    let (there, players, seen) = game
        .in_dimension(NETHER, |nether| {
            (
                heights(nether),
                nether.players.len(),
                (nether.dimension, nether.chunks.time),
            )
        })
        .unwrap();
    assert_eq!(there.len(), 1);
    assert_eq!(players, 0);
    assert_eq!(seen, (1, time + ticks));
    // Nothing of it reaches the player, who is still in the overworld.
    assert!(game.players.contains_key(&id));
    let told = packets(&mut game, id);
    assert!(
        !told
            .iter()
            .any(|packet| matches!(packet, Clientbound::AddEntity(_))),
        "{told:?}"
    );
}

#[test]
fn the_weather_and_the_queue_of_the_overworld_are_moved_once() {
    let (mut game, id) = two_dimensions();
    game.weather.data.clear_weather_time = 100;
    game.queue.push_back(id);
    game.players.get_mut(&id).unwrap().travel.waits = true;
    game.tick();
    assert_eq!(game.weather.data.clear_weather_time, 99);
    assert_eq!(game.turn, Some(id));
}

#[test]
fn a_game_rule_reaches_the_other_dimensions() {
    let (mut game, _) = two_dimensions();
    game.run_console("gamerule tnt_explodes false", true);
    game.run_console("gamerule water_source_conversion false", true);
    game.run_console("gamerule lava_source_conversion true", true);
    let rules = game.in_dimension(NETHER, |nether| {
        let fluids = &nether.chunks.fluid_rules;
        let sources = [fluids.water_sources, fluids.lava_sources];
        (nether.chunks.tnt_inert, sources)
    });
    assert_eq!(rules, Some((true, [false, true])));
}

#[test]
fn a_dimension_is_opened_once_and_reached_from_any_other() {
    let mut game = game();
    assert!(game.other_levels().is_empty());
    assert_eq!(game.in_dimension(NETHER, |_| ()), None);
    assert!(!game.open_dimension("minecraft:the_moon"));
    assert!(!game.open_dimension("minecraft:overworld"));
    assert!(game.open_dimension("minecraft:the_end"));
    assert!(game.open_dimension(NETHER));
    assert!(!game.open_dimension(NETHER));
    assert_eq!(game.other_levels(), [1, 2]);
    let ran = game.in_dimension(NETHER, |nether| {
        assert!(!nether.open_dimension(NETHER));
        let back = nether.in_dimension("minecraft:overworld", |over| over.dimension);
        let end = nether.in_dimension("minecraft:the_end", |end| end.dimension);
        (back, end, nether.dimension)
    });
    assert_eq!(ran, Some((Some(0), Some(2), 1)));
    assert_eq!((game.dimension, game.other_levels()), (0, vec![1, 2]));
}

/// What keeps a dimension open, each alone.
#[test]
fn a_dimension_is_idle_with_nothing_in_it_and_only_then() {
    let mut game = game();
    assert!(game.open_dimension(NETHER));
    let at = ChunkPos { x: 0, z: 0 };
    game.in_dimension(NETHER, |nether| {
        assert!(nether.is_idle());
        // A ticket, before anything is asked for.
        nether.tickets.set_forced(at, true);
        assert!(!nether.is_idle());
        // The chunks asked for and then given, the ticket gone.
        load(nether);
        // A changed chunk is to be handed over when it leaves.
        let glass = Block::GLASS.default_state();
        assert!(nether.set_block(at, (0, -64, 0), glass).is_some());
        nether.tickets.set_forced(at, false);
        assert!(!nether.is_idle());
        // Released, and not handed over yet.
        nether.take_chunk_requests();
        assert!(nether.chunks.is_empty());
        assert!(!nether.is_idle());
        nether.take_released_chunks();
        assert!(nether.is_idle(), "{:?}", nether.entities.store);
        nether.spawn_item(
            [8.5, -50.0, 8.5],
            Stack::new(Item::STICK, 1, Compound::new()),
        );
        assert!(!nether.is_idle());
    })
    .unwrap();
    // Not while something is in it, never the one in the fields.
    assert!(!game.close_idle_dimension(NETHER));
    assert!(!game.close_idle_dimension("minecraft:overworld"));
    assert!(!game.close_idle_dimension("minecraft:the_end"));
    assert!(game.open_dimension("minecraft:the_end"));
    assert!(game.close_idle_dimension("minecraft:the_end"));
    assert_eq!(game.other_levels(), [1]);
}

/// A player alone keeps a dimension open.
#[test]
fn a_dimension_with_a_player_is_not_idle() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let mut other = game.new_level(1);
    // The players of the overworld, without anything else of it.
    std::mem::swap(&mut game.players, &mut other.players);
    game.swap_level(&mut other);
    assert!(game.chunks.is_empty() && !game.players.is_empty());
    assert!(!game.is_idle());
}
