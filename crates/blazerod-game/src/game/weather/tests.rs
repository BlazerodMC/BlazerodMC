use std::sync::Arc;

use blazerod_data::{Block, Item, SoundEvent, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::GameEventKind;
use blazerod_world::chunk::Chunk;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::light::SectionLight;
use blazerod_world::save::GameType;
use blazerod_world::section;

use super::*;
use crate::arrow::Arrow;
use crate::collision::BlockView;
use crate::game::movement::tests::{advance as tick, entered, packets};
use crate::game::sleeping::tests::{NIGHT, asleep, bedroom, click};
use crate::game::tests::{advance, game, join};
use crate::inventory::Stack;
use crate::loaded_chunks::LoadedChunk;
use crate::world_change::UPDATE_ALL;

/// The weather events `id` was sent since the last call.
fn told(game: &mut Game, id: i32) -> Vec<(GameEventKind, f32)> {
    use GameEventKind::*;
    let weather = [
        StartRaining,
        StopRaining,
        RainLevelChange,
        ThunderLevelChange,
    ];
    let packets = packets(game, id);
    let events = packets.iter().filter_map(|packet| match packet {
        Clientbound::GameEvent(sent) => Some((sent.event, sent.param)),
        _ => None,
    });
    events
        .filter(|(event, _)| weather.contains(event))
        .collect()
}

fn ticks(game: &mut Game, count: u32) {
    for _ in 0..count {
        game.tick_weather();
    }
}

#[test]
fn rain_starts_once_its_level_passes_a_fifth() {
    let mut game = game();
    let id = join(&mut game, 1);
    told(&mut game, id);
    game.set_weather(0, 1000, true, false);
    ticks(&mut game, 1);
    assert_eq!(
        told(&mut game, id),
        [(GameEventKind::RainLevelChange, 0.01)]
    );
    ticks(&mut game, 18);
    let events = told(&mut game, id);
    assert_eq!(events.len(), 18);
    assert!(events.iter().all(|e| e.0 == GameEventKind::RainLevelChange));
    // The twentieth step of a `float` is just over a fifth.
    assert!(!game.is_raining());
    ticks(&mut game, 1);
    let level = game.weather.rain_level;
    assert_eq!(
        told(&mut game, id),
        [
            (GameEventKind::RainLevelChange, level),
            (GameEventKind::StartRaining, 0.0),
            (GameEventKind::RainLevelChange, level),
            (GameEventKind::ThunderLevelChange, 0.0),
        ]
    );
    ticks(&mut game, 100);
    assert_eq!(game.weather.rain_level, 1.0);
    told(&mut game, id);
    ticks(&mut game, 1);
    assert_eq!(told(&mut game, id), []);
    game.set_weather(1000, 0, false, false);
    // A step more than up, for the same reason.
    ticks(&mut game, 101);
    assert!(told(&mut game, id).contains(&(GameEventKind::StopRaining, 0.0)));
    assert_eq!(game.weather.rain_level, 0.0);
}

#[test]
fn the_timers_draw_their_durations_and_flip_when_they_end() {
    let mut game = game();
    ticks(&mut game, 1);
    let data = game.weather.data;
    assert!((12_000..=180_000).contains(&data.rain_time), "{data:?}");
    assert!((12_000..=180_000).contains(&data.thunder_time), "{data:?}");
    assert!(!data.raining && !data.thundering);

    game.weather.data.rain_time = 1;
    game.weather.data.thunder_time = 1;
    ticks(&mut game, 1);
    let data = game.weather.data;
    assert!(data.raining && data.thundering);
    ticks(&mut game, 1);
    let data = game.weather.data;
    assert!((12_000..=24_000).contains(&data.rain_time), "{data:?}");
    assert!((3_600..=15_600).contains(&data.thunder_time), "{data:?}");
}

#[test]
fn a_clear_weather_stops_the_rain_and_counts_down() {
    let mut game = game();
    game.weather.data = WeatherData {
        clear_weather_time: 2,
        rain_time: 500,
        thunder_time: 500,
        raining: true,
        thundering: false,
    };
    ticks(&mut game, 1);
    let expected = WeatherData {
        clear_weather_time: 1,
        // Each is left one tick from a new draw, unless its weather was on.
        rain_time: 0,
        thunder_time: 1,
        raining: false,
        thundering: false,
    };
    assert_eq!(game.weather.data, expected);
}

#[test]
fn thunder_is_drawn_before_rain_each_from_the_range_of_its_state() {
    for (raining, thundering) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut game = game();
        let data = WeatherData {
            raining,
            thundering,
            ..WeatherData::default()
        };
        game.weather.data = data;
        let mut random = game.loot.level.clone();
        let mut draw = |(low, high)| random.next_int_between(low, high);
        let thunder_time = draw(if thundering {
            THUNDER_DURATION
        } else {
            THUNDER_DELAY
        });
        let rain_time = draw(if raining { RAIN_DURATION } else { RAIN_DELAY });
        ticks(&mut game, 1);
        let expected = WeatherData {
            thunder_time,
            rain_time,
            ..data
        };
        assert_eq!(game.weather.data, expected);
    }
}

