//! `if score`, `unless score` and `store ... score`, through the commands as typed.

use blazerod_nbt::Tag;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::game::Game;
use crate::game::movement::tests::{arrive, world};

/// Two players, `#a` with 3, `#b` with 5 and `#z` with 0 in `o`; `#a` nothing in `e`.
fn scene() -> Game {
    let (mut game, _) = world(GameType::Creative, &[]);
    arrive(&mut game, GameType::Creative, 2);
    game.tick();
    for line in [
        "objectives add o dummy",
        "objectives add e dummy",
        "players set #a o 3",
        "players set #b o 5",
        "players set #z o 0",
    ] {
        run(&mut game, &format!("scoreboard {line}"));
    }
    game
}

fn run(game: &mut Game, line: &str) -> Option<i32> {
    game.run_console(line, false).result
}

fn said(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, false).lines
}

fn told(key: &str, args: &[&str]) -> String {
    format!("System chat: {}", english_message(key, args))
}

fn score(game: &mut Game, holder: &str, objective: &str) -> Option<i32> {
    run(
        game,
        &format!("scoreboard players get {holder} {objective}"),
    )
}

#[test]
fn scores_are_compared_with_each_other_and_with_ranges() {
    let mut game = scene();
    // What `#a` (3) passes against `#a`, `#b` (5) and `#z` (0).
    for (operator, expected) in [
        ("=", [true, false, false]),
        ("<", [false, true, false]),
        ("<=", [true, true, false]),
        (">", [false, false, true]),
        (">=", [true, false, true]),
    ] {
        for (other, passes) in ["#a", "#b", "#z"].into_iter().zip(expected) {
            let line = format!("execute if score #a o {operator} {other} o");
            assert_eq!(run(&mut game, &line), passes.then_some(1), "{line}");
            let line = format!("execute unless score #a o {operator} {other} o");
            assert_eq!(run(&mut game, &line), (!passes).then_some(1), "{line}");
        }
    }
    for (range, passes) in [
        ("3", true),
        ("2", false),
        ("3..", true),
        ("4..", false),
        ("..3", true),
        ("..2", false),
        ("1..3", true),
        ("-5..2", false),
    ] {
        let line = format!("execute if score #a o matches {range}");
        assert_eq!(run(&mut game, &line), passes.then_some(1), "{range}");
    }
}

/// A score never given passes nothing, on either side.
#[test]
fn what_has_no_score_passes_nothing() {
    let mut game = scene();
    for line in [
        "score #a e matches -100..",
        "score #nobody o matches -100..",
        "score #a e = #a e",
        "score #a o = #a e",
        "score #a e = #a o",
    ] {
        assert_eq!(
            run(&mut game, &format!("execute if {line}")),
            None,
            "{line}"
        );
        let unless = format!("execute unless {line}");
        assert_eq!(run(&mut game, &unless), Some(1), "{line}");
    }
    let passed = said(&mut game, "execute if score #a o matches 3");
    assert_eq!(passed, [told("commands.execute.conditional.pass", &[])]);
    let failed = said(&mut game, "execute if score #a o matches 4");
    assert_eq!(failed, [told("commands.execute.conditional.fail", &[])]);
    let missing = said(&mut game, "execute if score #a none matches 4");
    let missing_key = "arguments.objective.notFound";
    assert_eq!(missing, [told(missing_key, &["none"])]);
    // One holder is asked for: `*` names none.
    let all = said(&mut game, "execute if score * o matches 3");
    assert_eq!(all, [told("argument.scoreHolder.empty", &[])]);
}

/// The condition is asked for each source of the line, and passes those which hold.
#[test]
fn a_condition_passes_the_sources_which_hold() {
    let mut game = scene();
    run(&mut game, "scoreboard players set p2 o 1");
    let line = "execute as @a if score @s o matches 1 run scoreboard players set @s e 9";
    run(&mut game, line);
    assert_eq!(score(&mut game, "p2", "e"), Some(9));
    assert_eq!(score(&mut game, "p1", "e"), None);
}

#[test]
fn what_a_command_gives_back_or_whether_it_succeeded_is_stored() {
    let mut game = scene();
    let line = "execute store result score #r e run scoreboard players get #b o";
    assert_eq!(run(&mut game, line), Some(5));
    assert_eq!(score(&mut game, "#r", "e"), Some(5));
    let line = "execute store success score #r e run scoreboard players get #b o";
    run(&mut game, line);
    assert_eq!(score(&mut game, "#r", "e"), Some(1));
    // A failure stores 0 either way.
    for what in ["result", "success"] {
        run(&mut game, "scoreboard players set #r e 8");
        let line = format!("execute store {what} score #r e run scoreboard players get #no o");
        assert_eq!(run(&mut game, &line), None);
        assert_eq!(score(&mut game, "#r", "e"), Some(0), "{what}");
    }
    // A condition which ends the line is a command of its own.
    run(
        &mut game,
        "execute store success score #r e if score #a o matches 3",
    );
    assert_eq!(score(&mut game, "#r", "e"), Some(1));
    run(
        &mut game,
        "execute store success score #r e if score #a o matches 4",
    );
    assert_eq!(score(&mut game, "#r", "e"), Some(0));
}

