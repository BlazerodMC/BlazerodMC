use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_text::english_message;
use blazerod_world::save::{GameType, hyphenated};

use crate::game::movement::tests::{arrive, world};
use crate::game::{CommandRules, Game, Input, Out};

/// What the console is told, and the number the line gives back.
fn run(game: &mut Game, line: &str) -> (Vec<String>, Option<i32>) {
    let output = game.run_console(line, false);
    (output.lines, output.result)
}

fn told(key: &str, args: &[&str]) -> String {
    format!("System chat: {}", english_message(key, args))
}

/// Runs `scoreboard players <line>`, which says one thing and gives `result` back.
fn says(game: &mut Game, line: &str, key: &str, args: &[&str], result: Option<i32>) {
    let key = format!("commands.scoreboard.players.{key}");
    let said = run(game, &format!("scoreboard players {line}"));
    assert_eq!(said, (vec![told(&key, args)], result), "{line}");
}

/// A world with the objective `a`, and two players, `p2` and `p3`.
fn flat() -> (Game, i32, i32) {
    let (mut game, _) = world(GameType::Creative, &[]);
    let one = arrive(&mut game, GameType::Creative, 2);
    let two = arrive(&mut game, GameType::Creative, 3);
    game.tick();
    run(&mut game, "scoreboard objectives add a dummy");
    game.take_out(one);
    game.take_out(two);
    (game, one, two)
}

#[test]
fn scores_are_set_added_taken_and_read() {
    let (mut game, ..) = flat();
    let null = ["a", "#x"];
    says(&mut game, "get #x a", "get.null", &null, None);
    let set = ["[a]", "#x", "5"];
    says(&mut game, "set #x a 5", "set.success.single", &set, Some(5));
    let add = ["3", "[a]", "#x", "8"];
    says(&mut game, "add #x a 3", "add.success.single", &add, Some(8));
    let remove = ["10", "[a]", "#x", "-2"];
    let key = "remove.success.single";
    says(&mut game, "remove #x a 10", key, &remove, Some(-2));
    let get = ["#x", "-2", "[a]"];
    says(&mut game, "get #x a", "get.success", &get, Some(-2));
    // Java's ints wrap.
    run(&mut game, "scoreboard players set #x a 2147483647");
    let wrapped = run(&mut game, "scoreboard players add #x a 1").1;
    assert_eq!(wrapped, Some(i32::MIN));
    let wrapped = run(&mut game, "scoreboard players remove #x a 1").1;
    assert_eq!(wrapped, Some(i32::MAX));
    for wrong in [
        "add #x a -1",
        "remove #x a -1",
        "set #x b 1",
        "set @e[type=cow] a 1",
    ] {
        let said = run(&mut game, &format!("scoreboard players {wrong}"));
        assert_eq!(said.1, None, "{wrong}: {said:?}");
    }
}

/// `CommandResponseTracker`: `set` counts those given something, the others everyone.
#[test]
fn two_targets_are_counted() {
    let (mut game, ..) = flat();
    let set = ["[a]", "3", "4"];
    says(
        &mut game,
        "set @a a 4",
        "set.success.multiple",
        &set,
        Some(12),
    );
    let add = ["1", "[a]", "3"];
    says(
        &mut game,
        "add @a a 1",
        "add.success.multiple",
        &add,
        Some(15),
    );
    let remove = ["5", "[a]", "3"];
    let key = "remove.success.multiple";
    says(&mut game, "remove @a a 5", key, &remove, Some(0));
    let zero = ["[a]", "0", "0"];
    says(
        &mut game,
        "set @a a 0",
        "set.success.multiple",
        &zero,
        Some(0),
    );
    let reset = ["[a]", "3"];
    let key = "reset.specific.multiple";
    says(&mut game, "reset @a a", key, &reset, Some(3));
    run(&mut game, "scoreboard players set @a a 1");
    says(&mut game, "reset *", "reset.all.multiple", &["3"], Some(3));
    let empty = run(&mut game, "scoreboard players set * a 1");
    let message = told("argument.scoreHolder.empty", &[]);
    assert_eq!(empty, (vec![message], None));
}

