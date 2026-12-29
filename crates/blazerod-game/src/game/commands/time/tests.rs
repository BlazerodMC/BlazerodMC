//! The messages are those of `en_us` for the keys `TimeCommand` sends.

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_text::english_message;

use super::*;
use crate::game::Input;
use crate::game::clock::OVERWORLD_CLOCK;
use crate::game::commands::CommandRules;
use crate::game::movement::tests::packets;
use crate::game::sleeping::tests::{NIGHT, asleep, bedroom, click};
use crate::game::tests::{advance, game, join};

fn run(game: &mut Game, line: &str) -> Vec<String> {
    let lines = game.run_console(line, true).lines;
    let plain = |line: String| line.trim_start_matches("System chat: ").to_owned();
    lines.into_iter().map(plain).collect()
}

/// What `id` was told of the clocks: of each, its rank, time and rate.
fn told(game: &mut Game, id: i32) -> Vec<(i32, i64, f32)> {
    let packets = packets(game, id);
    let sets = packets.iter().filter_map(|packet| match packet {
        Clientbound::SetTime(set) => Some(set),
        _ => None,
    });
    let clocks = sets.flat_map(|set| &set.clocks.0);
    let clocks = clocks.map(|(clock, state)| (clock.0, state.total_ticks.0, state.rate));
    clocks.collect()
}

#[test]
fn each_form_changes_the_clock_and_answers_as_vanilla() {
    let mut game = game();
    for (line, answer, time) in [
        (
            "time set 1000",
            english_message(
                "commands.time.set.absolute",
                &["minecraft:overworld", "1000"],
            ),
            1000,
        ),
        (
            "time set 2d",
            english_message(
                "commands.time.set.absolute",
                &["minecraft:overworld", "48000"],
            ),
            48_000,
        ),
        (
            "time add 1.5s",
            english_message(
                "commands.time.set.absolute",
                &["minecraft:overworld", "48030"],
            ),
            48_030,
        ),
        (
            "time add -1d",
            english_message(
                "commands.time.set.absolute",
                &["minecraft:overworld", "24030"],
            ),
            24_030,
        ),
        (
            "time add -9d",
            english_message("commands.time.set.absolute", &["minecraft:overworld", "0"]),
            0,
        ),
        (
            "time set noon",
            english_message(
                "commands.time.set.time_marker",
                &["minecraft:overworld", "minecraft:noon"],
            ),
            6000,
        ),
        // Past it: the next day's.
        (
            "time set minecraft:day",
            english_message(
                "commands.time.set.time_marker",
                &["minecraft:overworld", "minecraft:day"],
            ),
            25_000,
        ),
        (
            "time set midnight",
            english_message(
                "commands.time.set.time_marker",
                &["minecraft:overworld", "minecraft:midnight"],
            ),
            42_000,
        ),
        // A marker which commands do not suggest.
        (
            "time set wake_up_from_sleep",
            english_message(
                "commands.time.set.time_marker",
                &["minecraft:overworld", "minecraft:wake_up_from_sleep"],
            ),
            48_000,
        ),
    ] {
        assert_eq!(run(&mut game, line), [answer], "{line}");
        assert_eq!(game.day_time(), time, "{line}");
    }
}

#[test]
fn what_changes_nothing_or_names_nothing_is_an_error() {
    let mut game = game();
    run(&mut game, "time set 6000");
    for (line, answer) in [
        (
            "time set 6000",
            english_message(
                "commands.time.set.already_at_time",
                &["minecraft:overworld", "6000"],
            ),
        ),
        (
            "time set noon",
            english_message(
                "commands.time.set.already_at_time_marker",
                &["minecraft:overworld", "minecraft:noon"],
            ),
        ),
        (
            "time set nap",
            english_message(
                "commands.time.no_time_marker_found",
                &["minecraft:nap", "minecraft:overworld"],
            ),
        ),
        (
            "time of the_end set noon",
            english_message(
                "commands.time.no_time_marker_found",
                &["minecraft:noon", "minecraft:the_end"],
            ),
        ),
        (
            "time resume",
            english_message(
                "commands.time.pause.already_running",
                &["minecraft:overworld"],
            ),
        ),
        (
            "time rate 1",
            english_message(
                "commands.time.rate.already_same",
                &["minecraft:overworld", "1.0"],
            ),
        ),
        (
            "time of the_end query day",
            english_message(
                "commands.time.wrong_timeline_for_clock",
                &["minecraft:day", "minecraft:the_end"],
            ),
        ),
    ] {
        assert_eq!(run(&mut game, line), [answer], "{line}");
    }
    run(&mut game, "time pause");
    assert_eq!(
        run(&mut game, "time pause"),
        [english_message(
            "commands.time.pause.already_paused",
            &["minecraft:overworld"]
        )]
    );
    // What is no time may be a marker: an identifier takes `-1` and `1y`, as in Brigadier.
    for (line, error) in [
        (
            "time set -1",
            &english_message(
                "commands.time.no_time_marker_found",
                &["minecraft:-1", "minecraft:overworld"],
            ),
        ),
        (
            "time add 1y",
            &english_message("argument.time.invalid_unit", &[]),
        ),
        (
            "time of moon pause",
            &english_message(
                "argument.resource.not_found",
                &["minecraft:moon", "minecraft:world_clock"],
            ),
        ),
        (
            "time rate 1001",
            &english_message("argument.float.big", &["1000.0", "1001.0"]),
        ),
    ] {
        let lines = run(&mut game, line);
        assert!(lines[0].starts_with(error), "{line}: {lines:?}");
    }
    assert_eq!(game.day_time(), 6000);
}

