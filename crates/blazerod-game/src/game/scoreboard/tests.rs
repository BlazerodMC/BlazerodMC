use blazerod_protocol::play::Clientbound;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::game::movement::tests::{arrive, world};
use crate::game::{Game, Out};

/// What the console is told, and the number the line gives back.
fn run(game: &mut Game, line: &str) -> (Vec<String>, Option<i32>) {
    let output = game.run_console(line, false);
    (output.lines, output.result)
}

fn told(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

/// The end of the key of what the console is told, which is one line.
fn says(game: &mut Game, line: &str, key: &str, args: &[&str]) {
    let key = format!("commands.scoreboard.objectives.{key}");
    assert_eq!(run(game, line).0, told(&key, args), "{line}");
}

/// The scoreboard packets waiting for a player, in order.
fn sent(game: &mut Game, id: i32) -> Vec<String> {
    let out = game.take_out(id);
    out.iter()
        .filter_map(|out| {
            let Out::Packet(body) = out else { return None };
            match Clientbound::decode(body).unwrap() {
                Clientbound::SetObjective(p) => Some(format!("{} {}", p.change, p.name.0)),
                Clientbound::SetDisplayObjective(p) => {
                    Some(format!("slot {} {}", p.slot.0, p.objective.0))
                }
                _ => None,
            }
        })
        .collect()
}

fn flat() -> (Game, i32) {
    let (mut game, _) = world(GameType::Creative, &[]);
    let id = arrive(&mut game, GameType::Creative, 2);
    game.tick();
    game.take_out(id);
    (game, id)
}

/// The number each line gives back, and what it says.
#[test]
fn objectives_are_added_listed_and_removed() {
    let (mut game, _) = flat();
    says(&mut game, "scoreboard objectives list", "list.empty", &[]);
    assert_eq!(run(&mut game, "scoreboard objectives list").1, Some(0));
    let (lines, result) = run(&mut game, "scoreboard objectives add one dummy");
    assert_eq!(
        lines,
        told("commands.scoreboard.objectives.add.success", &["[one]"])
    );
    assert_eq!(result, Some(1));
    let added = run(
        &mut game,
        "scoreboard objectives add two dummy {text:\"Points\"}",
    );
    let message = told("commands.scoreboard.objectives.add.success", &["[Points]"]);
    assert_eq!(added, (message, Some(2)));
    let (lines, result) = run(&mut game, "scoreboard objectives add one dummy");
    let duplicate = "commands.scoreboard.objectives.add.duplicate";
    assert_eq!((lines, result), (told(duplicate, &[]), None));
    let listed = run(&mut game, "scoreboard objectives list");
    let message = told(
        "commands.scoreboard.objectives.list.success",
        &["2", "[one], [Points]"],
    );
    assert_eq!(listed, (message, Some(2)));
    let removed = run(&mut game, "scoreboard objectives remove one");
    let message = told("commands.scoreboard.objectives.remove.success", &["[one]"]);
    assert_eq!(removed, (message, Some(1)));
    let gone = run(&mut game, "scoreboard objectives remove one").0;
    assert_eq!(gone, told("arguments.objective.notFound", &["one"]));
}

#[test]
fn a_slot_shows_an_objective_until_it_is_cleared() {
    let (mut game, _) = flat();
    run(
        &mut game,
        "scoreboard objectives add one dummy {text:\"Points\"}",
    );
    let set = "scoreboard objectives setdisplay sidebar";
    says(&mut game, set, "display.alreadyEmpty", &[]);
    let line = format!("{set} one");
    says(&mut game, &line, "display.set", &["sidebar", "Points"]);
    says(&mut game, &line, "display.alreadySet", &[]);
    says(&mut game, set, "display.cleared", &["sidebar"]);
    says(&mut game, set, "display.alreadyEmpty", &[]);
    let unknown = run(&mut game, &format!("{set} two")).0;
    assert_eq!(unknown, told("arguments.objective.notFound", &["two"]));
    assert_eq!(run(&mut game, &line).1, Some(0));
    assert_eq!(run(&mut game, set).1, Some(0));
}

/// A client hears of an objective only while a slot shows it, as `ServerScoreboard` does it.
#[test]
fn only_what_is_shown_is_sent() {
    let (mut game, id) = flat();
    run(&mut game, "scoreboard objectives add a dummy");
    run(&mut game, "scoreboard objectives add b dummy");
    assert_eq!(sent(&mut game, id), [""; 0]);
    let mut after = |line: &str| {
        run(&mut game, &format!("scoreboard objectives {line}"));
        sent(&mut game, id)
    };
    assert_eq!(after("setdisplay sidebar a"), ["0 a", "slot 1 a"]);
    assert_eq!(after("setdisplay list a"), ["slot 0 a"]);
    // Still shown by the list: only the slot changes, then the new one starts.
    assert_eq!(
        after("setdisplay sidebar b"),
        ["slot 1 b", "0 b", "slot 1 b"]
    );
    // No slot shows `a` any more: it is taken away, and `b` is known already.
    assert_eq!(after("setdisplay list b"), ["1 a", "slot 0 b"]);
    assert_eq!(after("setdisplay list"), ["slot 0 "]);
    assert_eq!(after("setdisplay sidebar"), ["1 b"]);
    assert_eq!(
        after("setdisplay sidebar.team.white a"),
        ["0 a", "slot 18 a"]
    );
    assert_eq!(after("setdisplay below_name a"), ["slot 2 a"]);
    assert_eq!(after("remove a"), ["slot 2 ", "1 a"]);
    assert_eq!(after("remove b"), [""; 0]);
}

/// `updateEntireScoreboard`: each objective shown once, with all its slots.
#[test]
fn who_joins_is_told_what_is_shown() {
    let (mut game, _) = flat();
    for line in [
        "add a dummy",
        "add b dummy",
        "add c dummy",
        "setdisplay below_name a",
        "setdisplay list b",
        "setdisplay sidebar a",
    ] {
        run(&mut game, &format!("scoreboard objectives {line}"));
    }
    let id = arrive(&mut game, GameType::Creative, 3);
    assert_eq!(
        sent(&mut game, id),
        ["0 b", "slot 0 b", "0 a", "slot 1 a", "slot 2 a"]
    );
}

#[test]
fn what_is_not_served_is_an_error_of_the_line() {
    let (mut game, _) = flat();
    let unknown = run(&mut game, "scoreboard objectives add a health");
    assert!(unknown.0[0].contains("health"), "{:?}", unknown.0);
    assert_eq!(unknown.1, None);
    let unknown = run(&mut game, "scoreboard objectives setdisplay left");
    assert!(unknown.0[0].contains("left"), "{:?}", unknown.0);
    assert_eq!(run(&mut game, "scoreboard objectives list").1, Some(0));
}

/// The title and the render type a client is given with an objective.
#[test]
fn an_objective_is_sent_with_its_title() {
    let (mut game, id) = flat();
    run(
        &mut game,
        "scoreboard objectives add a dummy {text:\"Points\"}",
    );
    run(&mut game, "scoreboard objectives setdisplay sidebar a");
    let out = game.take_out(id);
    let sent = out.iter().find_map(|out| {
        let Out::Packet(body) = out else { return None };
        match Clientbound::decode(body).unwrap() {
            Clientbound::SetObjective(p) => p.shown.map(|shown| {
                let title = blazerod_nbt::read_network(shown.display.0, 1 << 16)
                    .unwrap()
                    .0;
                (title, shown.render.0, shown.has_format)
            }),
            _ => None,
        }
    });
    let title = blazerod_text::Text::literal("Points").to_nbt();
    assert_eq!(sent, Some((Some(title), 0, false)));
}

#[test]
fn every_display_slot_is_taken() {
    let (mut game, id) = flat();
    run(&mut game, "scoreboard objectives add a dummy");
    for (number, slot) in crate::game::SLOTS.iter().enumerate() {
        run(
            &mut game,
            &format!("scoreboard objectives setdisplay {slot} a"),
        );
        let heard = sent(&mut game, id);
        assert_eq!(heard.last(), Some(&format!("slot {number} a")), "{slot}");
    }
}

/// The name is shown when the mouse is over the title in a message.
#[test]
fn a_listed_objective_names_itself_on_hover() {
    let objective = super::Objective {
        name: "points".to_owned(),
        criterion: super::Criterion::Dummy,
        display: blazerod_text::Text::literal("Score"),
    };
    let shown = format!(
        "{:?}",
        crate::game::commands::scoreboard::formatted(&objective)
    );
    assert!(
        shown.contains("ShowText") && shown.contains("points"),
        "{shown}"
    );
}
