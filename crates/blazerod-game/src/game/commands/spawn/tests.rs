use blazerod_protocol::play::Clientbound as Packet;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use super::*;
use crate::game::Out;
use crate::game::commands::CommandRules;
use crate::game::movement::tests::{arrive, world};

/// The flat world of the tests has stone up to -61.
const Y: i32 = -60;

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

fn point(game: &Game, id: i32) -> Option<([i32; 3], [f32; 2])> {
    let point = game.players[&id].player.respawn.as_ref()?;
    assert!(point.forced);
    assert_eq!(point.dimension.as_str(), "minecraft:overworld");
    let BlockPos { x, y, z } = point.position;
    Some(([x, y, z], [point.yaw, point.pitch]))
}

fn single(at: [i32; 3], angles: [&str; 2], name: &str) -> Vec<String> {
    let [x, y, z] = at.map(|c| c.to_string());
    let [yaw, pitch] = angles;
    said(
        "commands.spawnpoint.success.single",
        &[&x, &y, &z, yaw, pitch, "minecraft:overworld", name],
    )
}

/// The world spawns told to `id` since the last call.
fn told(game: &mut Game, id: i32) -> Vec<([i32; 3], [f32; 2])> {
    let sent = game.take_out(id);
    let packets = sent.iter().filter_map(|out| {
        let Out::Packet(bytes) = out else {
            return None;
        };
        match Packet::decode(bytes) {
            Ok(Packet::SetDefaultSpawnPosition(packet)) => {
                let BlockPos { x, y, z } = packet.position.position;
                Some(([x, y, z], [packet.yaw, packet.pitch]))
            }
            _ => None,
        }
    });
    packets.collect()
}

#[test]
fn a_point_is_set_where_asked_and_holds_without_a_bed() {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert_eq!(
        run(&mut game, "spawnpoint p1 5 -60 -7 90 45"),
        single([5, Y, -7], ["90.0", "45.0"], "p1")
    );
    assert_eq!(point(&game, id), Some(([5, Y, -7], [90.0, 45.0])));
    let back = game.respawn_beside(id);
    assert_eq!(back, Ok(Some(([5.5, -59.9, -6.5], 90.0, 45.0))));
}

#[test]
fn without_a_position_the_block_of_the_sender_is_taken() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let spawn = game.rules.spawn.pos;
    // From the console, which stands at the world spawn.
    assert_eq!(
        run(&mut game, "spawnpoint p1"),
        single(spawn, ["0.0", "0.0"], "p1")
    );
    assert_eq!(point(&game, id), Some((spawn, [0.0, 0.0])));
    // From a player, north and west of the origin, where rounding toward zero would be wrong.
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.position = [-2.5, -59.5, -0.25];
    (player.yaw, player.pitch) = (100.0, -30.0);
    game.input(id, crate::game::Input::ChatCommand("spawnpoint".to_owned()))
        .unwrap();
    game.tick();
    assert_eq!(point(&game, id), Some(([-3, Y, -1], [0.0, 0.0])));
    // Relative numbers start from where they stand and look.
    let line = "spawnpoint @s ~1 ~ ~-1 ~10 ~-5".to_owned();
    game.input(id, crate::game::Input::ChatCommand(line))
        .unwrap();
    game.tick();
    let (pos, [yaw, pitch]) = point(&game, id).unwrap();
    assert_eq!(pos, [-2, Y, -2]);
    let player = &game.players[&id].player;
    assert_eq!([yaw, pitch], [player.yaw + 10.0, player.pitch - 5.0]);
}

#[test]
fn angles_are_brought_within_their_range() {
    let (mut game, id) = world(GameType::Survival, &[]);
    for (angles, kept) in [
        ("180 90", [-180.0, 90.0]),
        ("-180 -90", [-180.0, -90.0]),
        ("190 91", [-170.0, 90.0]),
        ("-190 -91", [170.0, -90.0]),
        ("720 0", [0.0, 0.0]),
    ] {
        run(&mut game, &format!("spawnpoint p1 0 -60 0 {angles}"));
        assert_eq!(point(&game, id), Some(([0, Y, 0], kept)), "{angles}");
        run(&mut game, &format!("setworldspawn 0 -60 0 {angles}"));
        assert_eq!([game.rules.spawn.yaw, game.rules.spawn.pitch], kept);
    }
    // A number too long to hold leaves no angle.
    let long = "9".repeat(60);
    run(&mut game, &format!("setworldspawn 0 -60 0 {long} {long}"));
    assert_eq!([game.rules.spawn.yaw, game.rules.spawn.pitch], [0.0, 90.0]);
}