#[test]
fn queries_read_the_clock_and_its_timelines() {
    let mut game = game();
    run(&mut game, "time set 193000");
    for (line, answer) in [
        (
            "time query time",
            english_message(
                "commands.time.query.absolute",
                &["minecraft:overworld", "193000"],
            ),
        ),
        (
            "time query day",
            english_message("commands.time.query.timeline", &["minecraft:day", "1000"]),
        ),
        (
            "time query day repetition",
            english_message(
                "commands.time.query.timeline.repetitions",
                &["minecraft:day", "8"],
            ),
        ),
        (
            "time query moon",
            english_message("commands.time.query.timeline", &["minecraft:moon", "1000"]),
        ),
        (
            "time of overworld query moon repetition",
            english_message(
                "commands.time.query.timeline.repetitions",
                &["minecraft:moon", "1"],
            ),
        ),
        (
            "time query gametime",
            english_message("commands.time.query.gametime", &["100"]),
        ),
    ] {
        assert_eq!(run(&mut game, line), [answer], "{line}");
    }
}

#[test]
fn everyone_is_told_of_a_change_and_the_clocks_run_at_their_rate() {
    let mut game = game();
    let id = join(&mut game, 1);
    told(&mut game, id);
    run(&mut game, "time set 7000");
    assert_eq!(told(&mut game, id), [(0, 7000, 1.0)]);
    run(&mut game, "time rate 2.5");
    assert_eq!(told(&mut game, id), [(0, 7000, 2.5)]);
    run(&mut game, "time of the_end pause");
    assert_eq!(told(&mut game, id), [(1, 100, 0.0)]);
    advance(&mut game);
    advance(&mut game);
    assert_eq!(game.day_time(), 7005);
    assert_eq!(game.clock_state(1).1.total_ticks.0, 100);
    run(&mut game, "time of the_end resume");
    advance(&mut game);
    assert_eq!(game.clock_state(1).1.total_ticks.0, 101);
    // `advance_time` stops every clock, whatever each says.
    game.set_night_rules(100, false);
    told(&mut game, id);
    run(&mut game, "time add 10");
    assert_eq!(told(&mut game, id), [(0, 7017, 0.0)]);
    advance(&mut game);
    assert_eq!(game.day_time(), 7017);
    // What is kept, then read again.
    let saved = game.clocks();
    let mut read = crate::game::tests::game();
    assert!(read.load_clocks(&saved));
    assert_eq!(read.day_time(), 7017);
    assert_eq!(read.clock_state(0).1.rate, 2.5);
    assert_eq!(read.clocks(), saved);
}

#[test]
fn a_sleeper_wakes_with_the_day_and_a_bed_takes_one_at_night() {
    let (mut game, id) = asleep(Block::RED_BED);
    run(&mut game, "time set day");
    advance(&mut game);
    assert!(game.players[&id].player.sleeping.is_none());

    let (mut game, id) = bedroom(Block::RED_BED);
    run(&mut game, "time set day");
    click(&mut game, id);
    assert!(game.players[&id].player.sleeping.is_none());
    run(&mut game, &format!("time set {NIGHT}"));
    click(&mut game, id);
    assert!(game.players[&id].player.sleeping.is_some());
}

