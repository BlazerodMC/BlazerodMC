use blazerod_text::english_message;

use crate::game::commands::CommandRules;
use crate::game::movement::tests::{arrive, world};
use crate::game::{Game, Input, Out};
use blazerod_world::save::GameType;

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, false).lines
}

fn told(key: &str, args: &[&str]) -> String {
    format!("System chat: {}", english_message(key, args))
}

/// Two players, the second east of the first, and two cows.
fn crowd() -> (Game, i32, i32) {
    let (mut game, one) = world(GameType::Creative, &[]);
    let two = arrive(&mut game, GameType::Creative, 2);
    game.players.get_mut(&two).unwrap().player.position[0] += 8.0;
    run(&mut game, "summon cow 3 -60 3 {NoAI:1b}");
    run(&mut game, "summon cow 4 -60 3 {NoAI:1b,Rotation:[90f,10f]}");
    game.tick();
    game.take_out(one);
    game.take_out(two);
    (game, one, two)
}

/// Where the cows are, west first.
fn cows(game: &Game) -> Vec<[f64; 3]> {
    let mut all: Vec<_> = game.mobs().iter().map(|cow| cow.position).collect();
    all.sort_by(|a, b| a[0].total_cmp(&b[0]));
    all
}

#[test]
fn as_changes_who_runs_and_not_from_where() {
    let (mut game, _, _) = crowd();
    let spawn = game.rules.spawn.pos.map(f64::from);
    let said = run(&mut game, "execute as p2 run say hi");
    assert_eq!(said, ["[Not Secure] [p2] hi"]);
    // `@s` is the new one; the position is still that of the console.
    run(&mut game, "execute as @e[type=cow] run tp @s ~ ~2 ~");
    let high = [spawn[0], spawn[1] + 2.0, spawn[2]];
    assert_eq!(cows(&game), [high, high]);
}

#[test]
fn at_takes_the_position_and_the_rotation_and_not_who_runs() {
    let (mut game, _, _) = crowd();
    let said = run(&mut game, "execute at p2 run say hi");
    assert_eq!(said, ["[Not Secure] [Server] hi"]);
    run(
        &mut game,
        "execute at @e[type=cow,x=4.5,y=-60,z=3.5,distance=..0.6] run tp p1 ~ ~ ~",
    );
    let one = game.players.values().find(|p| p.name == "p1").unwrap();
    assert_eq!(one.player.position, cows(&game)[1]);
    // Forwards of a cow which looks west.
    let (mut game, _, _) = crowd();
    let east = cows(&game)[1];
    run(
        &mut game,
        "execute at @e[type=cow,x=4.5,y=-60,z=3.5,distance=..0.6] run tp p1 ^ ^ ^2",
    );
    let one = game.players.values().find(|p| p.name == "p1").unwrap();
    assert!(
        one.player.position[0] < east[0] - 1.0,
        "{:?}",
        one.player.position
    );
}

#[test]
fn positioned_moves_the_source_and_each_target_makes_one() {
    let (mut game, _, _) = crowd();
    let at = cows(&game);
    run(
        &mut game,
        "execute positioned 10 -60 10 run tp @e[type=cow] ~ ~ ~1",
    );
    assert_eq!(cows(&game), [[10.5, -60.0, 11.5]; 2]);
    let (mut game, _, two) = crowd();
    assert_eq!(cows(&game), at);
    run(
        &mut game,
        "execute positioned as p2 run tp @e[type=cow] ~ ~ ~",
    );
    assert_eq!(cows(&game), [game.players[&two].player.position; 2]);
    let said = run(&mut game, "execute as @a positioned as @s run say hi");
    assert_eq!(said, ["[Not Secure] [p1] hi", "[Not Secure] [p2] hi"]);
    // Each step multiplies the sources.
    let said = run(&mut game, "execute as @a at @e[type=cow] run say hi");
    let lines = ["p1", "p1", "p2", "p2"].map(|who| format!("[Not Secure] [{who}] hi"));
    assert_eq!(said, lines);
}

#[test]
fn nobody_stops_the_line_and_an_error_after_a_fork_is_told_to_nobody() {
    let (mut game, _, _) = crowd();
    assert_eq!(
        run(&mut game, "execute as nobody run say hi"),
        [] as [String; 0]
    );
    // Not forked: the error is told.
    let error = told("argument.entity.notfound.player", &[]);
    let line = "execute positioned 0 0 0 run msg nobody hi";
    assert_eq!(run(&mut game, line), [error]);
    let line = "execute as p1 run msg nobody hi";
    assert_eq!(run(&mut game, line), [] as [String; 0]);
}

