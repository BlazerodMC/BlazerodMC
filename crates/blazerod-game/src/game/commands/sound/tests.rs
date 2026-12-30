use blazerod_protocol::Encode;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use super::*;
use crate::game::Input;
use crate::game::movement::tests::{arrive, world};

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

fn decoded(game: &mut Game, id: i32) -> Vec<(Option<Sound>, Option<StopSound>)> {
    let outs = game.take_out(id);
    let packets = outs.iter().filter_map(|out| match out {
        Out::Packet(bytes) => Packet::decode(bytes).ok(),
        _ => None,
    });
    let sounds = packets.filter_map(|packet| match packet {
        Packet::Sound(sound) => Some((Some(sound), None)),
        Packet::StopSound(stop) => Some((None, Some(stop))),
        _ => None,
    });
    sounds.collect()
}

fn heard(game: &mut Game, id: i32) -> Vec<Sound> {
    decoded(game, id).into_iter().filter_map(|s| s.0).collect()
}

fn stopped(game: &mut Game, id: i32) -> Vec<StopSound> {
    decoded(game, id).into_iter().filter_map(|s| s.1).collect()
}

fn two() -> (Game, i32, i32) {
    let (mut game, id) = world(GameType::Creative, &[]);
    let other = arrive(&mut game, GameType::Creative, 2);
    game.tick();
    game.take_out(id);
    game.take_out(other);
    (game, id, other)
}

fn place(game: &mut Game, id: i32, at: [f64; 3]) {
    game.players.get_mut(&id).unwrap().player.position = at;
}

fn named(name: &str) -> SoundHolder {
    SoundHolder::Named(Identifier::parse(name).unwrap(), None)
}

#[test]
fn a_sound_by_its_name_reaches_who_is_named_with_each_number() {
    let (mut game, id, other) = two();
    place(&mut game, id, [0.0, 64.0, 0.0]);
    assert_eq!(
        run(
            &mut game,
            "playsound ambient.cave hostile p1 1.5 64 -2 0.5 1.5"
        ),
        said(
            "commands.playsound.success.single",
            &["minecraft:ambient.cave", "p1"]
        )
    );
    let sounds = heard(&mut game, id);
    assert_eq!(sounds.len(), 1);
    let sound = &sounds[0];
    assert_eq!(sound.sound, named("minecraft:ambient.cave"));
    assert_eq!(sound.source, VarInt(5));
    // Eighths of a block, the middle of the block not added to a fraction.
    assert_eq!([sound.x, sound.y, sound.z], [12, 512, -12]);
    assert_eq!((sound.volume, sound.pitch), (0.5, 1.5));
    assert_eq!(heard(&mut game, other).len(), 0);
}

#[test]
fn every_source_has_its_id() {
    let (mut game, id, _) = two();
    place(&mut game, id, [0.0, 64.0, 0.0]);
    for (at, name) in SOURCES.into_iter().enumerate() {
        run(&mut game, &format!("playsound a:b {name} p1 0 64 0"));
        assert_eq!(heard(&mut game, id)[0].source, VarInt(at as i32), "{name}");
    }
}

#[test]
fn who_is_too_far_hears_nothing_or_the_least_volume_from_their_side() {
    let (mut game, id, other) = two();
    place(&mut game, id, [0.0, 64.0, 0.0]);
    place(&mut game, other, [40.0, 64.0, 0.0]);
    let single = said("commands.playsound.success.single", &["minecraft:a", "p1"]);
    assert_eq!(run(&mut game, "playsound a master @a 0 64 0"), single);
    assert_eq!(heard(&mut game, other).len(), 0);
    // 16 blocks by the unit of volume above 1, never less.
    for (volume, x, hears) in [
        ("0.1", 16.0, true),
        ("0.1", 16.5, false),
        ("2.5", 40.0, true),
        ("2.4", 40.0, false),
    ] {
        place(&mut game, other, [x, 64.0, 0.0]);
        run(
            &mut game,
            &format!("playsound a master p2 0.0 64 0.0 {volume}"),
        );
        assert_eq!(heard(&mut game, other).len() == 1, hears, "{volume} {x}");
    }
    place(&mut game, other, [40.0, 64.0, 30.0]);
    let told = run(&mut game, "playsound a master p2 0.0 64 0.0 1 1 0.25");
    assert_eq!(
        told,
        said("commands.playsound.success.single", &["minecraft:a", "p2"])
    );
    let sound = &heard(&mut game, other)[0];
    // Two blocks from the listener towards the sound: (40, 30) less (1.6, 1.2).
    assert_eq!([sound.x, sound.y, sound.z], [307, 512, 230]);
    assert_eq!(sound.volume, 0.25);
    assert_eq!(
        run(&mut game, "playsound a master p2 0.0 64 0.0"),
        said("commands.playsound.failed", &[])
    );
    assert_eq!(
        run(&mut game, "playsound a master nobody"),
        said("argument.entity.notfound.player", &[])
    );
    // The console has no ears.
    assert_eq!(
        run(&mut game, "playsound a"),
        said("commands.playsound.failed", &[])
    );
}

