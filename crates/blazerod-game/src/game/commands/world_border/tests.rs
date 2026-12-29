//! The messages are those of `en_us` for the keys `WorldBorderCommand` sends.

use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::clientbound::{
    SetBorderCenter, SetBorderLerpSize, SetBorderSize, SetBorderWarningDelay,
    SetBorderWarningDistance,
};
use blazerod_protocol::{VarInt, VarLong};
use blazerod_text::english_message;

use super::fixed;
use crate::game::commands::CommandRules;
use crate::game::tests::{game, join};
use crate::game::{Game, Out};

/// What the console is answered.
fn run(game: &mut Game, line: &str) -> Vec<String> {
    let lines = game.run_console(line, true).lines;
    let plain = |line: String| line.trim_start_matches("System chat: ").to_owned();
    lines.into_iter().map(plain).collect()
}

/// What the player `id` has been sent of the border since the last call.
fn told(game: &mut Game, id: i32) -> Vec<String> {
    let playing = game.players.get_mut(&id).expect("there");
    let out = std::mem::take(&mut playing.out);
    let shown = out.iter().filter_map(|out| match out {
        Out::Packet(body) => Some(format!("{:?}", Packet::decode(body).expect("a packet"))),
        _ => None,
    });
    shown.filter(|packet| packet.contains("Border")).collect()
}

fn shown(packet: Packet<'_>) -> Vec<String> {
    vec![format!("{packet:?}")]
}

/// The `name` of the file as it is to be written.
fn saved(game: &mut Game, name: &str) -> f64 {
    let Some(Tag::Compound(data)) = game.take_border() else {
        panic!("nothing to save");
    };
    data.get(name).and_then(Tag::as_double).expect("a number")
}

#[test]
fn each_change_is_answered_told_to_all_and_saved() {
    let mut game = game();
    let ids = [join(&mut game, 1), join(&mut game, 2)];
    assert!(game.take_border().is_some());
    ids.iter().for_each(|&id| drop(told(&mut game, id)));
    for (line, answer, field, value, packet) in [
        (
            "worldborder set 1000",
            english_message("commands.worldborder.set.immediate", &["1000.0"]),
            "size",
            1000.0,
            Some(Packet::SetBorderSize(SetBorderSize { size: 1000.0 })),
        ),
        (
            "worldborder add -10.25",
            english_message("commands.worldborder.set.immediate", &["989.8"]),
            "size",
            989.75,
            Some(Packet::SetBorderSize(SetBorderSize { size: 989.75 })),
        ),
        (
            "worldborder center 10 -20.0",
            english_message("commands.worldborder.center.success", &["10.50", "-20.00"]),
            "center_x",
            10.5,
            Some(Packet::SetBorderCenter(SetBorderCenter {
                center_x: 10.5,
                center_z: -20.0,
            })),
        ),
        (
            "worldborder damage amount 1.5",
            english_message("commands.worldborder.damage.amount.success", &["1.50"]),
            "damage_per_block",
            1.5,
            None,
        ),
        (
            "worldborder damage buffer 0",
            english_message("commands.worldborder.damage.buffer.success", &["0.00"]),
            "safe_zone",
            0.0,
            None,
        ),
        (
            "worldborder warning distance 12",
            english_message("commands.worldborder.warning.distance.success", &["12"]),
            "warning_blocks",
            12.0,
            Some(Packet::SetBorderWarningDistance(SetBorderWarningDistance {
                warning_blocks: VarInt(12),
            })),
        ),
        (
            "worldborder warning time 2s",
            english_message("commands.worldborder.warning.time.success", &["2.00"]),
            "warning_time",
            40.0,
            Some(Packet::SetBorderWarningDelay(SetBorderWarningDelay {
                warning_delay: VarInt(40),
            })),
        ),
        (
            "worldborder set 2000 5s",
            english_message("commands.worldborder.set.grow", &["2000.0", "5.00"]),
            "lerp_target",
            2000.0,
            Some(Packet::SetBorderLerpSize(SetBorderLerpSize {
                old_size: 989.75,
                new_size: 2000.0,
                lerp_time: VarLong(100),
            })),
        ),
    ] {
        assert_eq!(run(&mut game, line), [answer], "{line}");
        assert_eq!(saved(&mut game, field), value, "{line}");
        let expected = packet.map_or_else(Vec::new, shown);
        for id in ids {
            assert_eq!(told(&mut game, id), expected, "{line}");
        }
    }
}