/// Nothing runs, nothing is stored: a condition on the way, or a line which does not parse.
#[test]
fn nothing_is_stored_when_nothing_runs() {
    let mut game = scene();
    run(&mut game, "scoreboard players set #r e 8");
    run(
        &mut game,
        "execute store result score #r e if score #a o matches 4 run say hi",
    );
    run(&mut game, "execute store result score #r e run nonsense");
    // The search of `locate` answers later: nothing is stored.
    let locate = "execute store success score #r e run locate biome minecraft:plains";
    run(&mut game, locate);
    assert_eq!(game.take_locate_jobs().len(), 1);
    assert_eq!(score(&mut game, "#r", "e"), Some(8));
}

/// Each store of a line is told, and each source of a fork in turn.
#[test]
fn several_holders_stores_and_sources_are_all_written() {
    let mut game = scene();
    let line = "execute store result score @a e store success score #s e \
                run scoreboard players get #b o";
    run(&mut game, line);
    for (holder, value) in [("p1", 5), ("p2", 5), ("#s", 1)] {
        assert_eq!(score(&mut game, holder, "e"), Some(value), "{holder}");
    }
    // Who is stored in is who the store sees, before `as` changes `@s`.
    let line = "execute as @a store result score @s e run scoreboard players set @s o 7";
    run(&mut game, line);
    assert_eq!(score(&mut game, "p1", "e"), Some(7));
    assert_eq!(score(&mut game, "p2", "e"), Some(7));
    // `*` is every holder with a score.
    run(
        &mut game,
        "execute store result score * e run scoreboard players get #a o",
    );
    for holder in ["#a", "#b", "#z", "#r", "#s", "p1"] {
        let expected = (holder != "#r").then_some(3);
        assert_eq!(score(&mut game, holder, "e"), expected, "{holder}");
    }
}

#[test]
fn a_store_which_cannot_be_written_is_refused_or_dropped() {
    let mut game = scene();
    let line = "execute store result score #r none run say hi";
    let missing = said(&mut game, line);
    assert_eq!(missing, [told("arguments.objective.notFound", &["none"])]);
    // The command takes the objective it was to store in.
    run(
        &mut game,
        "execute store result score #r e run scoreboard objectives remove e",
    );
    assert_eq!(run(&mut game, "scoreboard objectives list"), Some(1));
    assert_eq!(score(&mut game, "#r", "e"), None);
    // Nothing was kept under its name.
    run(&mut game, "scoreboard objectives add e dummy");
    assert_eq!(score(&mut game, "#r", "e"), None);
}

/// What the game counts, such as the health of a vanilla world, is not for a store to write.
#[test]
fn a_store_leaves_what_the_game_counts() {
    let mut game = scene();
    run(&mut game, "scoreboard players set #r e 8");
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
        if objective.get("Name") == Some(&Tag::String("e".into())) {
            objective.insert("CriteriaName", Tag::String("health".into()));
        }
    }
    all.insert("Objectives", Tag::List(objectives));
    assert!(game.load_scoreboard(&data));
    let line = "execute store result score #r e run scoreboard players get #b o";
    assert_eq!(run(&mut game, line), Some(5));
    assert_eq!(score(&mut game, "#r", "e"), Some(8));
}

/// `scores={...}` keeps who has each score in its range.
#[test]
fn a_selector_keeps_those_whose_scores_are_in_range() {
    let mut game = scene();
    run(&mut game, "summon cow 3 -60 3 {NoAI:1b}");
    game.tick();
    run(&mut game, "scoreboard players set p1 o 3");
    run(&mut game, "scoreboard players set p2 o 5");
    run(&mut game, "scoreboard players set p2 e 1");
    run(&mut game, "scoreboard players set @e[type=cow] o 3");
    let mut found = |selector: &str| {
        let line = format!("execute if entity {selector}");
        game.run_console(&line, false).result.unwrap_or(0)
    };
    assert_eq!(found("@e[scores={o=3}]"), 2);
    assert_eq!(found("@a[scores={o=3}]"), 1);
    assert_eq!(found("@a[scores={o=3..}]"), 2);
    assert_eq!(found("@a[scores={o=3..,e=1}]"), 1);
    assert_eq!(found("@a[scores={ o = ..4 , e = 1 }]"), 0);
    // The last range written for an objective counts.
    assert_eq!(found("@a[scores={o=3,o=5}]"), 1);
    assert_eq!(found("@a[scores={}]"), 2);
    assert_eq!(found("@a[scores={none=0..}]"), 0);
    assert_eq!(found("@p[scores={o=5}]"), 1);
    assert_eq!(found("@a[limit=1,scores={o=5}]"), 1);
    for (wrong, key) in [
        ("@a[scores=3]", "parsing.expected"),
        ("@a[scores={o}]", "parsing.expected"),
        ("@a[scores={o=2..1}]", "argument.range.swapped"),
        (
            "@a[scores={},scores={}]",
            "argument.entity.options.inapplicable",
        ),
    ] {
        let line = format!("execute if entity {wrong}");
        let said = said(&mut game, &line);
        let arg = match key {
            "parsing.expected" => Some(if wrong.ends_with("3]") { "{" } else { "=" }),
            "argument.entity.options.inapplicable" => Some("scores"),
            _ => None,
        };
        let message = english_message(key, arg.as_slice());
        assert!(said[0].contains(&message), "{wrong}: {said:?}");
    }
}
