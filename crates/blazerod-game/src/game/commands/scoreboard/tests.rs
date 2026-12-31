//! `objectives modify` and `players display`, through the commands as typed: what they say,
//! what clients are sent and what the file keeps.

use blazerod_nbt::{Compound, Tag, read_network};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::ShownNumberFormat;
use blazerod_text::{Text, english_message};
use blazerod_world::save::GameType;

use crate::game::movement::tests::{arrive, world};
use crate::game::{CommandRules, Game, Out};

/// The objective `o` in the sidebar, `#a` with 3 in it, and a player who sees it.
fn scene() -> (Game, i32) {
    let (mut game, _) = world(GameType::Creative, &[]);
    let id = arrive(&mut game, GameType::Creative, 2);
    game.tick();
    for line in [
        "objectives add o dummy",
        "objectives setdisplay sidebar o",
        "players set #a o 3",
    ] {
        run(&mut game, &format!("scoreboard {line}"));
    }
    game.take_out(id);
    game.take_scoreboard();
    (game, id)
}

/// What the console is told, and the number the line gives back.
fn run(game: &mut Game, line: &str) -> (Vec<String>, Option<i32>) {
    let output = game.run_console(line, false);
    (output.lines, output.result)
}

/// Runs `scoreboard <line>`, which says `key` and gives `result` back.
fn says(game: &mut Game, line: &str, key: &str, args: &[&str], result: i32) {
    let got = run(game, &format!("scoreboard {line}"));
    let key = format!("commands.scoreboard.{key}");
    let said = format!("System chat: {}", english_message(&key, args));
    assert_eq!(got, (vec![said], Some(result)), "{line}");
}

fn nbt(bytes: &[u8]) -> Tag {
    read_network(bytes, 1 << 16).unwrap().0.unwrap()
}

/// A number format as sent: which, and what it says.
type Format = Option<(i32, Option<Tag>)>;

#[derive(Debug, PartialEq)]
enum Sent {
    Objective {
        change: u8,
        title: Tag,
        hearts: bool,
        format: Format,
    },
    Score {
        owner: String,
        value: i32,
        display: Option<Tag>,
        format: Format,
    },
}

fn format_sent(format: Option<ShownNumberFormat>) -> Format {
    format.map(|format| (format.kind.0, format.content.map(|raw| nbt(raw.0))))
}

fn sent(game: &mut Game, id: i32) -> Vec<Sent> {
    let out = game.take_out(id);
    out.iter()
        .filter_map(|out| {
            let Out::Packet(body) = out else { return None };
            match Clientbound::decode(body).unwrap() {
                Clientbound::SetObjective(p) => p.shown.map(|shown| Sent::Objective {
                    change: p.change,
                    title: nbt(shown.display.0),
                    hearts: shown.render.0 == 1,
                    format: format_sent(shown.format),
                }),
                Clientbound::SetScore(p) => Some(Sent::Score {
                    owner: p.owner.0.into_owned(),
                    value: p.score.0,
                    display: p.display.map(|raw| nbt(raw.0)),
                    format: format_sent(p.format),
                }),
                _ => None,
            }
        })
        .collect()
}

fn text(value: &str) -> Tag {
    Text::literal(value.to_owned()).to_nbt()
}

/// What a player is sent who joins a game which read the file of `game`.
fn joined_again(game: &mut Game) -> Vec<Sent> {
    let data = game.take_scoreboard().expect("something to write");
    let (mut read, _) = world(GameType::Creative, &[]);
    assert!(read.load_scoreboard(&data));
    let id = arrive(&mut read, GameType::Creative, 2);
    sent(&mut read, id)
}