#[test]
fn a_timer_flips_its_weather_only_on_reaching_zero() {
    for on in [false, true] {
        let mut game = game();
        game.weather.data = WeatherData {
            clear_weather_time: 0,
            rain_time: 2,
            thunder_time: 2,
            raining: on,
            thundering: on,
        };
        for (time, is_on) in [(1, on), (0, !on)] {
            ticks(&mut game, 1);
            let expected = WeatherData {
                clear_weather_time: 0,
                rain_time: time,
                thunder_time: time,
                raining: is_on,
                thundering: is_on,
            };
            assert_eq!(game.weather.data, expected);
        }
    }
}

#[test]
fn a_clear_weather_leaves_a_running_thunder_at_zero() {
    let mut game = game();
    game.weather.data = WeatherData {
        clear_weather_time: 1,
        rain_time: 500,
        thunder_time: 500,
        raining: false,
        thundering: true,
    };
    ticks(&mut game, 1);
    let expected = WeatherData {
        rain_time: 1,
        ..WeatherData::default()
    };
    assert_eq!(game.weather.data, expected);
}

#[test]
fn without_advance_weather_the_timers_stay_and_the_levels_still_move() {
    let mut game = game();
    game.set_weather_rule(false);
    game.set_weather(0, 1, true, true);
    ticks(&mut game, 5);
    assert_eq!(game.weather.data.rain_time, 1);
    assert!(game.weather.data.raining);
    assert!(game.weather.rain_level > 0.0 && game.weather.thunder_level > 0.0);
}

#[test]
fn one_who_enters_the_rain_is_told_of_it() {
    let mut game = game();
    let id = join(&mut game, 1);
    advance(&mut game);
    assert_eq!(told(&mut game, id), []);
    game.weather.rain_level = 0.5;
    game.weather.thunder_level = 0.5;
    game.set_weather_rule(false);
    let other = join(&mut game, 2);
    assert_eq!(
        told(&mut game, other),
        [
            (GameEventKind::StartRaining, 0.0),
            (GameEventKind::RainLevelChange, 0.5),
            (GameEventKind::ThunderLevelChange, 0.25),
        ]
    );
}

#[test]
fn a_saved_weather_is_loaded_with_its_levels() {
    let mut game = game();
    game.set_weather(0, 700, true, true);
    let saved = game.weather();
    let mut other = crate::game::tests::game();
    assert!(other.load_weather(&saved));
    assert_eq!(other.weather.data, game.weather.data);
    assert_eq!(other.weather(), saved);
    assert_eq!(other.weather.rain_level, 1.0);
    assert_eq!(other.weather.thunder_level, 1.0);
    let Tag::Compound(mut partial) = saved else {
        panic!("not a compound");
    };
    partial.insert("rain_time", Tag::String("no".into()));
    let mut third = crate::game::tests::game();
    assert!(!third.load_weather(&Tag::Compound(partial)));
    assert!(!third.load_weather(&Tag::Compound(Compound::new())));
    assert!(!third.load_weather(&Tag::Int(1)));
    assert_eq!(third.weather.data, WeatherData::default());
}

#[test]
fn a_night_slept_through_ends_the_rain() {
    for advance_weather in [true, false] {
        let (mut game, id) = asleep(Block::RED_BED);
        game.set_weather_rule(advance_weather);
        game.set_weather(0, 100_000, true, true);
        game.weather.rain_level = 1.0;
        for _ in 0..101 {
            advance(&mut game);
        }
        assert_eq!(game.players[&id].player.sleeping, None);
        let data = game.weather.data;
        assert_eq!(data.raining, !advance_weather, "{data:?}");
        assert_eq!(data.thundering, !advance_weather, "{data:?}");
    }
    // Not without a sleeper.
    let (mut game, _) = bedroom(Block::RED_BED);
    game.set_day_time(NIGHT);
    game.set_weather(0, 100_000, true, false);
    game.weather.rain_level = 1.0;
    advance(&mut game);
    assert!(game.weather.data.raining);
}

/// The cell of the feet at the spawn, on stone, open to the sky.
const FEET: [i32; 3] = [0, -60, 0];