/// What the server suggests to `id` for `line`.
fn suggested(game: &mut Game, id: i32, line: &str) -> Vec<String> {
    let request = Input::Suggest {
        id: 3,
        command: line.to_owned(),
    };
    game.input(id, request).unwrap();
    packets(game, id);
    game.answer_suggestions();
    let found = packets(game, id);
    let found = found.iter().find_map(|packet| match packet {
        Clientbound::CommandSuggestions(found) => Some(found),
        _ => None,
    });
    let values = found.map(|found| found.suggestions.0.iter());
    let values = values.into_iter().flatten();
    values.map(|one| one.text.0.to_string()).collect()
}

#[test]
fn the_server_suggests_markers_and_timelines_of_the_clock() {
    let mut game = game();
    let id = join(&mut game, 1);
    game.set_command_rules(CommandRules {
        operators: [(1, 4)].into(),
        ..Default::default()
    });
    let markers = [
        "minecraft:day",
        "minecraft:midnight",
        "minecraft:night",
        "minecraft:noon",
    ];
    assert_eq!(suggested(&mut game, id, "/time set "), markers);
    assert_eq!(suggested(&mut game, id, "/time set no"), ["minecraft:noon"]);
    assert_eq!(suggested(&mut game, id, "/time set 10"), ["d", "s", "t"]);
    let timelines = [
        "gametime",
        "minecraft:day",
        "minecraft:early_game",
        "minecraft:moon",
        "minecraft:villager_schedule",
        "time",
    ];
    assert_eq!(suggested(&mut game, id, "/time query "), timelines);
    let other = suggested(&mut game, id, "/time of the_end set ");
    assert!(other.is_empty(), "{other:?}");
}

/// `TimeArgument.parse`: units, rounding of halves and bounds.
#[test]
fn a_time_is_read_as_ticks() {
    let mut tree = Tree::<Action>::default();
    let ticks = tree.argument(Tree::<Action>::ROOT, "time", ArgumentType::Time(Some(0)));
    tree.executes(ticks, Action::Seed);
    let read = |line: &str| -> Result<i32, String> {
        let parsed = tree.parse(line, 0, 4);
        let stages = parsed.stages().map_err(|error| error.message().plain())?;
        match stages[0].arguments[0].1 {
            Value::Integer(ticks) => Ok(ticks),
            ref other => panic!("{other:?}"),
        }
    };
    for (line, ticks) in [
        ("0", 0),
        ("7t", 7),
        ("2s", 40),
        ("3d", 72_000),
        ("0.5", 1),
        ("0.49t", 0),
        ("1.5s", 30),
    ] {
        assert_eq!(read(line), Ok(ticks), "{line}");
    }
    for (line, error) in [
        (
            "-1",
            english_message("argument.time.tick_count_too_low", &["0", "-1"]),
        ),
        ("1y", english_message("argument.time.invalid_unit", &[])),
        (
            "100000000d",
            english_message(
                "argument.time.tick_count_too_high",
                &["2147483647", "2400000000"],
            ),
        ),
        ("d", english_message("parsing.double.expected", &[])),
    ] {
        let found = read(line).unwrap_err();
        assert!(found.starts_with(&error), "{line}: {found}");
    }
}

/// `Timeline.getPeriodCount` casts to `int`.
#[test]
fn repetitions_past_an_int_wrap_as_vanillas_do() {
    let mut game = game();
    game.set_clock(OVERWORLD_CLOCK, 24_000 * ((1 << 32) + 3));
    assert_eq!(
        run(&mut game, "time query day repetition"),
        [english_message(
            "commands.time.query.timeline.repetitions",
            &["minecraft:day", "3"]
        )]
    );
}

#[test]
fn a_set_clock_starts_a_whole_tick() {
    let mut game = game();
    run(&mut game, "time rate 1.5");
    advance(&mut game);
    assert_eq!(game.clock_state(OVERWORLD_CLOCK).1.partial_tick, 0.5);
    run(&mut game, "time set 100");
    assert_eq!(game.clock_state(OVERWORLD_CLOCK).1.partial_tick, 0.0);
}

/// A clock which is not in the registry stays in the file.
#[test]
fn an_unknown_clock_of_the_file_is_written_back() {
    let mut game = game();
    let mut clock = Compound::new();
    clock.insert("total_ticks", Tag::Long(7));
    let mut file = Compound::new();
    file.insert("other:clock", Tag::Compound(clock.clone()));
    assert!(game.load_clocks(&Tag::Compound(file)));
    let Tag::Compound(written) = game.clocks() else {
        panic!("not a compound");
    };
    assert_eq!(written.get("other:clock"), Some(&Tag::Compound(clock)));
}