#[test]
fn an_objective_is_given_another_look() {
    let (mut game, id) = scene();
    let shown = |hearts| Sent::Objective {
        change: 2,
        title: text("Coins"),
        hearts,
        format: None,
    };
    let key = "objectives.modify.displayname";
    let line = "objectives modify o displayname \"Coins\"";
    says(&mut game, line, key, &["o", "[Coins]"], 0);
    assert_eq!(sent(&mut game, id), [shown(false)]);
    let key = "objectives.modify.rendertype";
    let line = "objectives modify o rendertype hearts";
    says(&mut game, line, key, &["[Coins]"], 0);
    assert_eq!(sent(&mut game, id), [shown(true)]);
    let key = "objectives.modify.displayAutoUpdate.enable";
    let line = "objectives modify o displayautoupdate true";
    says(&mut game, line, key, &["o"], 0);
    sent(&mut game, id);
    assert!(joined_again(&mut game).contains(&Sent::Objective {
        change: 0,
        title: text("Coins"),
        hearts: true,
        format: None,
    }));
    // What is so already is not said, sent or written.
    for line in [
        "displayname \"Coins\"",
        "rendertype hearts",
        "displayautoupdate true",
    ] {
        let line = format!("scoreboard objectives modify o {line}");
        assert_eq!(run(&mut game, &line), (vec![], Some(0)), "{line}");
    }
    assert_eq!(sent(&mut game, id), []);
    assert_eq!(game.take_scoreboard(), None);
    let key = "objectives.modify.rendertype";
    let line = "objectives modify o rendertype integer";
    says(&mut game, line, key, &["[Coins]"], 0);
    let key = "objectives.modify.displayAutoUpdate.disable";
    let line = "objectives modify o displayautoupdate false";
    says(&mut game, line, key, &["o"], 0);
    assert!(joined_again(&mut game).contains(&Sent::Objective {
        change: 0,
        title: text("Coins"),
        hearts: false,
        format: None,
    }));
}

#[test]
fn a_number_format_is_sent_and_kept() {
    let (mut game, id) = scene();
    let shown = |change, format| Sent::Objective {
        change,
        title: text("o"),
        hearts: false,
        format,
    };
    let mut style = Compound::new();
    style.insert("bold", Tag::Byte(1));
    let styled = Some((1, Some(Tag::Compound(style))));
    for (written, format) in [
        ("blank", Some((0, None))),
        ("fixed \"x\"", Some((2, Some(text("x"))))),
        ("styled {bold:true,text:\"no\"}", styled),
    ] {
        let line = format!("objectives modify o numberformat {written}");
        let key = "objectives.modify.objectiveFormat.set";
        says(&mut game, &line, key, &["o"], 0);
        assert_eq!(sent(&mut game, id), [shown(2, format.clone())], "{written}");
        let joined = joined_again(&mut game);
        assert!(joined.contains(&shown(0, format)), "{written}: {joined:?}");
    }
    let key = "objectives.modify.objectiveFormat.clear";
    says(
        &mut game,
        "objectives modify o numberformat",
        key,
        &["o"],
        0,
    );
    assert_eq!(sent(&mut game, id), [shown(2, None)]);

    for wrong in ["styled 3", "styled {color:\"no such\"}"] {
        let line = format!("scoreboard objectives modify o numberformat {wrong}");
        let (lines, result) = run(&mut game, &line);
        assert_eq!(result, None, "{wrong}: {lines:?}");
        assert!(lines[0].contains("Invalid style"), "{wrong}: {lines:?}");
    }
}

fn score(owner: &str, value: i32, display: Option<&str>, format: Format) -> Sent {
    Sent::Score {
        owner: owner.to_owned(),
        value,
        display: display.map(text),
        format,
    }
}

#[test]
fn a_score_is_given_a_name_and_a_format() {
    let (mut game, id) = scene();
    let key = "players.display.name.set.success.single";
    let line = "players display name #a o \"Ay\"";
    says(&mut game, line, key, &["Ay", "#a", "[o]"], 1);
    assert_eq!(sent(&mut game, id), [score("#a", 3, Some("Ay"), None)]);
    // The same name again is told to the sender and sent to nobody.
    says(&mut game, line, key, &["Ay", "#a", "[o]"], 1);
    assert_eq!(sent(&mut game, id), []);
    let key = "players.display.numberFormat.set.success.single";
    let line = "players display numberformat #a o blank";
    says(&mut game, line, key, &["#a", "[o]"], 1);
    let blank = Some((0, None));
    let expected = score("#a", 3, Some("Ay"), blank);
    assert_eq!(sent(&mut game, id), std::slice::from_ref(&expected));
    let joined = joined_again(&mut game);
    assert!(joined.contains(&expected), "{joined:?}");

    let key = "players.display.numberFormat.clear.success.single";
    let line = "players display numberformat #a o";
    says(&mut game, line, key, &["#a", "[o]"], 1);
    let key = "players.display.name.clear.success.single";
    says(
        &mut game,
        "players display name #a o",
        key,
        &["#a", "[o]"],
        1,
    );
    assert_eq!(
        sent(&mut game, id).last(),
        Some(&score("#a", 3, None, None))
    );

    // Two holders are counted.
    run(&mut game, "scoreboard players set #b o 1");
    sent(&mut game, id);
    let key = "players.display.name.clear.success.multiple";
    says(&mut game, "players display name * o", key, &["2", "[o]"], 2);
    // A score which did not exist is made, at 0, and told.
    let key = "players.display.name.clear.success.single";
    let line = "players display name #new o";
    says(&mut game, line, key, &["#new", "[o]"], 1);
    assert_eq!(sent(&mut game, id), [score("#new", 0, None, None)]);
}

