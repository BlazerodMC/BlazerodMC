use blazerod_nbt::{Compound, Tag};

use super::GameRules;
use crate::game::tests::game;

type Change = fn(&mut GameRules);

fn saved(said: &[(&str, Tag)]) -> Compound {
    let mut rules = Compound::new();
    for (name, value) in said {
        rules.insert(*name, value.clone());
    }
    rules
}

/// The rules of a world whose file says `said` and nothing else.
fn read(said: &[(&str, Tag)]) -> GameRules {
    let mut game = game();
    assert!(game.load_game_rules(&Tag::Compound(saved(said))));
    game.game_rules.values
}

/// The defaults with `change`.
fn changed(change: Change) -> GameRules {
    let mut rules = GameRules::default();
    change(&mut rules);
    rules
}

#[test]
fn each_rule_is_read_under_its_name() {
    assert_eq!(read(&[]), GameRules::default());
    let flags: [(&str, i8, Change); 15] = [
        ("advance_time", 0, |r| r.advance_time = false),
        ("advance_weather", 0, |r| r.advance_weather = false),
        ("block_drops", 0, |r| r.block_drops = false),
        ("drowning_damage", 0, |r| r.drowning_damage = false),
        ("entity_drops", 0, |r| r.entity_drops = false),
        ("ender_pearls_vanish_on_death", 0, |r| {
            r.ender_pearls_vanish_on_death = false;
        }),
        ("fall_damage", 0, |r| r.fall_damage = false),
        ("fire_damage", 0, |r| r.fire_damage = false),
        ("freeze_damage", 0, |r| r.freeze_damage = false),
        ("lava_source_conversion", 1, |r| {
            r.lava_source_conversion = true;
        }),
        ("natural_health_regeneration", 0, |r| {
            r.natural_health_regeneration = false;
        }),
        ("player_movement_check", 0, |r| {
            r.player_movement_check = false;
        }),
        ("spread_vines", 0, |r| r.spread_vines = false),
        ("water_source_conversion", 0, |r| {
            r.water_source_conversion = false;
        }),
        ("tnt_explodes", 0, |r| r.tnt_explodes = false),
    ];
    for (name, value, change) in flags {
        let name = format!("minecraft:{name}");
        let found = read(&[(&name, Tag::Byte(value))]);
        assert_eq!(found, changed(change), "{name}");
    }
}

/// Vanilla refuses a value out of the bounds of its rule: the default stays.
#[test]
fn a_number_out_of_its_bounds_leaves_the_default() {
    type Field = fn(&GameRules) -> i32;
    let speed: Field = |r| r.random_tick_speed;
    let radius: Field = |r| r.fire_spread_radius_around_player;
    let height: Field = |r| r.max_snow_accumulation_height;
    let writes: Field = |r| r.max_block_modifications;
    let sleeping: Field = |r| r.players_sleeping_percentage;
    for (name, field, said, found) in [
        ("random_tick_speed", speed, 0, 0),
        ("random_tick_speed", speed, 100, 100),
        ("random_tick_speed", speed, -1, 3),
        ("fire_spread_radius_around_player", radius, 64, 64),
        ("fire_spread_radius_around_player", radius, -1, -1),
        ("fire_spread_radius_around_player", radius, -5, 128),
        ("max_block_modifications", writes, 1, 1),
        ("max_block_modifications", writes, 0, 32_768),
        ("max_snow_accumulation_height", height, 0, 0),
        ("max_snow_accumulation_height", height, 8, 8),
        ("max_snow_accumulation_height", height, 9, 1),
        ("max_snow_accumulation_height", height, -1, 1),
        ("players_sleeping_percentage", sleeping, 0, 0),
        ("players_sleeping_percentage", sleeping, 101, 101),
        ("players_sleeping_percentage", sleeping, -1, 100),
    ] {
        let name = format!("minecraft:{name}");
        let rules = read(&[(&name, Tag::Int(said))]);
        assert_eq!(field(&rules), found, "{name} {said}");
    }
}

/// `Codec.BOOL` and `Codec.INT` take a number of any type.
#[test]
fn the_game_rules_are_read_from_numbers_of_any_type() {
    let said = [
        ("minecraft:block_drops", Tag::Int(0)),
        ("minecraft:lava_source_conversion", Tag::Double(0.5)),
        ("minecraft:random_tick_speed", Tag::Byte(9)),
        ("minecraft:players_sleeping_percentage", Tag::Long(40)),
    ];
    let expected = changed(|r| {
        r.block_drops = false;
        r.lava_source_conversion = true;
        r.random_tick_speed = 9;
        r.players_sleeping_percentage = 40;
    });
    assert_eq!(read(&said), expected);
}

/// Only a change is to be saved, over what the file held.
#[test]
fn a_change_is_saved_with_what_the_file_held() {
    let mut game = game();
    let other = ("minecraft:keep_inventory", Tag::Byte(1));
    assert!(game.load_game_rules(&Tag::Compound(saved(&[other]))));
    assert!(game.take_game_rules().is_none());
    game.set_game_rules(changed(|r| {
        r.random_tick_speed = 7;
        r.max_snow_accumulation_height = 4;
    }));
    assert_eq!(game.random_ticks.snow_height, 4);
    assert_eq!(game.random_tick_speed(), 7);
    let Some(Tag::Compound(written)) = game.take_game_rules() else {
        panic!("saved");
    };
    assert_eq!(written.get("minecraft:keep_inventory"), Some(&Tag::Byte(1)));
    assert_eq!(
        written.get("minecraft:random_tick_speed"),
        Some(&Tag::Int(7))
    );
    assert_eq!(written.get("minecraft:block_drops"), Some(&Tag::Byte(1)));
    assert!(game.take_game_rules().is_none());
    assert!(!game.load_game_rules(&Tag::Int(1)));
}
