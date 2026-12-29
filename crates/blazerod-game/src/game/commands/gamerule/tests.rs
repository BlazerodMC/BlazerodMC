//! The messages are those of `en_us` for the keys `GameRuleCommand` sends.

use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_text::english_message;

use super::*;
use crate::game::movement::tests::packets;
use crate::game::tests::{advance, game, join};

fn run(game: &mut Game, line: &str) -> Vec<String> {
    let lines = game.run_console(line, true).lines;
    let plain = |line: String| line.trim_start_matches("System chat: ").to_owned();
    lines.into_iter().map(plain).collect()
}

#[test]
fn a_rule_is_queried_and_set_under_both_names() {
    let mut game = game();
    for (line, answer) in [
        (
            "gamerule random_tick_speed",
            english_message("commands.gamerule.query", &["random_tick_speed", "3"]),
        ),
        (
            "gamerule random_tick_speed 9",
            english_message("commands.gamerule.set", &["random_tick_speed", "9"]),
        ),
        (
            "gamerule minecraft:block_drops false",
            english_message("commands.gamerule.set", &["block_drops", "false"]),
        ),
        (
            "gamerule block_drops",
            english_message("commands.gamerule.query", &["block_drops", "false"]),
        ),
    ] {
        assert_eq!(run(&mut game, line), [answer], "{line}");
    }
    assert_eq!(game.random_tick_speed(), 9);
    assert!(!game.block_drops());
    let Some(Tag::Compound(saved)) = game.take_game_rules() else {
        panic!("saved");
    };
    assert_eq!(saved.get("minecraft:block_drops"), Some(&Tag::Byte(0)));
}

#[test]
fn an_unchanged_value_and_one_out_of_bounds_change_nothing() {
    let mut game = game();
    let unchanged = run(&mut game, "gamerule advance_time true");
    assert_eq!(
        unchanged,
        [english_message(
            "commands.gamerule.not_set",
            &["advance_time", "true"]
        )]
    );
    for line in [
        "gamerule max_snow_accumulation_height 9",
        "gamerule random_tick_speed -1",
        "gamerule block_drops 1",
        "gamerule keep_inventory true",
    ] {
        assert!(!run(&mut game, line).is_empty(), "{line}");
    }
    assert!(game.take_game_rules().is_none());
}

/// `onGameRuleChanged`: clients stop their clocks with `advance_time`.
#[test]
fn stopping_the_time_tells_the_clocks() {
    let mut game = game();
    let id = join(&mut game, 1);
    advance(&mut game);
    packets(&mut game, id);
    run(&mut game, "gamerule advance_time false");
    let rates: Vec<f32> = packets(&mut game, id)
        .iter()
        .filter_map(|packet| match packet {
            Clientbound::SetTime(set) => Some(&set.clocks.0),
            _ => None,
        })
        .flatten()
        .map(|(_, clock)| clock.rate)
        .collect();
    assert_eq!(rates, [0.0, 0.0]);
}