/// A survival player in a flat land of `biome`, with the light of the sky unless it is `dark`.
pub(crate) fn land(biome: &str, dark: bool) -> (Game, i32) {
    land_edited(biome, dark, |chunk| chunk)
}

/// The same, each chunk as `edit` leaves it.
fn land_edited(biome: &str, dark: bool, edit: impl Fn(Chunk) -> Chunk) -> (Game, i32) {
    let names = WORLDGEN_BIOME.registry.entries;
    let biome = names.iter().position(|&name| name == biome).unwrap() as u16;
    let layers = vec![Layer {
        height: 4,
        block: Block::STONE,
    }];
    let generator = FlatSettings { layers, biome }.generator(-64, 384, names.len() as u16);
    let mut light = generator.light(true);
    if dark {
        light.sky.fill(SectionLight::Uniform(0));
    }
    let light = Arc::new(light);
    let (mut game, id) = entered(GameType::Survival);
    for (pos, wanted) in game.take_chunk_requests() {
        if wanted {
            let chunk = LoadedChunk::new(edit(generator.generate(pos)), light.clone());
            game.chunk_loaded(pos, Ok(Arc::new(chunk)));
        }
    }
    for _ in 0..30 {
        tick(&mut game, &[]);
    }
    packets(&mut game, id);
    (game, id)
}

pub(crate) fn pour(game: &mut Game) {
    game.set_weather_rule(false);
    game.weather.data.raining = true;
    game.weather.rain_level = 1.0;
}

pub(crate) fn set(game: &mut Game, at: [i32; 3], block: Block) {
    let state = block.default_state();
    assert!(game.chunks.change_block(at, state, UPDATE_ALL));
}

#[test]
fn it_rains_where_the_sky_is_open_in_a_biome_warm_enough() {
    let (mut game, _) = land("minecraft:plains", false);
    assert_eq!(game.precipitation_at(FEET), None);
    pour(&mut game);
    assert!(game.is_raining_at(FEET));
    // Inside the ground.
    assert!(!game.is_raining_at([0, -61, 0]));
    set(&mut game, [0, -57, 0], Block::GLASS);
    assert!(!game.is_raining_at(FEET));
    assert!(!game.is_raining_at([0, -57, 0]));
    assert!(game.is_raining_at([0, -56, 0]));
    assert!(!game.is_raining_at([10_000, -60, 0]), "not loaded");

    for (biome, falls) in [
        ("minecraft:desert", None),
        ("minecraft:snowy_plains", Some(Precipitation::Snow)),
    ] {
        let (mut game, _) = land(biome, false);
        pour(&mut game);
        assert_eq!(game.precipitation_at(FEET), falls, "{biome}");
    }
    let (mut game, _) = land("minecraft:plains", true);
    pour(&mut game);
    assert_eq!(game.precipitation_at(FEET), None, "no sky light");
}

#[test]
fn the_rain_puts_out_a_burning_player_who_is_under_it() {
    for (biome, roofed, out) in [
        ("minecraft:plains", false, true),
        ("minecraft:plains", true, false),
        ("minecraft:desert", false, false),
    ] {
        let (mut game, id) = land(biome, false);
        if roofed {
            set(&mut game, [0, -57, 0], Block::GLASS);
        }
        pour(&mut game);
        game.players.get_mut(&id).unwrap().player.fire_ticks = 100;
        tick(&mut game, &[]);
        let fire = game.players[&id].player.fire_ticks;
        assert_eq!(fire < 0, out, "{biome} {roofed} {fire}");
        let hiss = i32::from(SoundEvent::ENTITY_GENERIC_EXTINGUISH_FIRE.id());
        let hissed = packets(&mut game, id)
            .iter()
            .any(|p| matches!(p, Clientbound::Sound(s) if s.sound.registered().unwrap() == hiss));
        assert_eq!(hissed, out, "{biome} {roofed}");
    }
}

#[test]
fn a_storm_is_dark_enough_to_sleep_by_day_where_rain_is_not() {
    let (mut game, id) = bedroom(Block::RED_BED);
    game.set_weather_rule(false);
    let edges = [
        (12_522, false),
        (12_523, true),
        (23_477, true),
        (23_478, false),
    ];
    for (time, dark) in edges {
        game.set_day_time(time);
        assert_eq!(game.is_dark(), dark, "{time}");
    }
    game.set_day_time(6000);
    game.weather.rain_level = 1.0;
    assert!(!game.is_dark());
    game.weather.thunder_level = 1.0;
    assert!(game.is_dark());
    click(&mut game, id);
    assert!(game.players[&id].player.sleeping.is_some());
}

