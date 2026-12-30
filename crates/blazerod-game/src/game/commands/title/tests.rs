use blazerod_protocol::common::serverbound::ChatVisibility;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use super::*;
use crate::game::commands::CommandRules;
use crate::game::movement::tests::{arrive, world};
use crate::game::{Input, Out};

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

/// The text of a component on the wire.
fn plain(nbt: &[u8]) -> String {
    let reader = &mut &*nbt;
    let tag = blazerod_nbt::read_network(reader, u64::MAX).unwrap();
    Text::from_nbt(&tag.0.unwrap()).0.unwrap().plain()
}

/// What `id` was sent of titles and chat since the last call.
fn sent(game: &mut Game, id: i32) -> Vec<String> {
    let outs = game.take_out(id);
    let packets = outs.iter().filter_map(|out| match out {
        Out::Packet(bytes) => Packet::decode(bytes).ok(),
        _ => None,
    });
    let described = packets.filter_map(|packet| match packet {
        Packet::SetTitleText(p) => Some(format!("title {}", plain(p.text.0))),
        Packet::SetSubtitleText(p) => Some(format!("subtitle {}", plain(p.text.0))),
        Packet::SetActionBarText(p) => Some(format!("actionbar {}", plain(p.text.0))),
        Packet::ClearTitles(p) => Some(format!("clear {}", p.reset_times)),
        Packet::SetTitlesAnimation(p) => {
            Some(format!("times {} {} {}", p.fade_in, p.stay, p.fade_out))
        }
        Packet::SystemChat(p) => Some(format!("chat {}", plain(p.content.0))),
        _ => None,
    });
    described.collect()
}

fn two() -> (Game, i32, i32) {
    let (mut game, id) = world(GameType::Creative, &[]);
    let other = arrive(&mut game, GameType::Creative, 2);
    game.tick();
    game.take_out(id);
    game.take_out(other);
    (game, id, other)
}

#[test]
fn each_part_of_a_title_reaches_its_targets_only() {
    let (mut game, id, other) = two();
    for (line, packet, key) in [
        ("title p1 title \"Hi\"", "title Hi", "show.title"),
        (
            "title p1 subtitle {text:'there'}",
            "subtitle there",
            "show.subtitle",
        ),
        (
            "title p1 actionbar [\"a\",\"b\"]",
            "actionbar ab",
            "show.actionbar",
        ),
        ("title p1 times 1s 40 0", "times 20 40 0", "times"),
        ("title p1 clear", "clear false", "cleared"),
        ("title p1 reset", "clear true", "reset"),
    ] {
        let key = format!("commands.title.{key}.single");
        assert_eq!(run(&mut game, line), said(&key, &["p1"]), "{line}");
        assert_eq!(sent(&mut game, id), [packet], "{line}");
        assert_eq!(sent(&mut game, other), [""; 0], "{line}");
    }
    assert_eq!(
        run(&mut game, "title @a title \"Hi\""),
        said("commands.title.show.title.multiple", &["2"])
    );
    assert_eq!(sent(&mut game, other), ["title Hi"]);
    assert_eq!(
        run(&mut game, "title nobody clear"),
        said("argument.entity.notfound.player", &[])
    );
}

#[test]
fn tellraw_says_nothing_to_who_runs_it() {
    let (mut game, id, other) = two();
    assert_eq!(run(&mut game, "tellraw p2 {text:'psst'}"), [""; 0]);
    assert_eq!(sent(&mut game, other), ["chat psst"]);
    assert_eq!(sent(&mut game, id), [""; 0]);
    assert_eq!(
        run(&mut game, "tellraw nobody 'x'"),
        said("argument.entity.notfound.player", &[])
    );
}

#[test]
fn a_score_is_empty_wherever_it_stands() {
    let score = "{score:{name:'p1',objective:'none'}}";
    let line = format!(
        "tellraw p1 {{text:'<',extra:[{score},{{translate:'%s',with:[{score}]}},'>'],\
         hover_event:{{action:'show_text',value:{score}}}}}"
    );
    let (mut game, id, _) = two();
    run(&mut game, &line);
    assert_eq!(sent(&mut game, id), ["chat <>"]);
    let hover = resolved(&Text::from_json(
        r#"{"text":"","hover_event":{"action":"show_text","value":{"score":{"name":"a","objective":"b"}}}}"#,
    )
    .0
    .unwrap());
    let Some(HoverEvent::ShowText(inside)) = &hover.style().unwrap().hover else {
        panic!("a text to show");
    };
    assert_eq!(inside.content, Content::Literal("".into()));
}