/// A name finds the player online, a UUID the entity, and `#` hides from both.
#[test]
fn holders_are_named_as_in_vanilla() {
    let (mut game, ..) = flat();
    let set = ["[a]", "p2", "1"];
    says(&mut game, "set P2 a 1", "set.success.single", &set, Some(1));
    says(
        &mut game,
        "get @a[name=p2,limit=1] a",
        "get.success",
        &["p2", "1", "[a]"],
        Some(1),
    );
    let uuid = hyphenated(3);
    let set = ["[a]", "p3", "2"];
    let line = format!("set {uuid} a 2");
    says(&mut game, &line, "set.success.single", &set, Some(2));
    run(&mut game, "scoreboard players set #p2 a 7");
    run(&mut game, "summon cow 3 -60 3 {NoAI:1b,CustomName:\"Bo\"}");
    let set = ["[a]", "Bo", "3"];
    let line = "set @e[type=cow] a 3";
    says(&mut game, line, "set.success.single", &set, Some(3));
    let cow = game.mobs().iter().next().map(|mob| hyphenated(mob.uuid));
    let listed = [cow.unwrap(), "#p2".into(), "p2".into(), "p3".into()];
    let mut listed: Vec<&str> = listed.iter().map(String::as_str).collect();
    listed.sort_unstable();
    let names = listed.join(", ");
    says(&mut game, "list", "list.success", &["4", &names], Some(4));
}

#[test]
fn what_a_holder_has_is_listed() {
    let (mut game, ..) = flat();
    says(&mut game, "list", "list.empty", &[], Some(0));
    let empty = ["#x"];
    says(&mut game, "list #x", "list.entity.empty", &empty, Some(0));
    run(&mut game, "scoreboard objectives add b dummy");
    run(&mut game, "scoreboard players set #x a 1");
    run(&mut game, "scoreboard players set #x b 2");
    let entry = |name: &str, score: &str| {
        let key = "commands.scoreboard.players.list.entity.entry";
        told(key, &[name, score])
    };
    let header = "commands.scoreboard.players.list.entity.success";
    let lines = vec![
        told(header, &["#x", "2"]),
        entry("[a]", "1"),
        entry("[b]", "2"),
    ];
    let said = run(&mut game, "scoreboard players list #x");
    assert_eq!(said, (lines, Some(2)));
    // The holder stays when its objectives go, and goes with its last score reset.
    run(&mut game, "scoreboard objectives remove a");
    says(&mut game, "list", "list.success", &["1", "#x"], Some(1));
    run(&mut game, "scoreboard players reset #x b");
    says(&mut game, "list", "list.empty", &[], Some(0));
}

/// What is destroyed loses its scores; what only leaves the world with its chunk keeps them.
#[test]
fn a_killed_entity_loses_its_scores_and_an_unloaded_one_keeps_them() {
    let (mut game, ..) = flat();
    for (kill, left) in [(true, 0), (false, 1)] {
        run(&mut game, "summon cow 3 -60 3 {NoAI:1b}");
        let set = run(&mut game, "scoreboard players set @e[type=cow] a 1");
        assert_eq!(set.1, Some(1), "{kill}: {set:?}");
        let ids: Vec<i32> = game.entities.store.entities().map(|e| e.id()).collect();
        match kill {
            true => game.remove_entities(&ids),
            false => game.unload_entities(&ids),
        }
        assert_eq!(run(&mut game, "scoreboard players list").1, Some(left));
    }
}

/// The score packets waiting for a player.
fn sent(game: &mut Game, id: i32) -> Vec<String> {
    let out = game.take_out(id);
    out.iter()
        .filter_map(|out| {
            let Out::Packet(body) = out else { return None };
            match Clientbound::decode(body).unwrap() {
                Clientbound::SetScore(p) => {
                    Some(format!("set {} {} {}", p.owner.0, p.objective.0, p.score.0))
                }
                Clientbound::ResetScore(p) => {
                    let objective = p.objective.map_or_else(String::new, |o| o.0.into_owned());
                    Some(format!("reset {} {objective}", p.owner.0))
                }
                _ => None,
            }
        })
        .collect()
}

#[test]
fn scores_are_sent_while_their_objective_is_shown() {
    let (mut game, one, two) = flat();
    let after = |game: &mut Game, line: &str| {
        run(game, &format!("scoreboard {line}"));
        let heard = sent(game, one);
        assert_eq!(sent(game, two), heard, "{line}");
        heard
    };
    let none = [""; 0];
    assert_eq!(after(&mut game, "players set #x a 1"), none);
    assert_eq!(after(&mut game, "players reset #x"), none);
    assert_eq!(after(&mut game, "players set #x a 1"), none);
    let shown = after(&mut game, "objectives setdisplay sidebar a");
    assert_eq!(shown, ["set #x a 1"]);
    assert_eq!(after(&mut game, "players set #x a 1"), none);
    assert_eq!(after(&mut game, "players set #x a 2"), ["set #x a 2"]);
    // A new score is told even when it is 0.
    assert_eq!(after(&mut game, "players set #y a 0"), ["set #y a 0"]);
    assert_eq!(after(&mut game, "objectives add b dummy"), none);
    assert_eq!(after(&mut game, "players set #x b 9"), none);
    assert_eq!(after(&mut game, "players reset #x b"), none);
    assert_eq!(after(&mut game, "players reset #x a"), ["reset #x "]);
    assert_eq!(after(&mut game, "players set #y b 1"), none);
    assert_eq!(after(&mut game, "players reset #y a"), ["reset #y a"]);
    assert_eq!(after(&mut game, "players reset #z"), none);
    let id = arrive(&mut game, GameType::Creative, 4);
    assert_eq!(sent(&mut game, id), none, "#y has no score in `a` any more");
    run(&mut game, "scoreboard players set #w a 4");
    let id = arrive(&mut game, GameType::Creative, 5);
    assert_eq!(sent(&mut game, id), ["set #w a 4"]);
}