#[test]
fn a_position_beyond_what_can_be_spawned_in_is_refused() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let refused = said("argument.pos.outofbounds", &[]);
    for [x, y, z] in [
        [-30_000_000, -20_000_000, -30_000_000],
        [29_999_999, 19_999_999, 29_999_999],
    ] {
        let line = format!("spawnpoint p1 {x} {y} {z}");
        assert_eq!(run(&mut game, &line).len(), 1);
        assert_eq!(point(&game, id), Some(([x, y, z], [0.0, 0.0])), "{line}");
    }
    let kept = point(&game, id);
    let spawn = game.rules.spawn.clone();
    for pos in [
        "30000000 0 0",
        "-30000001 0 0",
        "0 20000000 0",
        "0 -20000001 0",
        "0 0 30000000",
        "0 0 -30000001",
        "2000000000 0 0",
    ] {
        let line = format!("spawnpoint p1 {pos}");
        assert_eq!(run(&mut game, &line), refused, "{line}");
        let line = format!("setworldspawn {pos}");
        assert_eq!(run(&mut game, &line), refused, "{line}");
    }
    assert_eq!(point(&game, id), kept);
    assert_eq!(game.rules.spawn, spawn);
}

#[test]
fn several_players_are_counted_and_each_gets_the_point() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    assert_eq!(
        run(&mut game, "spawnpoint @a 1 -60 2"),
        said(
            "commands.spawnpoint.success.multiple",
            &["1", "-60", "2", "0.0", "0.0", "minecraft:overworld", "2"],
        )
    );
    assert_eq!(point(&game, id), Some(([1, Y, 2], [0.0, 0.0])));
    assert_eq!(point(&game, other), point(&game, id));
}

#[test]
fn nobody_to_set_a_point_for_is_said() {
    let (mut game, _) = world(GameType::Survival, &[]);
    assert_eq!(
        run(&mut game, "spawnpoint"),
        said("permissions.requires.player", &[])
    );
    assert_eq!(
        run(&mut game, "spawnpoint nobody"),
        said("argument.entity.notfound.player", &[])
    );
}

#[test]
fn every_player_is_told_of_a_new_world_spawn_once() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    told(&mut game, id);
    told(&mut game, other);
    assert_eq!(
        run(&mut game, "setworldspawn -5 -60 9 45 10"),
        said(
            "commands.setworldspawn.success",
            &["-5", "-60", "9", "45.0", "10.0", "minecraft:overworld"],
        )
    );
    game.tick();
    for id in [id, other] {
        assert_eq!(told(&mut game, id), [([-5, Y, 9], [45.0, 10.0])]);
    }
    assert_eq!(game.world_spawn().pos, [-5, Y, 9]);
    // Nothing changes, nothing is sent.
    run(&mut game, "setworldspawn -5 -60 9 45 10");
    game.tick();
    assert_eq!(told(&mut game, id), []);
    // Who arrives from now on is told the new one.
    let late = arrive(&mut game, GameType::Survival, 3);
    game.tick();
    assert_eq!(told(&mut game, late), [([-5, Y, 9], [45.0, 10.0])]);
}

#[test]
fn the_world_spawn_is_where_the_sender_stands_without_a_position() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    game.players.get_mut(&id).unwrap().player.position = [-2.5, -59.5, 3.5];
    let line = "setworldspawn".to_owned();
    game.input(id, crate::game::Input::ChatCommand(line))
        .unwrap();
    game.tick();
    assert_eq!(game.world_spawn().pos, [-3, Y, 3]);
    assert_eq!(
        [game.world_spawn().yaw, game.world_spawn().pitch],
        [0.0, 0.0]
    );
}

#[test]
fn the_other_operators_are_told_of_a_spawn_set() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    for line in ["spawnpoint p1 1 -60 2", "setworldspawn 3 -60 4"] {
        game.tick();
        game.take_out(id);
        run(&mut game, line);
        game.tick();
        let sent = game.take_out(id);
        let told = sent.iter().any(|out| {
            let Out::Packet(bytes) = out else {
                return false;
            };
            let Ok(Packet::SystemChat(chat)) = Packet::decode(bytes) else {
                return false;
            };
            let text = chat.content.0;
            text.windows(15).any(|at| at == b"chat.type.admin")
        });
        assert!(told, "{line}");
    }
}

#[test]
fn a_player_who_names_nobody_sets_their_own_point_only() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    let line = "spawnpoint".to_owned();
    game.input(id, crate::game::Input::ChatCommand(line))
        .unwrap();
    game.tick();
    assert!(point(&game, id).is_some());
    assert_eq!(point(&game, other), None);
}

#[test]
fn a_moved_world_spawn_is_handed_over_once() {
    let (mut game, _) = world(GameType::Survival, &[]);
    assert_eq!(game.take_world_spawn(), None);
    run(&mut game, "setworldspawn 3 -60 4");
    assert_eq!(game.take_world_spawn().map(|s| s.pos), Some([3, Y, 4]));
    assert_eq!(game.take_world_spawn(), None);
}