#[test]
fn what_changes_nothing_or_goes_too_far_is_refused() {
    let mut game = game();
    let id = join(&mut game, 1);
    run(&mut game, "worldborder set 100");
    run(&mut game, "worldborder center 0.0 0.0");
    game.take_border();
    told(&mut game, id);
    for (line, answer) in [
        (
            "worldborder set 100",
            english_message("commands.worldborder.set.failed.nochange", &[]),
        ),
        (
            "worldborder add 0",
            english_message("commands.worldborder.set.failed.nochange", &[]),
        ),
        (
            "worldborder set 0.999",
            english_message("commands.worldborder.set.failed.small", &[]),
        ),
        (
            "worldborder add -100",
            english_message("commands.worldborder.set.failed.small", &[]),
        ),
        (
            "worldborder add 59999968",
            english_message("commands.worldborder.set.failed.big", &["5.999997E7"]),
        ),
        (
            "worldborder center 0.0 0.0",
            english_message("commands.worldborder.center.failed", &[]),
        ),
        (
            "worldborder center 29999986 0",
            english_message("commands.worldborder.set.failed.far", &["2.9999984E7"]),
        ),
        (
            "worldborder center 0 -29999986",
            english_message("commands.worldborder.set.failed.far", &["2.9999984E7"]),
        ),
        (
            "worldborder damage amount 0.2",
            english_message("commands.worldborder.damage.amount.failed", &[]),
        ),
        (
            "worldborder damage buffer 5",
            english_message("commands.worldborder.damage.buffer.failed", &[]),
        ),
        (
            "worldborder warning distance 5",
            english_message("commands.worldborder.warning.distance.failed", &[]),
        ),
        (
            "worldborder warning time 15s",
            english_message("commands.worldborder.warning.time.failed", &[]),
        ),
    ] {
        // 0.2 as a float is not the 0.2 of a new border.
        let answers = run(&mut game, line);
        if line == "worldborder damage amount 0.2" {
            assert_ne!(answers, std::slice::from_ref(&answer));
            game.take_border();
            assert_eq!(run(&mut game, line), [answer], "{line}");
            continue;
        }
        assert_eq!(answers, [answer], "{line}");
        assert!(game.take_border().is_none(), "{line}");
        assert!(told(&mut game, id).is_empty(), "{line}");
    }
}

#[test]
fn the_bounds_of_the_arguments_are_vanillas() {
    let mut game = game();
    for (line, answer) in [
        (
            "worldborder set 6e7",
            english_message("command.expected.separator", &[]),
        ),
        (
            "worldborder set 60000000",
            english_message("argument.double.big", &["5.9999968E7", "6.0E7"]),
        ),
        (
            "worldborder add -60000000",
            english_message("argument.double.low", &["-5.9999968E7", "-6.0E7"]),
        ),
        (
            "worldborder damage amount -1",
            english_message("argument.float.low", &["0.0", "-1.0"]),
        ),
        (
            "worldborder damage buffer -0.5",
            english_message("argument.float.low", &["0.0", "-0.5"]),
        ),
        (
            "worldborder warning distance -1",
            english_message("argument.integer.low", &["0", "-1"]),
        ),
        (
            "worldborder warning time -1",
            english_message("argument.time.tick_count_too_low", &["0", "-1"]),
        ),
        (
            "worldborder set 10 -1",
            english_message("argument.time.tick_count_too_low", &["0", "-1"]),
        ),
    ] {
        assert_eq!(run(&mut game, line)[0], answer, "{line}");
    }
}