fn operator(game: &mut Game) {
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
}

/// The keys of the messages of commands among what `id` is told, in order.
fn typed(game: &mut Game, id: i32, line: &str) -> Vec<&'static str> {
    game.input(id, Input::ChatCommand(line.to_owned())).unwrap();
    game.tick();
    let keys = [
        "commands.kill.success",
        "argument.entity.notfound",
        "command.unknown",
    ];
    let holds = |body: &[u8], key: &str| body.windows(key.len()).any(|w| w == key.as_bytes());
    let outs = game.take_out(id);
    let found = outs.iter().filter_map(|out| match out {
        Out::Packet(body) => keys.into_iter().find(|key| holds(body, key)),
        _ => None,
    });
    found.collect()
}

#[test]
fn the_player_who_sent_it_is_answered_whoever_runs_it() {
    let (mut game, one, _) = crowd();
    operator(&mut game);
    let line = "execute as @e[type=cow,limit=1] run kill @s";
    assert_eq!(typed(&mut game, one, line), ["commands.kill.success"]);
    assert_eq!(
        game.mobs()
            .iter()
            .filter(|cow| !cow.dead() && cow.health > 0.0)
            .count(),
        1
    );
}

#[test]
fn it_is_for_operators() {
    let (mut game, one, _) = crowd();
    let found = typed(&mut game, one, "execute as p2 run say hi");
    assert_eq!(found, ["command.unknown"]);
}

#[test]
fn any_entity_can_run_it_and_name_itself() {
    let (mut game, _, _) = crowd();
    run(&mut game, "summon arrow 6 -60 6");
    run(&mut game, "execute as @e[type=arrow] run tag @s add mine");
    let said = run(&mut game, "tag @e[tag=mine] list");
    assert!(said[0].contains("Arrow"), "{said:?}");
}

/// The number of the last source which ran, and none when that one failed.
#[test]
fn each_source_gives_its_own_result() {
    let (mut game, _, _) = crowd();
    let result = |game: &mut Game, line: &str| game.run_console(line, false).result;
    let line = "execute as @e[type=cow] run tag @s add a";
    assert_eq!(result(&mut game, line), Some(1));
    // The second cow has the tag already, the first does not.
    run(&mut game, "tag @e[type=cow] remove a");
    run(
        &mut game,
        "tag @e[type=cow,x=4.5,y=-60,z=3.5,distance=..0.6] add a",
    );
    assert_eq!(result(&mut game, line), None);
}

/// `max_command_forks`: sixteen cows asked for four times over are as many as it allows,
/// and one short of that already ends the line, of which vanilla tells nobody.
#[test]
fn a_line_which_would_make_too_many_sources_stops_in_silence() {
    let (mut game, _) = world(GameType::Creative, &[]);
    for _ in 0..16 {
        run(&mut game, "summon cow 3 -60 3 {NoAI:1b}");
    }
    let steps = "as @e[type=cow] ".repeat(4);
    let line = format!("execute {steps}run say hi");
    assert_eq!(run(&mut game, &line), [] as [String; 0]);
}

/// What is shown to who sends a private message goes to the player it runs as.
#[test]
fn a_private_message_is_echoed_to_the_player_it_runs_as() {
    let (mut game, one, two) = crowd();
    let said = run(&mut game, "execute as p2 run msg p1 hi");
    assert_eq!(said, [] as [String; 0]);
    game.tick();
    let packets = |game: &mut Game, id| {
        let outs = game.take_out(id);
        let chat =
            |out: &&Out| matches!(out, Out::Packet(body) if body.windows(2).any(|w| w == b"hi"));
        outs.iter().filter(chat).count()
    };
    assert_eq!([packets(&mut game, one), packets(&mut game, two)], [1, 1]);
}

#[test]
fn every_forking_step_silences_what_fails_after_it() {
    let (mut game, _, _) = crowd();
    let line = "execute positioned as @e[type=cow] run msg nobody hi";
    assert_eq!(run(&mut game, line), [] as [String; 0]);
}

