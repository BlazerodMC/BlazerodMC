use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_text::Text;
use blazerod_world::save::GameType;

use crate::game::movement::tests::{arrive, world};
use crate::game::{Game, Out};

fn compound(entries: &[(&str, Tag)]) -> Tag {
    let mut compound = Compound::new();
    for (key, tag) in entries {
        compound.insert(*key, tag.clone());
    }
    Tag::Compound(compound)
}

fn text(value: &str) -> Tag {
    Tag::String(value.into())
}

fn flat() -> Game {
    let (mut game, _) = world(GameType::Creative, &[]);
    game.tick();
    game
}

fn run(game: &mut Game, line: &str) -> Option<i32> {
    game.run_console(line, false).result
}

/// The list `key` of the data, its entries told apart by their names.
fn entries(data: &Tag, key: &str) -> Vec<Compound> {
    let Tag::Compound(data) = data else {
        panic!("{data:?}");
    };
    let Some(Tag::List(all)) = data.get(key) else {
        panic!("{data:?}");
    };
    all.iter()
        .map(|one| match one {
            Tag::Compound(one) => one.clone(),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn what_commands_make_is_written_as_vanilla_writes_it_and_read_again() {
    let mut game = flat();
    assert_eq!(game.take_scoreboard(), None, "nothing to write");
    run(
        &mut game,
        "scoreboard objectives add a dummy {text:\"Points\"}",
    );
    run(&mut game, "scoreboard objectives add t trigger");
    run(&mut game, "scoreboard players set #x a 3");
    run(&mut game, "scoreboard players set #y a 0");
    run(&mut game, "scoreboard players enable #x t");
    run(
        &mut game,
        "scoreboard objectives setdisplay sidebar.team.red a",
    );
    let data = game.take_scoreboard().unwrap();
    assert_eq!(game.take_scoreboard(), None, "written once");

    let title = Text::literal("Points").to_nbt();
    let a = compound(&[("Name", text("a")), ("DisplayName", title)]);
    let t = compound(&[
        ("Name", text("t")),
        ("CriteriaName", text("trigger")),
        ("DisplayName", Text::literal("t").to_nbt()),
    ]);
    let objectives: Vec<Tag> = entries(&data, "Objectives")
        .into_iter()
        .map(Tag::Compound)
        .collect();
    assert_eq!(objectives, [a, t]);
    let score = |name: &str, objective: &str, rest: &[(&str, Tag)]| {
        let mut all = vec![("Name", text(name)), ("Objective", text(objective))];
        all.extend_from_slice(rest);
        compound(&all)
    };
    let scores: Vec<Tag> = entries(&data, "PlayerScores")
        .into_iter()
        .map(Tag::Compound)
        .collect();
    let locked = ("Locked", Tag::Byte(1));
    let expected = [
        score("#x", "a", &[("Score", Tag::Int(3)), locked.clone()]),
        score("#x", "t", &[]),
        score("#y", "a", &[locked]),
    ];
    assert_eq!(scores, expected);

    let mut read = flat();
    assert!(read.load_scoreboard(&data));
    assert_eq!(read.take_scoreboard(), None, "what was read is in the file");
    assert_eq!(run(&mut read, "scoreboard players get #x a"), Some(3));
    let cleared = "scoreboard objectives setdisplay sidebar.team.red";
    assert_eq!(run(&mut read, cleared), Some(0), "it was shown");
    let enabled = "scoreboard players enable #x t";
    assert_eq!(run(&mut read, enabled), None, "still enabled");
}

/// Each change is one to write, and what changes nothing is not.
#[test]
fn only_a_change_is_written() {
    let mut game = flat();
    for (line, changes) in [
        ("objectives add t trigger", true),
        ("objectives add t trigger", false),
        ("players set #x t 1", true),
        ("players set #x t 1", false),
        ("players add #x t 0", false),
        ("players enable #x t", true),
        ("players enable #x t", false),
        ("players get #x t", false),
        ("objectives setdisplay list t", true),
        ("objectives setdisplay list", true),
        ("players reset #z", false),
        // One score of a holder who keeps another.
        ("objectives add d dummy", true),
        ("players set #x d 1", true),
        ("players reset #x d", true),
        ("players reset #x t", true),
        ("players enable #x t", true),
        ("players reset #x", true),
        ("objectives remove t", true),
    ] {
        run(&mut game, &format!("scoreboard {line}"));
        assert_eq!(game.take_scoreboard().is_some(), changes, "{line}");
    }
}

/// What vanilla wrote and is not served stays in the file, as it was.
#[test]
fn what_is_not_served_is_written_back() {
    let title = Text::literal("Health").to_nbt();
    let health = compound(&[
        ("Name", text("h")),
        ("CriteriaName", text("health")),
        ("DisplayName", title),
        ("RenderType", text("hearts")),
        ("display_auto_update", Tag::Byte(1)),
    ]);
    let score = compound(&[
        ("Name", text("#x")),
        ("Objective", text("h")),
        ("Score", Tag::Int(9)),
        ("display", text("Ex")),
    ]);
    let lost = compound(&[("Name", text("#x")), ("Objective", text("gone"))]);
    let teams = Tag::List(vec![compound(&[("Name", text("red"))])]);
    let data = compound(&[
        ("Objectives", Tag::List(vec![health.clone()])),
        ("PlayerScores", Tag::List(vec![score.clone(), lost])),
        ("DisplaySlots", compound(&[("list", text("h"))])),
        ("Teams", teams.clone()),
    ]);
    let mut game = flat();
    assert!(game.load_scoreboard(&data));
    // Commands leave the scores of what the game counts alone.
    for line in ["set #x h 1", "add #x h 1", "remove #x h 1"] {
        assert_eq!(run(&mut game, &format!("scoreboard players {line}")), None);
    }
    let id = arrive(&mut game, GameType::Creative, 2);
    let out = game.take_out(id);
    let render = out.iter().find_map(|out| {
        let Out::Packet(body) = out else { return None };
        match Clientbound::decode(body).unwrap() {
            Clientbound::SetObjective(p) => p.shown.map(|shown| shown.render.0),
            _ => None,
        }
    });
    assert_eq!(render, Some(1), "drawn as hearts");
    run(&mut game, "scoreboard objectives add d dummy");
    let written = game.take_scoreboard().unwrap();
    assert_eq!(
        entries(&written, "Objectives").first(),
        Some(&match health {
            Tag::Compound(health) => health,
            _ => Compound::new(),
        })
    );
    let scores: Vec<Tag> = entries(&written, "PlayerScores")
        .into_iter()
        .map(Tag::Compound)
        .collect();
    assert_eq!(scores, [score], "the score of no objective is dropped");
    let Tag::Compound(written) = written else {
        panic!("a compound");
    };
    assert_eq!(written.get("Teams"), Some(&teams));
}

/// What vanilla would not read is refused whole, so that the file is kept aside.
#[test]
fn what_cannot_be_read_is_refused() {
    let a = compound(&[("Name", text("a")), ("DisplayName", text("A"))]);
    let score = |key: &str, tag: Tag| {
        let fields = [("Name", text("x")), ("Objective", text("a")), (key, tag)];
        let scores = Tag::List(vec![compound(&fields)]);
        let objectives = Tag::List(vec![a.clone()]);
        compound(&[("Objectives", objectives), ("PlayerScores", scores)])
    };
    let objectives = |all: Vec<Tag>| compound(&[("Objectives", Tag::List(all))]);
    let wrong = [
        Tag::Int(1),
        compound(&[("Objectives", Tag::Int(1))]),
        objectives(vec![Tag::Int(1)]),
        objectives(vec![compound(&[("DisplayName", text("A"))])]),
        objectives(vec![compound(&[("Name", text("a"))])]),
        objectives(vec![a.clone(), a.clone()]),
        score("Score", text("1")),
        score("Locked", text("1")),
        compound(&[("DisplaySlots", compound(&[("left", text("a"))]))]),
        compound(&[("DisplaySlots", compound(&[("list", Tag::Int(1))]))]),
        compound(&[("DisplaySlots", Tag::Int(1))]),
    ];
    let mut game = flat();
    run(&mut game, "scoreboard objectives add kept dummy");
    for data in wrong {
        assert!(!game.load_scoreboard(&data), "{data:?}");
    }
    assert_eq!(run(&mut game, "scoreboard objectives list"), Some(1));
    assert!(game.load_scoreboard(&compound(&[])));
}

/// A pull which leaves the score as it was still locks it, which is one to write.
#[test]
fn a_trigger_which_keeps_the_value_is_written() {
    let mut game = flat();
    arrive(&mut game, GameType::Survival, 2);
    run(&mut game, "scoreboard objectives add t trigger");
    run(&mut game, "scoreboard players enable p2 t");
    game.take_scoreboard();
    run(&mut game, "execute as p2 run trigger t add 0");
    assert!(game.take_scoreboard().is_some());
}