/// With `displayautoupdate`, a score of an entity takes its name when written.
#[test]
fn a_score_takes_the_name_of_its_holder() {
    let (mut game, id) = scene();
    run(&mut game, "scoreboard players set p2 o 1");
    sent(&mut game, id);
    let named = |sent: Vec<Sent>| match sent.as_slice() {
        [Sent::Score { display, .. }] => display.is_some(),
        other => panic!("{other:?}"),
    };
    let auto = "scoreboard objectives modify o displayautoupdate true";
    run(&mut game, auto);
    sent(&mut game, id);
    // The value stays: the name alone is new.
    run(&mut game, "scoreboard players set p2 o 1");
    assert!(named(sent(&mut game, id)));
    run(&mut game, "scoreboard players set p2 o 1");
    assert_eq!(sent(&mut game, id), []);
    run(&mut game, "scoreboard players set #a o 4");
    assert!(!named(sent(&mut game, id)), "no entity has this name");
}

fn compound(entries: &[(&str, Tag)]) -> Tag {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(*key, value.clone());
    }
    Tag::Compound(compound)
}

/// The entry of the list `list` of the file.
fn entry(data: &Tag, list: &str) -> Compound {
    let Tag::Compound(data) = data else {
        panic!("{data:?}");
    };
    match data.get(list) {
        Some(Tag::List(all)) => match all.as_slice() {
            [Tag::Compound(one)] => one.clone(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

/// The keys and values of `scoreboard.dat` are vanilla's.
#[test]
fn the_file_holds_the_look_as_vanilla_writes_it() {
    let (mut game, _) = scene();
    let word = |word: &str| Tag::String(word.into());
    for line in [
        "objectives modify o displayautoupdate true",
        "objectives modify o numberformat fixed \"x\"",
        "players display name #a o \"Ay\"",
        "players display numberformat #a o styled {bold:true}",
    ] {
        run(&mut game, &format!("scoreboard {line}"));
    }
    let data = game.take_scoreboard().unwrap();
    let objective = entry(&data, "Objectives");
    assert_eq!(objective.get("display_auto_update"), Some(&Tag::Byte(1)));
    let fixed = compound(&[("type", word("minecraft:fixed")), ("value", text("x"))]);
    assert_eq!(objective.get("format"), Some(&fixed));
    let written = entry(&data, "PlayerScores");
    assert_eq!(written.get("display"), Some(&text("Ay")));
    let styled = compound(&[("type", word("minecraft:styled")), ("bold", Tag::Byte(1))]);
    assert_eq!(written.get("format"), Some(&styled));

    // What is not a component is not sent.
    let Tag::Compound(mut all) = data else {
        panic!("not a compound");
    };
    let mut broken = entry(&Tag::Compound(all.clone()), "PlayerScores");
    broken.insert("display", Tag::Int(5));
    all.insert("PlayerScores", Tag::List(vec![Tag::Compound(broken)]));
    let (mut read, _) = world(GameType::Creative, &[]);
    assert!(read.load_scoreboard(&Tag::Compound(all)));
    let id = arrive(&mut read, GameType::Creative, 2);
    let joined = sent(&mut read, id);
    let styled = Some((1, Some(compound(&[("bold", Tag::Byte(1))]))));
    assert!(joined.contains(&score("#a", 3, None, styled)), "{joined:?}");
}

/// An objective which no slot shows is changed without a word to the players.
#[test]
fn a_hidden_objective_is_not_sent() {
    let (mut game, id) = scene();
    run(&mut game, "scoreboard objectives add h dummy");
    sent(&mut game, id);
    let line = "scoreboard objectives modify h rendertype hearts";
    assert_eq!(run(&mut game, line).1, Some(0));
    assert_eq!(sent(&mut game, id), []);
}

/// A name set is enough for the file to be written, and the operators hear of it.
#[test]
fn a_name_alone_is_kept_and_told_to_the_operators() {
    let (mut game, id) = scene();
    game.set_command_rules(CommandRules {
        operators: [(2, 4)].into(),
        ..CommandRules::default()
    });
    game.run_console("scoreboard players display name #a o \"Ay\"", true);
    assert!(game.take_scoreboard().is_some());
    let told = game.take_out(id).iter().any(|out| match out {
        Out::Packet(body) => body.windows(15).any(|at| at == b"chat.type.admin"),
        _ => false,
    });
    assert!(told);
}