#[test]
fn a_refusal_is_said_in_words_and_nothing_is_silent() {
    let (mut game, id, _) = two();
    let told = run(&mut game, "title p1 title {selector:'@a'}").join(" ");
    assert!(told.contains("'selector' is not supported yet"), "{told}");
    let long = format!("title p1 title '{}'", "a".repeat(65_536));
    let told = run(&mut game, &long).join(" ");
    assert!(told.contains("longer than 65535 bytes"), "{told}");
    assert_eq!(sent(&mut game, id), [""; 0]);
    let fits = format!("title p1 title '{}'", "a".repeat(65_535));
    run(&mut game, &fits);
    assert_eq!(sent(&mut game, id).len(), 1);
}

#[test]
fn no_score_is_left_for_the_client() {
    let score = "{score:{name:'p1',objective:'none'}}";
    for text in [
        format!("{{translate:'%s',with:[{score}]}}"),
        format!("['a',{score}]"),
        format!("{{sprite:'minecraft:a',fallback:{score}}}"),
    ] {
        let units: Vec<u16> = text.encode_utf16().collect();
        let tag = blazerod_nbt::snbt::parse_argument(&units, 0).unwrap().0;
        let read = Text::from_nbt(&tag).0.unwrap();
        assert!(format!("{read:?}").contains("Score"), "{text}");
        let shown = format!("{:?}", resolved(&read));
        assert!(!shown.contains("Score"), "{shown}");
    }
}

#[test]
fn what_cannot_be_read_is_refused_and_nothing_is_sent() {
    let (mut game, id, _) = two();
    let deep = format!("{}{}", "[".repeat(100), "]".repeat(100));
    for text in [
        "",
        "{",
        "5",
        "{selector:'@a'}",
        "{color:'red'}",
        "{text:'a',color:'nocolor'}",
        &deep,
    ] {
        let told = run(&mut game, &format!("title p1 title {text}"));
        assert!(!told.is_empty(), "{text}");
        assert_eq!(sent(&mut game, id), [""; 0], "{text}");
    }
}

#[test]
fn level_2_is_needed_and_the_other_operators_are_told() {
    let (mut game, id, other) = two();
    // By name: a selector itself needs the level.
    for line in ["title p2 clear", "tellraw p2 'x'"] {
        game.input(id, Input::ChatCommand(line.to_owned())).unwrap();
        game.tick();
        let got = sent(&mut game, other);
        assert!(!got.contains(&"clear false".to_owned()), "{got:?}");
        assert!(!got.contains(&"chat x".to_owned()), "{got:?}");
    }
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    game.take_out(id);
    run(&mut game, "title p2 clear");
    game.tick();
    let told = sent(&mut game, id);
    assert!(
        told.iter().any(|line| line.starts_with("chat ")),
        "{told:?}"
    );
}

#[test]
fn a_component_nested_to_the_limit_is_read_and_one_deeper_refused() {
    let (mut game, id, _) = two();
    let nested = |depth: usize| {
        let open = "{translate:'%s %s',with:[".repeat(depth);
        format!("tellraw p1 {open}'x'{}", "]}".repeat(depth))
    };
    run(&mut game, &nested(31));
    assert_eq!(game.take_out(id).len(), 1);
    let told = run(&mut game, &nested(40));
    assert!(!told.is_empty());
    assert_eq!(game.take_out(id).len(), 0);
}

#[test]
fn a_message_to_all_leaves_out_who_hides_the_chat() {
    let (mut game, id, other) = two();
    let hides = game.players.get_mut(&other).unwrap();
    hides.client.chat_visibility = ChatVisibility::Hidden;
    run(&mut game, "tellraw @a 'all'");
    assert_eq!(sent(&mut game, id), ["chat all"]);
    assert_eq!(sent(&mut game, other), [""; 0]);
}