#[test]
fn alone_a_player_hears_their_own_sound_where_they_stand() {
    let (mut game, id, other) = two();
    game.set_command_rules(crate::game::commands::CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..Default::default()
    });
    place(&mut game, id, [8.0, 70.0, 8.0]);
    place(&mut game, other, [8.0, 70.0, 8.0]);
    for line in ["playsound a", "playsound a music"] {
        game.input(id, Input::ChatCommand(line.to_owned())).unwrap();
        game.tick();
        let sounds = heard(&mut game, id);
        assert_eq!(sounds.len(), 1, "{line}");
        assert_eq!([sounds[0].x, sounds[0].y, sounds[0].z], [64, 560, 64]);
        assert_eq!(heard(&mut game, other).len(), 0);
    }
}

/// A line, the source and whether a name is in the packet, and the answer with its arguments.
type Stop<'a> = (&'a str, Option<i32>, bool, &'a str, &'a [&'a str]);

#[test]
fn stopsound_says_what_to_stop() {
    let (mut game, id, other) = two();
    let name = || Identifier::parse("a:b").ok();
    let cases: [Stop; 4] = [
        ("stopsound p1", None, false, "sourceless.any", &[]),
        (
            "stopsound p1 * a:b",
            None,
            true,
            "sourceless.sound",
            &["a:b"],
        ),
        (
            "stopsound p1 weather",
            Some(3),
            false,
            "source.any",
            &["weather"],
        ),
        (
            "stopsound p1 ui a:b",
            Some(10),
            true,
            "source.sound",
            &["a:b", "ui"],
        ),
    ];
    for (line, source, with_name, key, args) in cases {
        let key = format!("commands.stopsound.success.{key}");
        assert_eq!(run(&mut game, line), said(&key, args), "{line}");
        let wanted = StopSound {
            source: source.map(VarInt),
            name: with_name.then(name).flatten(),
        };
        assert_eq!(stopped(&mut game, id), [wanted], "{line}");
        assert_eq!(stopped(&mut game, other).len(), 0);
    }
    assert_eq!(
        run(&mut game, "stopsound nobody"),
        said("argument.entity.notfound.player", &[])
    );
}

#[test]
fn level_2_is_needed() {
    let (mut game, id, _) = two();
    for line in ["playsound a", "stopsound p1"] {
        game.input(id, Input::ChatCommand(line.to_owned())).unwrap();
        game.tick();
        assert_eq!(decoded(&mut game, id).len(), 0, "{line}");
    }
}

/// The fields as `ClientboundStopSoundPacket` and the holder of a sound write them.
#[test]
fn the_bytes_of_a_name_and_of_what_to_stop() {
    let name = Identifier::parse("a:b").unwrap();
    let mut bytes = Vec::new();
    named("a:b").encode(&mut bytes).unwrap();
    assert_eq!(bytes, [0, 3, b'a', b':', b'b', 0]);
    for (source, name, wanted) in [
        (None, None, vec![0]),
        (Some(VarInt(4)), None, vec![1, 4]),
        (None, Some(name.clone()), vec![2, 3, b'a', b':', b'b']),
        (Some(VarInt(4)), Some(name), vec![3, 4, 3, b'a', b':', b'b']),
    ] {
        let mut bytes = Vec::new();
        StopSound { source, name }.encode(&mut bytes).unwrap();
        assert_eq!(bytes, wanted);
    }
}

#[test]
fn several_hearers_are_counted_hear_one_variant_and_operators_are_told() {
    let (mut game, id, other) = two();
    game.set_command_rules(crate::game::commands::CommandRules {
        operators: [(1, 2), (2, 2)].into_iter().collect(),
        ..Default::default()
    });
    game.take_out(id);
    game.take_out(other);
    place(&mut game, id, [0.0, 64.0, 0.0]);
    place(&mut game, other, [40.0, 64.0, 0.0]);
    let told = run(&mut game, "playsound a master @a 0.0 64 0.0 1 1 0.5");
    let args = ["minecraft:a", "2"];
    assert_eq!(told, said("commands.playsound.success.multiple", &args));
    let near = heard(&mut game, id);
    let far = heard(&mut game, other);
    assert_eq!((near[0].volume, far[0].volume), (1.0, 0.5));
    assert_eq!(near[0].seed, far[0].seed);
    // An operator who runs it, and the other one, who is told.
    let line = Input::ChatCommand("stopsound p1".to_owned());
    game.input(id, line).unwrap();
    game.tick();
    let chats = |game: &mut Game, id: i32| {
        let outs = game.take_out(id);
        let packets = outs.iter().filter_map(|out| match out {
            Out::Packet(bytes) => Packet::decode(bytes).ok(),
            _ => None,
        });
        packets
            .filter(|packet| matches!(packet, Packet::SystemChat(_)))
            .count()
    };
    assert_eq!(chats(&mut game, other), 1);
}

#[test]
fn without_a_position_the_console_plays_at_the_spawn() {
    let (mut game, id, _) = two();
    let spawn = game.rules.spawn.pos.map(f64::from);
    place(&mut game, id, spawn);
    run(&mut game, "playsound a master p1");
    let sound = &heard(&mut game, id)[0];
    let eighths = spawn.map(|c| (c * 8.0) as i32);
    assert_eq!([sound.x, sound.y, sound.z], eighths);
}