/// What changes something is told to the other operators; reading is not.
#[test]
fn the_other_operators_hear_of_changes_only() {
    let (mut game, one, two) = flat();
    game.set_command_rules(CommandRules {
        operators: [(2, 2), (3, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    let key: &[u8] = b"chat.type.admin";
    let told =
        |out: &Out| matches!(out, Out::Packet(body) if body.windows(key.len()).any(|w| w == key));
    for (line, heard) in [
        ("scoreboard players set #x a 1", true),
        ("scoreboard players add #x a 1", true),
        ("scoreboard players remove #x a 1", true),
        ("scoreboard players get #x a", false),
        ("scoreboard players list", false),
        ("scoreboard players list #x", false),
        ("scoreboard players reset #x", true),
        ("scoreboard objectives list", false),
    ] {
        game.take_out(two);
        game.input(one, Input::ChatCommand(line.to_owned()))
            .unwrap();
        game.tick();
        assert_eq!(game.take_out(two).iter().any(told), heard, "{line}");
    }
}

/// `#a` with 7 and `#b` with -2 in `o`.
fn two_scores() -> Game {
    let (mut game, _) = world(GameType::Creative, &[]);
    game.tick();
    for line in [
        "objectives add o dummy",
        "players set #a o 7",
        "players set #b o -2",
    ] {
        game.run_console(&format!("scoreboard {line}"), false);
    }
    game
}

fn value_of(game: &mut Game, holder: &str) -> Option<i32> {
    let line = format!("scoreboard players get {holder} o");
    game.run_console(&line, false).result
}

#[test]
fn an_operation_combines_two_scores_as_java_does() {
    for (operation, left, right) in [
        ("=", -2, -2),
        ("+=", 5, -2),
        ("-=", 9, -2),
        ("*=", -14, -2),
        // Rounded down, and the remainder has the sign of the divisor.
        ("/=", -4, -2),
        ("%=", -1, -2),
        ("<", -2, -2),
        (">", 7, -2),
        ("><", -2, 7),
    ] {
        let mut game = two_scores();
        let line = format!("scoreboard players operation #a o {operation} #b o");
        let done = game.run_console(&line, false);
        assert_eq!(done.result, Some(left), "{operation}: {:?}", done.lines);
        assert_eq!(value_of(&mut game, "#a"), Some(left), "{operation}");
        assert_eq!(value_of(&mut game, "#b"), Some(right), "{operation}");
    }
}

/// The ends of `int` wrap, and a zero divisor stops the line where it is.
#[test]
fn an_operation_at_the_ends_of_int_and_by_zero() {
    let mut game = two_scores();
    let run = |game: &mut Game, line: &str| {
        game.run_console(&format!("scoreboard players {line}"), false)
    };
    run(&mut game, "set #a o -2147483648");
    run(&mut game, "set #b o -1");
    for (operation, expected) in [("/=", i32::MIN), ("%=", 0), ("*=", 0), ("-=", 1)] {
        let done = run(&mut game, &format!("operation #a o {operation} #b o"));
        assert_eq!(done.result, Some(expected), "{operation}: {:?}", done.lines);
    }
    for operation in ["/=", "%="] {
        let line = format!("operation #a o {operation} #none o");
        let failed = run(&mut game, &line);
        let message = english_message("arguments.operation.div0", &[]);
        assert_eq!(failed.lines, [format!("System chat: {message}")]);
        assert_eq!(failed.result, None);
    }
    // The score which was only read is there from then on.
    assert_eq!(value_of(&mut game, "#none"), Some(0));
    assert_eq!(value_of(&mut game, "#a"), Some(1));
    let wrong = run(&mut game, "operation #a o ^= #b o");
    let message = english_message("arguments.operation.invalid", &[]);
    assert_eq!(wrong.lines, [format!("System chat: {message}")]);
}

/// Each target takes every source in turn; one alone is named.
#[test]
fn an_operation_over_several_holders() {
    let mut game = two_scores();
    let run = |game: &mut Game, line: &str| {
        game.run_console(&format!("scoreboard players {line}"), false)
    };
    let done = run(&mut game, "operation * o += * o");
    // `#a` is 7+7-2 = 12, then `#b` is -2+12 = 10, which it adds to itself.
    assert_eq!(done.result, Some(32), "{:?}", done.lines);
    let told = english_message(
        "commands.scoreboard.players.operation.success.multiple",
        &["[o]", "2"],
    );
    assert_eq!(done.lines, [format!("System chat: {told}")]);
    assert_eq!(value_of(&mut game, "#b"), Some(20));
    let done = run(&mut game, "operation #new o += * o");
    assert_eq!(done.result, Some(32));
    let told = english_message(
        "commands.scoreboard.players.operation.success.single",
        &["[o]", "#new", "32"],
    );
    assert_eq!(done.lines, [format!("System chat: {told}")]);
}

/// What the game counts is neither the target of an operation nor the source of a swap.
#[test]
fn an_operation_does_not_write_what_the_game_counts() {
    let mut game = two_scores();
    game.run_console("scoreboard objectives add h dummy", false);
    game.run_console("scoreboard players set #a h 20", false);
    let mut data = game.take_scoreboard().unwrap();
    let Tag::Compound(all) = &mut data else {
        panic!("{data:?}");
    };
    let Some(Tag::List(objectives)) = all.get("Objectives") else {
        panic!("no objectives");
    };
    let mut objectives = objectives.clone();
    for objective in &mut objectives {
        let Tag::Compound(objective) = objective else {
            panic!("{objective:?}");
        };
        if objective.get("Name") == Some(&Tag::String("h".into())) {
            objective.insert("CriteriaName", Tag::String("health".into()));
        }
    }
    all.insert("Objectives", Tag::List(objectives));
    assert!(game.load_scoreboard(&data));
    let message = english_message("arguments.objective.readonly", &["h"]);
    for line in ["#a h = #a o", "#a o >< #a h"] {
        let line = format!("scoreboard players operation {line}");
        let refused = game.run_console(&line, false);
        assert_eq!(refused.lines, [format!("System chat: {message}")], "{line}");
    }
    assert_eq!(value_of(&mut game, "#a"), Some(7));
    // It is read all the same.
    let line = "scoreboard players operation #a o += #a h";
    assert_eq!(game.run_console(line, false).result, Some(27));
    assert!(game.take_scoreboard().is_some());
}

/// What an operation makes is told and kept even when no value changes, and the operators
/// hear of it.
#[test]
fn an_operation_tells_of_the_scores_it_makes() {
    let (mut game, _, two) = flat();
    for line in [
        "objectives add o dummy",
        "objectives setdisplay sidebar o",
        "players set #a o 7",
    ] {
        game.run_console(&format!("scoreboard {line}"), false);
    }
    game.set_command_rules(CommandRules {
        operators: [(3, 4)].into(),
        ..CommandRules::default()
    });
    game.take_out(two);
    game.take_scoreboard();
    // The source is made: the target keeps its value.
    game.run_console("scoreboard players operation #a o += #source o", true);
    let out = game.take_out(two);
    let told = out.iter().any(|out| match out {
        Out::Packet(body) => body.windows(15).any(|at| at == b"chat.type.admin"),
        _ => false,
    });
    assert!(told);
    let data = game.take_scoreboard().expect("a new score is written");
    let (mut read, _) = world(GameType::Creative, &[]);
    assert!(read.load_scoreboard(&data));
    assert_eq!(value_of(&mut read, "#source"), Some(0));
    // A target made at 0 and left there; its source is only read, so not told.
    game.run_console("scoreboard players operation #target o += #other o", false);
    assert_eq!(sent(&mut game, two), ["set #target o 0"]);
    // Both sides of a swap are written, so both are told of, though nothing changes.
    game.run_console("scoreboard players operation #left o >< #right o", false);
    let expected = ["set #left o 0", "set #right o 0"];
    assert_eq!(sent(&mut game, two), expected);
}

/// `scores=` holds for creatures too, by their UUID.
#[test]
fn creatures_are_filtered_by_their_scores() {
    let mut game = two_scores();
    for line in [
        "summon cow 3 -60 3",
        "summon pig 3 -60 3",
        "scoreboard players set @e[type=cow] o 4",
    ] {
        game.run_console(line, false);
    }
    let found = game.run_console("tag @e[scores={o=4}] add four", false);
    assert_eq!(found.result, Some(1));
}