#[test]
fn positioned_is_relative_to_the_source_and_keeps_its_rotation() {
    let (mut game, _, _) = crowd();
    let spawn = game.rules.spawn.pos.map(f64::from);
    run(
        &mut game,
        "execute positioned ~ ~3 ~ run tp @e[type=cow] ~ ~ ~",
    );
    let high = [spawn[0], spawn[1] + 3.0, spawn[2]];
    assert_eq!(cows(&game), [high; 2]);
    // Forwards of the cow which looks west, from somewhere else.
    let (mut game, _, _) = crowd();
    run(
        &mut game,
        "execute at @e[type=cow,x=4.5,y=-60,z=3.5,distance=..0.6] \
         positioned 0 -60 0 run tp p1 ^ ^ ^2",
    );
    let one = game.players.values().find(|p| p.name == "p1").unwrap();
    assert!(one.player.position[0] < -1.0, "{:?}", one.player.position);
}

/// Without a position of its own a source would be where its sender is by then.
#[test]
fn every_source_starts_from_where_the_line_was_typed() {
    let (mut game, one, two) = crowd();
    operator(&mut game);
    let start = game.players[&one].player.position;
    typed(&mut game, one, "execute as @a run tp @s ~ ~ ~5");
    let moved = [start[0], start[1], start[2] + 5.0];
    assert_eq!(game.players[&one].player.position, moved);
    assert_eq!(game.players[&two].player.position, moved);
}

#[test]
fn commands_without_targets_act_on_whom_the_line_runs_as() {
    let (mut game, one, two) = crowd();
    let mode = |game: &Game, id| game.players[&id].player.game_mode;
    let said = run(&mut game, "execute as p2 run gamemode survival");
    let other = [mode(&game, one), mode(&game, two)];
    assert_eq!(other, [GameType::Creative, GameType::Survival]);
    let name = english_message("gameMode.survival", &[]);
    let own = told("commands.gamemode.success.self", &[&name]);
    assert!(said.contains(&own), "{said:?}");
    let stayed = game.players[&one].player.position;
    run(&mut game, "execute as p2 run tp 1 -60 1");
    assert_eq!(game.players[&two].player.position, [1.5, -60.0, 1.5]);
    assert_eq!(game.players[&one].player.position, stayed);
    run(&mut game, "effect give p2 speed");
    run(&mut game, "give p2 stone");
    // How the answer of each success begins: after `as`, a failure says nothing.
    let lines = [
        ("effect clear", "Removed every effect"),
        ("clear", "Removed 1 item"),
        ("spawnpoint", "Set spawn point"),
    ];
    for (line, start) in lines {
        let said = run(&mut game, &format!("execute as p2 run {line}"));
        let answered = said.iter().any(|said| said.contains(start));
        assert!(answered, "{line}: {said:?}");
    }
    let heard = |game: &mut Game| {
        game.take_out(one);
        game.take_out(two);
        run(
            game,
            "execute as p2 at p2 run playsound minecraft:block.anvil.land",
        );
        [game.take_out(one).len(), game.take_out(two).len()]
    };
    let [first, second] = heard(&mut game);
    assert!(first == 0 && second > 0, "{first} {second}");
    run(&mut game, "execute as p2 run kill");
    assert!(game.players[&two].player.health <= 0.0 && game.players[&one].player.health > 0.0);
}

/// `as` and `positioned` change nothing of where the sender looks.
#[test]
fn a_step_keeps_what_it_does_not_change() {
    let (mut game, one, two) = crowd();
    operator(&mut game);
    game.players.get_mut(&one).unwrap().player.yaw = 90.0;
    let from = game.players[&one].player.position;
    let cow = cows(&game)[0];
    let mut moved = |line: &str| {
        typed(&mut game, one, line);
        let at = game.players[&two].player.position;
        at.map(|c| (c * 100.0).round() / 100.0)
    };
    let line = "execute as @e[type=cow,limit=1] run tp p2 ^ ^ ^2";
    assert_eq!(moved(line), [from[0] - 2.0, from[1], from[2]]);
    let line = "execute positioned 10 -60 10 run tp p2 ^ ^ ^2";
    assert_eq!(moved(line), [8.5, -60.0, 10.5]);
    let line = "execute positioned ~ ~3 ~ run tp p2 ~ ~ ~";
    assert_eq!(moved(line), [from[0], from[1] + 3.0, from[2]]);
    // The second cow looks west and down: its position alone is taken.
    let line = "execute positioned as @e[type=cow,x=4.5,y=-60,z=3.5,distance=..0.6] \
                run tp p2 ^ ^ ^2";
    assert_eq!(moved(line), [2.5, -60.0, cow[2]]);
}

#[test]
fn a_sign_runs_as_who_used_it() {
    let (mut game, one, _) = crowd();
    game.sign_command(one, [0.5, -59.5, 0.5], "gamemode survival");
    assert_eq!(game.players[&one].player.game_mode, GameType::Survival);
}