#[test]
fn a_size_reached_over_a_time_is_added_to_it() {
    let mut game = game();
    run(&mut game, "worldborder set 100");
    assert_eq!(
        run(&mut game, "worldborder set 40 10s"),
        [english_message(
            "commands.worldborder.set.shrink",
            &["40.0", "10.00"]
        )]
    );
    for _ in 0..100 {
        game.border.tick();
    }
    // Half way: 70 wide, with 100 ticks left.
    assert_eq!(
        run(&mut game, "worldborder get"),
        [english_message("commands.worldborder.get", &["70"])]
    );
    assert_eq!(
        run(&mut game, "worldborder add 10 1s"),
        [english_message(
            "commands.worldborder.set.grow",
            &["80.0", "6.00"]
        )]
    );
    assert_eq!(game.border.transition(), (120, 80.0));
    // Without a time, at once.
    assert_eq!(
        run(&mut game, "worldborder add 1"),
        [english_message(
            "commands.worldborder.set.immediate",
            &["71.0"]
        )]
    );
    assert_eq!(game.border.transition(), (0, 71.0));
}

#[test]
fn it_takes_an_operator_and_tells_the_others() {
    let mut game = game();
    let (op, other, plain) = (join(&mut game, 1), join(&mut game, 2), join(&mut game, 3));
    game.set_command_rules(CommandRules {
        operators: [(1, 2), (2, 4)].into_iter().collect(),
        ..CommandRules::default()
    });
    // The lines of the chat a player is sent.
    let chat = |game: &mut Game, id: i32| {
        let playing = game.players.get_mut(&id).expect("there");
        let out = std::mem::take(&mut playing.out);
        let lines = out.iter().filter(|out| match out {
            Out::Packet(body) => matches!(Packet::decode(body), Ok(Packet::SystemChat(_))),
            _ => false,
        });
        lines.count()
    };
    for id in [op, other, plain] {
        chat(&mut game, id);
    }
    game.player_command(plain, "worldborder set 100", false, None);
    // Unknown to them, and where.
    assert_eq!(chat(&mut game, plain), 2);
    assert_eq!(game.border.size, f64::from(5.999_997e7_f32));

    game.player_command(op, "worldborder set 100", false, None);
    assert_eq!(game.border.size, 100.0);
    let counts = [op, other, plain].map(|id| chat(&mut game, id));
    assert_eq!(counts, [1, 1, 0]);
    // `get` is told to nobody else.
    game.player_command(op, "worldborder get", false, None);
    let counts = [op, other, plain].map(|id| chat(&mut game, id));
    assert_eq!(counts, [1, 0, 0]);
}

#[test]
fn a_center_is_placed_from_who_asks() {
    let mut game = game();
    let id = join(&mut game, 1);
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    let playing = game.players.get_mut(&id).expect("there");
    playing.player.position = [100.25, -60.0, -200.5];
    playing.player.yaw = 90.0;
    game.player_command(id, "worldborder center ~ ~1.5", false, None);
    assert_eq!(game.border.center, [100.25, -199.0]);
    // Looking west: forwards is `-x`, left is `+z`.
    game.player_command(id, "worldborder center ^2 ^10", false, None);
    assert_eq!(game.border.center, [90.25, -198.5]);
    // The console stands at the corner of the spawn block.
    game.rules.spawn.pos = [7, 0, -9];
    run(&mut game, "worldborder center ~ ~");
    assert_eq!(game.border.center, [7.0, -9.0]);
}

/// `value`, decimals and `String.format(Locale.ROOT, "%.Nf", value)`, of Java 25.
#[test]
fn numbers_are_shown_as_by_java() {
    let other = std::env::var("BLAZEROD_FIXED_VECTORS").ok();
    let text = other.map_or_else(
        || include_str!("fixed.txt").to_owned(),
        |path| std::fs::read_to_string(path).expect("the vectors named"),
    );
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() >= 400);
    for line in lines {
        let mut words = line.split('\t');
        let mut next = || words.next().expect("a whole line");
        let value: f64 = next().parse().expect("a number");
        let decimals: usize = next().parse().expect("a count");
        assert_eq!(fixed(value, decimals), next(), "{line}");
    }
}