#[test]
fn farmland_in_the_rain_is_watered() {
    for (roofed, moisture) in [(false, 7), (true, 2)] {
        let (mut game, _) = land("minecraft:plains", false);
        let farmland = Block::FARMLAND.default_state();
        let farmland = farmland.with_property("moisture", "3").unwrap();
        assert!(game.chunks.change_block(FEET, farmland, UPDATE_ALL));
        if roofed {
            set(&mut game, [0, -57, 0], Block::GLASS);
        }
        pour(&mut game);
        game.random_tick(FEET, farmland);
        let now = game.chunks.block_state(0, -60, 0).unwrap();
        assert_eq!(now.get(properties::MOISTURE), Some(moisture), "{roofed}");
    }
}

/// `Codec.INT` and `Codec.BOOL` take a number of any type.
#[test]
fn a_weather_is_read_from_numbers_of_any_type() {
    let mut saved = Compound::new();
    saved.insert("clear_weather_time", Tag::Long((1 << 32) + 7));
    saved.insert("rain_time", Tag::Double(-2.5));
    saved.insert("thunder_time", Tag::Short(300));
    saved.insert("raining", Tag::Int(256));
    saved.insert("thundering", Tag::Float(0.0));
    let mut game = game();
    assert!(game.load_weather(&Tag::Compound(saved)));
    let expected = WeatherData {
        clear_weather_time: 7,
        rain_time: -2,
        thunder_time: 300,
        raining: true,
        thundering: false,
    };
    assert_eq!(game.weather.data, expected);
}

/// A chunk holds a biome for each block, already zoomed: two blocks of one quart may differ,
/// and each is read as stored.
#[test]
fn the_biome_of_a_block_is_the_one_its_chunk_stores() {
    let names = WORLDGEN_BIOME.registry.entries;
    let desert = names.iter().position(|&name| name == "minecraft:desert");
    let desert = desert.unwrap() as u16;
    // In each chunk, the block 1, -60, 1.
    let (mut game, _) = land_edited("minecraft:plains", false, |chunk| {
        let mut sections = chunk.sections().to_vec();
        let biomes = Arc::make_mut(&mut sections[0]).biomes_mut();
        biomes.set(section::index(1, 4, 1), desert);
        Chunk::new(chunk.pos(), chunk.min_y(), sections)
    });
    pour(&mut game);
    assert!(!game.is_raining_at([1, -60, 1]));
    for beside in [[0, -60, 0], [2, -60, 1], [1, -60, 2], [1, -59, 1]] {
        assert!(game.is_raining_at(beside), "{beside:?}");
    }
}

/// A fire met in the same tick relights nobody under the rain.
#[test]
fn the_rain_wins_over_a_fire_of_the_same_tick() {
    for raining in [true, false] {
        let (mut game, id) = land("minecraft:plains", false);
        if raining {
            pour(&mut game);
        }
        set(&mut game, FEET, Block::SOUL_FIRE);
        game.players.get_mut(&id).unwrap().player.fire_ticks = 100;
        tick(&mut game, &[]);
        let player = &game.players[&id].player;
        assert!(player.health < 20.0);
        assert_eq!(player.fire_ticks <= 0, raining, "{}", player.fire_ticks);
    }
}

/// `isInRain`: rain at the head puts fire out while the cell of the feet is under what
/// stops it.
#[test]
fn rain_at_the_head_puts_fire_out() {
    for (roofed, burns) in [(false, false), (true, true)] {
        let (mut game, id) = land("minecraft:plains", false);
        pour(&mut game);
        // Standing on a slab, whose cell the feet are in.
        set(&mut game, FEET, Block::STONE_SLAB);
        if roofed {
            set(&mut game, [0, -56, 0], Block::STONE);
        }
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.position = [0.5, -59.5, 0.5];
        playing.player.fire_ticks = 100;
        game.tick_hazards();
        assert!(!game.is_raining_at(FEET));
        assert_eq!(game.players[&id].player.fire_ticks > 0, burns, "{roofed}");
    }
}

#[test]
fn rain_puts_a_burning_arrow_out_under_the_open_sky() {
    for (roofed, burns) in [(false, false), (true, true)] {
        let (mut game, _) = land("minecraft:plains", false);
        pour(&mut game);
        if roofed {
            set(&mut game, [0, -56, 0], Block::STONE);
        }
        let at = [0.5, -58.5, 0.5];
        let ammunition = Stack::new(Item::ARROW, 1, Compound::new());
        let mut arrow = Arrow::new(900_000, 1, at, ammunition);
        arrow.fire = 2000;
        game.add_entity(arrow);
        game.tick();
        let fire = game.entities.store.get::<Arrow>(900_000).unwrap().fire;
        assert_eq!(fire > 0, burns, "{roofed} {fire}");
    }
}
