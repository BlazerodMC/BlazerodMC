use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, CommandArgumentType, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::commands::{Argument, EntityFlags, Node, NodeKind, Suggestions};
use blazerod_protocol::common::serverbound::ChatVisibility;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::clientbound::{LookedAt, PlayerPosition, PlayerRotation};
use blazerod_text::english_message;
use blazerod_world::save::{Difficulty, GameType, hyphenated};
use blazerod_worldgen::random::{RandomSource, XoroshiroRandom};

use super::*;
use crate::command::{ArgumentType, Offer, Tree, Value};
use crate::game::Input;
use crate::game::movement::tests::world;
use crate::game::tests::{game, join};
use crate::inventory::{Slot, Stack};
use crate::mob::Mob;

mod trees;

use crate::advancements::tree::VANILLA;

fn run(game: &mut Game, line: &str) -> ConsoleOutput {
    game.run_console(line, true)
}

fn operators(game: &mut Game, levels: &[(u128, u8)]) {
    game.set_command_rules(CommandRules {
        operators: levels.iter().copied().collect(),
        ..CommandRules::default()
    });
}

fn network(json: &str) -> Vec<u8> {
    let text = Text::from_json(json).0.unwrap();
    let mut bytes = Vec::new();
    blazerod_nbt::write_network(Some(&text.to_nbt()), &mut bytes).unwrap();
    bytes
}

fn quiet(game: &mut Game, uuid: u128, visibility: ChatVisibility) -> i32 {
    let id = join(game, uuid);
    game.players.get_mut(&id).unwrap().client.chat_visibility = visibility;
    id
}

/// What the player `id` has been sent since the last call.
fn sent(game: &mut Game, id: i32) -> Vec<Out> {
    game.players
        .get_mut(&id)
        .map_or_else(Vec::new, |playing| std::mem::take(&mut playing.out))
}

#[test]
fn help_lists_the_commands_and_their_usage() {
    let mut game = game();
    let lines: Vec<String> = trees::help_lines()
        .iter()
        .map(|line| format!("System chat: {line}"))
        .collect();
    let told = run(&mut game, "help").lines;
    let told: Vec<String> = told.iter().map(|line| trees::by_name(line)).collect();
    assert_eq!(told, lines);
    assert_eq!(
        run(&mut game, "/help list").lines,
        ["System chat: /list [uuids]"]
    );
    assert_eq!(
        run(&mut game, "help nothing").lines,
        [format!(
            "System chat: {}",
            english_message("commands.help.failed", &[])
        )]
    );
}

#[test]
fn list_names_the_players() {
    let mut game = game();
    assert_eq!(
        run(&mut game, "list").lines,
        [format!(
            "System chat: {}",
            english_message("commands.list.players", &["0", "20", ""])
        )]
    );
    join(&mut game, 1);
    join(&mut game, 2);
    assert_eq!(
        run(&mut game, "list").lines,
        [format!(
            "System chat: {}",
            english_message("commands.list.players", &["2", "20", "p1, p2"])
        )]
    );
    assert_eq!(
        run(&mut game, "list uuids").lines,
        [format!(
            "System chat: {}",
            english_message(
                "commands.list.players",
                &[
                    "2",
                    "20",
                    "p1 (00000000-0000-0000-0000-000000000001), p2 (00000000-0000-0000-0000-000000000002)"
                ]
            )
        )]
    );
}

#[test]
fn say_and_stop_reach_who_vanilla_sends_them_to() {
    let mut game = game();
    operators(&mut game, &[(1, 4), (3, 4), (4, 4)]);
    let (op, other) = (join(&mut game, 1), join(&mut game, 2));
    // Operators too, who read system messages only, or nothing.
    let system = quiet(&mut game, 3, ChatVisibility::System);
    let hidden = quiet(&mut game, 4, ChatVisibility::Hidden);
    for id in [op, other, system, hidden] {
        sent(&mut game, id);
    }

    let output = run(&mut game, "say hello  @a");
    assert_eq!(output.lines, ["[Not Secure] [Server] hello  @a"]);
    assert!(!output.stop);
    let content = network(r#""hello  @a""#);
    let name = network(r#""Server""#);
    let kind = CHAT_TYPE.registry.id("minecraft:say_command").unwrap();
    for id in [op, other] {
        let told = sent(&mut game, id);
        let [Out::Packet(body)] = &told[..] else {
            panic!("{told:?}");
        };
        let Ok(Packet::DisguisedChat(chat)) = Packet::decode(body) else {
            panic!("not a disguised message");
        };
        assert_eq!(chat.content.0, content);
        assert_eq!(chat.name.0, name);
        assert_eq!(chat.chat_type.0, i32::from(kind) + 1);
        assert!(chat.target_name.is_none());
    }

    assert!(sent(&mut game, system).is_empty());
    assert!(sent(&mut game, hidden).is_empty());

    let output = run(&mut game, "stop");
    assert_eq!(
        output.lines,
        [format!(
            "System chat: {}",
            english_message("commands.stop.stopping", &[])
        )]
    );
    assert!(output.stop);
    // Only the operator hears of it.
    let told = sent(&mut game, op);
    let [Out::Packet(body)] = &told[..] else {
        panic!("{told:?}");
    };
    let Ok(Packet::SystemChat(chat)) = Packet::decode(body) else {
        panic!("not a system message");
    };
    let shown = network(
        r#"{"translate":"chat.type.admin","color":"gray","italic":true,
            "with":["Server",{"translate":"commands.stop.stopping"}]}"#,
    );
    assert_eq!(chat.content.0, shown);
    assert!(sent(&mut game, other).is_empty());
    assert_eq!(sent(&mut game, system).len(), 1);
    assert!(sent(&mut game, hidden).is_empty());

    // `broadcast-console-to-ops=false`.
    assert!(game.run_console("stop", false).stop);
    for id in [op, other, system, hidden] {
        assert!(sent(&mut game, id).is_empty());
    }
}

#[test]
fn the_names_of_list_are_separated_in_gray() {
    let mut game = game();
    join(&mut game, 1);
    join(&mut game, 2);
    let json = game.list_message(false).to_json();
    assert!(json.contains(r#"{"text":", ","color":"gray"}"#), "{json}");
}

#[test]
fn a_selector_is_an_at_sign_and_a_known_type() {
    for message in ["@a", "hi @p!", "@e[x]", "@r@", "@@s", "é@n"] {
        assert!(holds_selector(message), "{message}");
    }
    for message in ["", "@", "a@", "@x", "@A", "me@home"] {
        assert!(!holds_selector(message), "{message}");
    }
}

#[test]
fn a_wrong_command_shows_vanillas_two_lines() {
    let mut game = game();
    let output = run(&mut game, "stop now");
    assert!(!output.stop);
    assert_eq!(
        output.lines,
        [
            format!(
                "System chat: {}",
                english_message("command.unknown.argument", &[])
            ),
            "System chat: stop now<--[HERE]".to_owned(),
        ]
    );
    assert_eq!(
        run(&mut game, &format!("say {}", "a".repeat(257))).lines,
        [format!(
            "System chat: {}",
            english_message("argument.message.too_long", &["257", "256"])
        )]
    );
}

fn command(game: &mut Game, id: i32, line: &str) -> Vec<String> {
    game.input(id, Input::ChatCommand(line.to_owned())).unwrap();
    names(&sent(game, id))
}

/// The names of the packets.
fn names(out: &[Out]) -> Vec<String> {
    let name = |out: &Out| {
        let Out::Packet(body) = out else {
            return "Chunk".to_owned();
        };
        let packet = format!("{:?}", Packet::decode(body).unwrap());
        packet.split('(').next().unwrap_or_default().to_owned()
    };
    out.iter().map(name).collect()
}

/// The permission event and the literals of the tree a player is sent on entry.
fn entry(game: &mut Game, uuid: u128) -> (i8, Vec<String>) {
    let id = join(game, uuid);
    let (mut event, mut literals) = (0, Vec::new());
    for out in sent(game, id) {
        let Out::Packet(body) = out else { continue };
        match Packet::decode(&body) {
            Ok(Packet::EntityEvent(packet)) => event = packet.event,
            Ok(Packet::Commands(tree)) => {
                literals = tree.nodes.iter().filter_map(literal).collect();
            }
            _ => {}
        }
    }
    (event, literals)
}

fn literal(node: &Node) -> Option<String> {
    match &node.kind {
        NodeKind::Literal(name) => Some(name.0.to_string()),
        _ => None,
    }
}

#[test]
fn the_tree_and_the_permission_event_follow_the_operator_level() {
    let mut game = game();
    operators(&mut game, &[(2, 2), (4, 4)]);
    assert_eq!(
        entry(&mut game, 1),
        (
            24,
            [
                "me", "help", "list", "msg", "tell", "w", "random", "trigger", "uuids", "value",
                "roll", "add", "set"
            ]
            .map(String::from)
            .to_vec()
        )
    );
    let (event, literals) = entry(&mut game, 2);
    assert_eq!(event, 26);
    assert!(literals.contains(&"say".into()) && !literals.contains(&"stop".into()));
    let (event, literals) = entry(&mut game, 4);
    assert_eq!(event, 28);
    assert!(literals.contains(&"stop".into()));
}

#[test]
fn a_player_runs_what_their_level_allows() {
    let mut game = game();
    operators(&mut game, &[(1, 4)]);
    let (op, other) = (join(&mut game, 1), join(&mut game, 2));
    sent(&mut game, op);
    sent(&mut game, other);

    // Two red lines, and nothing happens.
    assert_eq!(
        command(&mut game, other, "stop"),
        ["SystemChat", "SystemChat"]
    );
    assert!(!game.take_stop_request());
    assert_eq!(command(&mut game, other, "list"), ["SystemChat"]);

    assert_eq!(command(&mut game, op, "say hi"), ["DisguisedChat"]);
    assert_eq!(names(&sent(&mut game, other)), ["DisguisedChat"]);

    assert_eq!(command(&mut game, op, "stop"), ["SystemChat"]);
    assert!(game.take_stop_request());
    assert!(!game.take_stop_request());
}

#[test]
fn too_many_commands_expel_who_is_not_an_operator() {
    let mut game = game();
    operators(&mut game, &[(1, 4)]);
    let (op, other) = (join(&mut game, 1), join(&mut game, 2));
    // 20 per command against a threshold of 200.
    for i in 1..=10 {
        command(&mut game, op, "list");
        command(&mut game, other, "list");
        let expected: &[(i32, &str)] = match i {
            10 => &[(other, "disconnect.spam")],
            _ => &[],
        };
        assert_eq!(game.take_expelled(), expected, "command {i}");
    }
}

#[test]
fn the_latest_suggestion_request_is_answered_on_the_tick() {
    let mut game = game();
    let id = join(&mut game, 1);
    sent(&mut game, id);
    for (request, line) in [(1, "/l"), (2, "/he")] {
        let command = line.to_owned();
        let request = Input::Suggest {
            id: request,
            command,
        };
        game.input(id, request).unwrap();
    }
    game.answer_suggestions();
    let told = sent(&mut game, id);
    let [Out::Packet(body)] = &told[..] else {
        panic!("{told:?}");
    };
    let Ok(Packet::CommandSuggestions(found)) = Packet::decode(body) else {
        panic!("not suggestions");
    };
    assert_eq!((found.id.0, found.start.0, found.length.0), (2, 1, 2));
    assert_eq!(found.suggestions.0.len(), 1);
    game.answer_suggestions();
    assert!(sent(&mut game, id).is_empty());
}

/// Whole packets written by the vanilla 26.4.1 codecs, `fillUsableCommands` over a Brigadier
/// tree of the same commands, run by a Java program outside the repository.
mod vanilla {
    /// What says the permission level of each player, at each level.
    pub const OP_EVENTS: [(u8, &str); 4] = [
        (0, "230000000118"),
        (2, "23000000011a"),
        (3, "23000000011b"),
        (4, "23000000011c"),
    ];
    /// `say hi` from the console, then from the player `p1` of UUID 1.
    pub const SAY: &str = "2208000268690508000653657276657200";
    /// `me hi` and `msg p1 hi` from the console; `me hi` of `p1`; `msg p2 hi` of `p1`,
    /// as its sender and then `p2` are sent it.
    pub const ME: &str = "2208000268690208000653657276657200";
    pub const PLAYER_ME: &str = "220800026869020a0a000b636c69636b5f6576656e74080006616374696f6e000f737567676573745f636f6d6d616e64080007636f6d6d616e6400092f74656c6c2070312000080009696e73657274696f6e0002703108000474657874000270310a000b686f7665725f6576656e740800046e616d6500027031080006616374696f6e000b73686f775f656e74697479080002696400106d696e6563726166743a706c617965720b0004757569640000000400000000000000000000000000000001000000";
    pub const MSG: &str = "2208000268690308000653657276657200";
    pub const MSG_OUT: &str = "220800026869040a0a000b636c69636b5f6576656e74080006616374696f6e000f737567676573745f636f6d6d616e64080007636f6d6d616e6400092f74656c6c2070312000080009696e73657274696f6e0002703108000474657874000270310a000b686f7665725f6576656e740800046e616d6500027031080006616374696f6e000b73686f775f656e74697479080002696400106d696e6563726166743a706c617965720b00047575696400000004000000000000000000000000000000010000010a0a000b636c69636b5f6576656e74080006616374696f6e000f737567676573745f636f6d6d616e64080007636f6d6d616e6400092f74656c6c2070322000080009696e73657274696f6e0002703208000474657874000270320a000b686f7665725f6576656e740800046e616d6500027032080006616374696f6e000b73686f775f656e74697479080002696400106d696e6563726166743a706c617965720b00047575696400000004000000000000000000000000000000020000";
    pub const MSG_IN: &str = "220800026869030a0a000b636c69636b5f6576656e74080006616374696f6e000f737567676573745f636f6d6d616e64080007636f6d6d616e6400092f74656c6c2070312000080009696e73657274696f6e0002703108000474657874000270310a000b686f7665725f6576656e740800046e616d6500027031080006616374696f6e000b73686f775f656e74697479080002696400106d696e6563726166743a706c617965720b0004757569640000000400000000000000000000000000000001000000";
    pub const PLAYER_SAY: &str = "220800026869050a0a000b636c69636b5f6576656e74080006616374696f6e000f737567676573745f636f6d6d616e64080007636f6d6d616e6400092f74656c6c2070312000080009696e73657274696f6e0002703108000474657874000270310a000b686f7665725f6576656e740800046e616d6500027031080006616374696f6e000b73686f775f656e74697479080002696400106d696e6563726166743a706c617965720b0004757569640000000400000000000000000000000000000001000000";
    /// The answer to the request 2 for `/he`.
    pub const SUGGESTIONS: &str = "10020102010468656c7000";
}

fn bodies(out: &[Out]) -> Vec<String> {
    let hex = |out: &Out| match out {
        Out::Packet(body) | Out::Signed(body, _) => {
            body.iter().map(|b| format!("{b:02x}")).collect()
        }
        Out::Chunk(_) => String::new(),
    };
    out.iter().map(hex).collect()
}

#[test]
fn the_packets_are_those_of_vanilla() {
    for (level, event) in vanilla::OP_EVENTS {
        let mut game = game();
        operators(&mut game, &[(1, level)]);
        let id = join(&mut game, 1);
        let entry = bodies(&sent(&mut game, id));
        assert!(entry.iter().any(|body| body == event), "level {level}");
    }

    let mut game = game();
    operators(&mut game, &[(1, 4)]);
    let id = join(&mut game, 1);
    sent(&mut game, id);
    run(&mut game, "say hi");
    assert_eq!(bodies(&sent(&mut game, id)), [vanilla::SAY]);
    game.input(id, Input::ChatCommand("say hi".to_owned()))
        .unwrap();
    assert_eq!(bodies(&sent(&mut game, id)), [vanilla::PLAYER_SAY]);
    let command = "/he".to_owned();
    game.input(id, Input::Suggest { id: 2, command }).unwrap();
    game.answer_suggestions();
    assert_eq!(bodies(&sent(&mut game, id)), [vanilla::SUGGESTIONS]);
}

#[test]
fn me_and_msg_send_what_vanilla_sends() {
    let mut game = game();
    let (first, second) = (join(&mut game, 1), join(&mut game, 2));
    for id in [first, second] {
        sent(&mut game, id);
    }
    let typed = |game: &mut Game, line: &str| {
        game.input(first, Input::ChatCommand(line.to_owned()))
            .unwrap();
    };
    assert_eq!(run(&mut game, "me hi").lines, ["[Not Secure] * Server hi"]);
    assert_eq!(bodies(&sent(&mut game, second)), [vanilla::ME]);
    assert_eq!(bodies(&sent(&mut game, first)), [vanilla::ME]);
    typed(&mut game, "me hi");
    assert_eq!(bodies(&sent(&mut game, second)), [vanilla::PLAYER_ME]);
    sent(&mut game, first);

    let name = game.players[&first].name.clone();
    let whispered = run(&mut game, &format!("msg {name} hi")).lines;
    assert_eq!(
        whispered,
        [format!(
            "System chat: {}",
            english_message("commands.message.display.outgoing", &[&name, "hi"])
        )]
    );
    assert_eq!(bodies(&sent(&mut game, first)), [vanilla::MSG]);
    assert!(sent(&mut game, second).is_empty());

    // The aliases go where `msg` goes.
    let other = game.players[&second].name.clone();
    for alias in ["msg", "tell", "w"] {
        typed(&mut game, &format!("{alias} {other} hi"));
        assert_eq!(
            bodies(&sent(&mut game, first)),
            [vanilla::MSG_OUT],
            "{alias}"
        );
        assert_eq!(
            bodies(&sent(&mut game, second)),
            [vanilla::MSG_IN],
            "{alias}"
        );
    }
    // Each target in turn, the sender too when it is one.
    // A selector needs level 2.
    typed(&mut game, "msg @a hi");
    assert_eq!(names(&sent(&mut game, first)), ["SystemChat", "SystemChat"]);
    operators(&mut game, &[(1, 2)]);
    typed(&mut game, "msg @a hi");
    assert_eq!(sent(&mut game, first).len(), 3);
    assert_eq!(sent(&mut game, second).len(), 1);
    // One who hides the chat is sent none of it.
    game.players
        .get_mut(&second)
        .unwrap()
        .client
        .chat_visibility = ChatVisibility::Hidden;
    typed(&mut game, &format!("msg {other} hi"));
    assert_eq!(bodies(&sent(&mut game, first)), [vanilla::MSG_OUT]);
    assert!(sent(&mut game, second).is_empty());

    assert_eq!(
        run(&mut game, "msg Nobody hi").lines,
        [format!(
            "System chat: {}",
            english_message("argument.entity.notfound.player", &[])
        )]
    );
}

fn stones() -> Stack {
    Stack::new(
        Item::from_name("minecraft:stone").unwrap(),
        3,
        Compound::new(),
    )
}

#[test]
fn kill_without_targets_kills_the_sender_even_in_creative() {
    let mut game = game();
    operators(&mut game, &[(1, 2)]);
    let (first, second) = (join(&mut game, 1), join(&mut game, 2));
    let name = game.players[&first].name.clone();
    game.input(first, Input::Loaded).unwrap();
    for id in [first, second] {
        sent(&mut game, id);
    }
    assert_eq!(game.players[&first].player.game_mode, GameType::Creative);
    game.input(first, Input::ChatCommand("kill".to_owned()))
        .unwrap();
    assert!(game.players[&first].player.health <= 0.0);
    assert!(game.players[&second].player.health > 0.0);
    let said = |out: &[Out], key: &str| {
        let holds = |out: &Out| match out {
            Out::Packet(body) => body.windows(key.len()).any(|w| w == key.as_bytes()),
            _ => false,
        };
        out.iter().any(holds)
    };
    let got = sent(&mut game, first);
    assert!(said(&got, "death.attack.genericKill"));
    assert!(said(&got, "commands.kill.success.single"));
    assert!(said(&sent(&mut game, second), "death.attack.genericKill"));

    // One already dead is named again, and does not die twice.
    let line = format!("kill {name}");
    assert_eq!(
        run(&mut game, &line).lines,
        [format!("System chat: Killed {name}")]
    );
    assert!(!said(&sent(&mut game, second), "death.attack.genericKill"));
}

#[test]
fn kill_takes_players_and_items() {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.input(id, Input::Loaded).unwrap();
    let [x, y, z] = game.players[&id].player.position;
    let first = game.spawn_item([x + 1.0, y, z + 1.0], stones());
    let second = game.spawn_item([x + 30.0, y, z], stones());
    sent(&mut game, id);
    let left = |game: &Game| -> Vec<i32> { game.items().iter().map(|item| item.id).collect() };

    // What only a player has leaves items out.
    for line in ["kill @e[level=1]", "kill @e[gamemode=spectator]"] {
        assert_eq!(
            run(&mut game, line).lines,
            [format!(
                "System chat: {}",
                english_message("argument.entity.notfound.entity", &[])
            )],
            "{line}"
        );
    }
    assert_eq!(
        run(&mut game, "kill @e[type=item,name=Dirt]").lines,
        [format!(
            "System chat: {}",
            english_message("argument.entity.notfound.entity", &[])
        )]
    );
    assert_eq!(left(&game), [first, second]);

    let near = format!("kill @e[name=Stone,x={x},y={y},z={z},distance=..10]");
    assert_eq!(run(&mut game, &near).lines, ["System chat: Killed Stone"]);
    assert_eq!(left(&game), [second]);
    assert_eq!(names(&sent(&mut game, id))[0], "RemoveEntities");

    for _ in 0..2 {
        game.spawn_item([x + 30.0, y, z], stones());
    }
    let compactions = game.entities.store.compactions;

    // `@e` is every living entity: the player and the items left.
    assert_eq!(
        run(&mut game, "kill @e").lines,
        [format!(
            "System chat: {}",
            english_message("commands.kill.success.multiple", &["4"])
        )]
    );
    // The items are forgotten together, not one pass over all of them each.
    assert_eq!(game.entities.store.compactions, compactions + 1);
    assert!(game.players[&id].player.health <= 0.0);
}

#[test]
fn a_uuid_finds_no_removed_body() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.input(id, Input::Loaded).unwrap();
    let (name, uuid) = (game.players[&id].name.clone(), game.players[&id].uuid);
    let line = format!("kill {}", hyphenated(uuid));
    assert_eq!(
        run(&mut game, &line).lines,
        [format!("System chat: Killed {name}")]
    );
    for _ in 0..25 {
        game.tick();
    }
    assert!(game.players[&id].death.buried);
    assert_eq!(
        run(&mut game, &line).lines,
        [format!(
            "System chat: {}",
            english_message("argument.entity.notfound.entity", &[])
        )]
    );
}

#[test]
fn an_item_without_its_name_component_has_no_name() {
    let (mut game, id) = world(GameType::Creative, &[]);
    let [x, y, z] = game.players[&id].player.position;
    let mut components = Compound::new();
    components.insert("!minecraft:item_name", Tag::Compound(Compound::new()));
    let item = Item::from_name("minecraft:stone").unwrap();
    let stack = crate::crafting::stack(item, 1, Some(&Tag::Compound(components)));
    game.spawn_item([x + 1.0, y, z], stack);
    assert_eq!(
        run(&mut game, "kill @e[type=item]").lines,
        ["System chat: Killed "]
    );
}

#[test]
fn kill_needs_level_2_and_an_entity() {
    let mut game = game();
    let id = join(&mut game, 1);
    assert_eq!(
        run(&mut game, "kill").lines,
        [format!(
            "System chat: {}",
            english_message("permissions.requires.entity", &[])
        )]
    );
    assert_eq!(
        run(&mut game, "kill @e[type=item]").lines,
        [format!(
            "System chat: {}",
            english_message("argument.entity.notfound.entity", &[])
        )]
    );
    sent(&mut game, id);
    game.input(id, Input::ChatCommand("kill".to_owned()))
        .unwrap();
    assert!(game.players[&id].player.health > 0.0);
}

#[test]
fn a_respawned_player_is_listed_last() {
    let (mut game, first) = world(GameType::Survival, &[]);
    let (second, third) = (join(&mut game, 2), join(&mut game, 3));
    for id in [first, second, third] {
        game.input(id, Input::Loaded).unwrap();
    }
    let [a, b, c] = [first, second, third].map(|id| game.players[&id].name.clone());
    run(&mut game, &format!("kill {a}"));
    game.input(first, Input::ClientCommand(0)).unwrap();
    for _ in 0..3 {
        game.tick();
    }
    assert!(game.players[&first].player.health > 0.0);

    assert_eq!(
        run(&mut game, "list").lines,
        [format!(
            "System chat: {}",
            english_message(
                "commands.list.players",
                &["3", "200", &format!("{b}, {c}, {a}")]
            )
        )]
    );
    assert_eq!(find(&mut game, None, "@a"), [second, third, first]);
    // What the query answers.
    let names: Vec<_> = game.players().map(|(_, name, _)| name.to_owned()).collect();
    assert_eq!(names, [b.clone(), c.clone(), a.clone()]);
    for line in [
        "@a[limit=1]",
        "@a[sort=arbitrary,limit=1]",
        "@e[type=player,limit=1]",
    ] {
        assert_eq!(find(&mut game, None, line), [second], "{line}");
    }

    // One who joins is told of them in this order.
    let newcomer = join(&mut game, 4);
    let order = sent(&mut game, newcomer)
        .iter()
        .find_map(|out| {
            let Out::Packet(body) = out else {
                return None;
            };
            let at = |name: &str| body.windows(name.len()).position(|w| w == name.as_bytes());
            Some([at(&b)?, at(&c)?, at(&a)?])
        })
        .unwrap();
    assert!(order.is_sorted(), "{order:?}");
}

fn held(game: &Game, id: i32) -> Vec<(&'static str, i32)> {
    let slots = game.players[&id].player.inventory().slots;
    slots
        .iter()
        .filter_map(|slot| match slot {
            Slot::Stack(stack) => Some((stack.kind.item.name(), stack.count)),
            _ => None,
        })
        .collect()
}

#[test]
fn give_fills_the_inventory_and_shows_a_copy_for_one_tick() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let name = game.players[&id].name.clone();
    sent(&mut game, id);
    assert_eq!(
        run(&mut game, &format!("give {name} stone 100")).lines,
        [format!(
            "System chat: {}",
            english_message("commands.give.success.single", &["100", "[Stone]", &name])
        )]
    );
    assert_eq!(
        held(&game, id),
        [("minecraft:stone", 64), ("minecraft:stone", 36)]
    );
    let got = names(&sent(&mut game, id));
    assert!(got.contains(&"Sound".to_owned()), "{got:?}");
    let shown: Vec<_> = game.items().iter().map(|i| i.stack.count).collect();
    assert_eq!(shown, [1, 1]);
    assert!(
        game.items()
            .iter()
            .all(|i| i.pickup_delay == 32767 && i.age == 5999)
    );
    game.tick();
    assert_eq!(game.items().len(), 0);
}

#[test]
fn what_does_not_fit_falls_for_its_receiver_alone() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let name = game.players[&id].name.clone();
    // 36 slots of 16.
    let line = format!("give {name} ender_pearl 600");
    run(&mut game, &line);
    assert_eq!(held(&game, id).len(), 36);
    let dropped: Vec<_> = game
        .items()
        .iter()
        .filter(|item| item.pickup_delay == 0)
        .map(|item| (item.stack.count, item.target))
        .collect();
    let uuid = game.players[&id].uuid;
    assert_eq!(dropped, [(16, Some(uuid)), (8, Some(uuid))]);
}

#[test]
fn give_in_creative_drops_nothing() {
    let (mut game, id) = world(GameType::Creative, &[]);
    let name = game.players[&id].name.clone();
    run(&mut game, &format!("give {name} ender_pearl 640"));
    assert_eq!(held(&game, id).len(), 36);
    assert!(game.items().iter().all(|item| item.pickup_delay == 32767));
}

#[test]
fn give_refuses_what_it_cannot_give() {
    let mut game = game();
    let id = join(&mut game, 1);
    let name = game.players[&id].name.clone();
    for (line, said) in [
        (
            format!("give {name} stone 6401"),
            english_message("commands.give.failed.toomanyitems", &["6400", "[Stone]"]),
        ),
        (
            "give nobody stone".to_owned(),
            english_message("argument.entity.notfound.player", &[]),
        ),
    ] {
        assert_eq!(
            run(&mut game, &line).lines,
            [format!("System chat: {said}")]
        );
    }
    // `createItemStack` refuses before the count is looked at.
    let line = format!("give {name} stick[max_damage=1] 6401");
    let said = english_message(
        "arguments.item.malformed",
        &["Item cannot be both damageable and stackable"],
    );
    assert_eq!(
        run(&mut game, &line).lines,
        [format!("System chat: {said}")]
    );
    assert_eq!(held(&game, id), []);
}

#[test]
fn a_given_value_stays_on_the_stack() {
    let mut game = game();
    let id = join(&mut game, 1);
    let name = game.players[&id].name.clone();
    // Equal values stack together, and apart from the plain item; a default value does not
    // make another stack.
    for item in [
        "stick[damage=1]",
        "stick[damage=1b]",
        "stick",
        "stick[repair_cost=0]",
    ] {
        run(&mut game, &format!("give {name} {item}"));
    }
    assert_eq!(
        held(&game, id),
        [("minecraft:stick", 2), ("minecraft:stick", 2)]
    );
    // The maximum of the count is that of the stack given.
    let lines = run(
        &mut game,
        &format!("give {name} stick[max_stack_size=2] 201"),
    )
    .lines;
    assert_eq!(
        lines,
        [format!(
            "System chat: {}",
            english_message("commands.give.failed.toomanyitems", &["200", "[Stick]"])
        )]
    );
}

#[test]
fn a_removed_component_is_kept_only_if_the_item_has_it() {
    let mut game = game();
    let id = join(&mut game, 1);
    let name = game.players[&id].name.clone();
    // A stick has no damage: the stack is a plain one.
    run(&mut game, &format!("give {name} stick[!damage]"));
    run(&mut game, &format!("give {name} stick"));
    assert_eq!(held(&game, id), [("minecraft:stick", 2)]);
    sent(&mut game, id);
    assert_eq!(
        run(&mut game, &format!("give {name} potion[!rarity]")).lines,
        [format!(
            "System chat: {}",
            english_message(
                "commands.give.success.single",
                &["1", "[Uncraftable Potion]", &name]
            )
        )]
    );
    assert_eq!(
        run(&mut game, &format!("give {name} potion[!item_name]")).lines,
        [format!(
            "System chat: {}",
            english_message(
                "commands.give.success.single",
                &["1", "[Uncraftable Potion]", &name]
            )
        )]
    );
    // Air is the empty stack, whose maximum is one.
    assert_eq!(
        run(&mut game, &format!("give {name} air 101")).lines,
        [format!(
            "System chat: {}",
            english_message("commands.give.failed.toomanyitems", &["100", "[Air]"])
        )]
    );
    assert_eq!(
        run(&mut game, &format!("give {name} potion[!potion_contents]")).lines,
        [format!(
            "System chat: {}",
            english_message("commands.give.success.single", &["1", "[Potion]", &name])
        )]
    );
}

/// What vanilla's `finishParsing` sends a source for `stop now` at level 4, then for `nope` at
/// level 0, encoded by its 26.4.1 codecs in a Java program outside the repository.
const FAILURES: [(u8, &str, [&str; 2]); 2] = [
    (
        4,
        "stop now",
        [
            "7d0a080005636f6c6f72000372656409000565787472610a000000010800097472616e736c6174650018636f6d6d616e642e756e6b6e6f776e2e617267756d656e74000800047465787400000000",
            "7d0a080005636f6c6f72000372656409000565787472610a000000010a000b636c69636b5f6576656e74080006616374696f6e000f737567676573745f636f6d6d616e64080007636f6d6d616e6400092f73746f70206e6f7700080005636f6c6f7200046772617909000565787472610a00000003080000000573746f702000080005636f6c6f72000372656401000a756e6465726c696e6564010800047465787400036e6f7700080005636f6c6f7200037265640100066974616c6963010800097472616e736c6174650014636f6d6d616e642e636f6e746578742e6865726500080004746578740000000800047465787400000000",
        ],
    ),
    (
        0,
        "nope",
        [
            "7d0a080005636f6c6f72000372656409000565787472610a000000010800097472616e736c6174650017636f6d6d616e642e756e6b6e6f776e2e636f6d6d616e64000800047465787400000000",
            "7d0a080005636f6c6f72000372656409000565787472610a000000010a000b636c69636b5f6576656e74080006616374696f6e000f737567676573745f636f6d6d616e64080007636f6d6d616e6400052f6e6f706500080005636f6c6f7200046772617909000565787472610a00000002080005636f6c6f72000372656401000a756e6465726c696e6564010800047465787400046e6f706500080005636f6c6f7200037265640100066974616c6963010800097472616e736c6174650014636f6d6d616e642e636f6e746578742e6865726500080004746578740000000800047465787400000000",
        ],
    ),
];

#[test]
fn a_player_is_sent_the_two_red_lines_of_vanilla() {
    for (level, line, lines) in FAILURES {
        let mut game = game();
        operators(&mut game, &[(1, level)]);
        let id = join(&mut game, 1);
        sent(&mut game, id);
        game.input(id, Input::ChatCommand(line.to_owned())).unwrap();
        assert_eq!(bodies(&sent(&mut game, id)), lines, "{line}");
    }
}

#[test]
fn a_line_too_long_for_a_component_is_said_not_delivered() {
    let mut game = game();
    let id = join(&mut game, 1);
    sent(&mut game, id);
    // Three bytes a unit: the click command of the context is over 65535.
    let line = "\u{4e00}".repeat(32_767);
    game.input(id, Input::ChatCommand(line)).unwrap();
    let got = sent(&mut game, id);
    assert_eq!(got.len(), 2);
    let Out::Packet(body) = &got[1] else {
        panic!("{got:?}");
    };
    let needle = b"multiplayer.message_not_delivered";
    assert!(body.windows(needle.len()).any(|bytes| bytes == needle));
}

#[test]
fn a_hidden_chat_runs_the_command_and_reads_no_answer() {
    let mut game = game();
    operators(&mut game, &[(1, 4)]);
    let hidden = quiet(&mut game, 1, ChatVisibility::Hidden);
    let other = join(&mut game, 2);
    sent(&mut game, hidden);
    sent(&mut game, other);
    assert!(command(&mut game, hidden, "list").is_empty());
    assert!(command(&mut game, hidden, "nope").is_empty());
    command(&mut game, hidden, "say hi");
    assert_eq!(names(&sent(&mut game, other)), ["DisguisedChat"]);
}

#[test]
fn the_spam_count_goes_down_with_the_ticks() {
    let mut game = game();
    let id = join(&mut game, 1);
    // Nine commands count 180 of the 200.
    let nine = |game: &mut Game| (0..9).for_each(|_| drop(command(game, id, "list")));
    nine(&mut game);
    (0..180).for_each(|_| game.judge_players());
    nine(&mut game);
    assert!(game.take_expelled().is_empty());
}

/// The turning packets among what was sent.
fn turns(sent: &[Out]) -> Vec<Packet<'_>> {
    let decoded = sent.iter().filter_map(|out| match out {
        Out::Packet(body) => Packet::decode(body).ok(),
        _ => None,
    });
    let turning =
        |packet: &Packet| matches!(packet, Packet::PlayerRotation(_) | Packet::PlayerLookAt(_));
    decoded.filter(turning).collect()
}

fn looks(game: &Game, id: i32) -> [f32; 2] {
    let player = &game.players[&id].player;
    [player.yaw, player.pitch]
}

/// A relative angle is from how the sender looks, the console looking south, and the packet
/// carries the change. Yaw comes first, and only the pitch is bounded.
#[test]
fn rotate_turns_a_player_to_the_angles_given() {
    let mut game = game();
    let id = join(&mut game, 1);
    let name = game.players[&id].name.clone();
    let packet = |game: &mut Game, angles: &str| {
        sent(game, id);
        run(game, &format!("rotate {name} {angles}"));
        let out = sent(game, id);
        let [Packet::PlayerRotation(packet)] = &turns(&out)[..] else {
            panic!("{out:?}");
        };
        packet.clone()
    };
    let turned = |y_rot, relative_y, x_rot, relative_x| PlayerRotation {
        y_rot,
        relative_y,
        x_rot,
        relative_x,
    };
    assert_eq!(
        packet(&mut game, "400 100"),
        turned(400.0, false, 100.0, false)
    );
    assert_eq!(looks(&game, id), [400.0, 90.0]);
    // From the console's 0, not from the target's 400 and 90.
    assert_eq!(
        packet(&mut game, "~10 ~-5"),
        turned(-390.0, true, -95.0, true)
    );
    assert_eq!(looks(&game, id), [10.0, -5.0]);
    // Its own sender: the change is what was typed.
    game.players.get_mut(&id).unwrap().player.yaw = 30.0;
    operators(&mut game, &[(1, 2)]);
    game.input(id, Input::ChatCommand("rotate @s ~10 ~".to_owned()))
        .unwrap();
    game.tick();
    assert_eq!(looks(&game, id), [40.0, -5.0]);
}

/// `lookAt` from the feet of the target, at a point or at an anchor of an entity, for a
/// player and for an item.
#[test]
fn rotate_faces_a_point_or_an_entity() {
    let mut game = game();
    let (first, second) = (join(&mut game, 1), join(&mut game, 2));
    for (id, position) in [(first, [0.5, 64.0, 0.5]), (second, [0.5, 64.0, 10.5])] {
        game.players.get_mut(&id).unwrap().player.position = position;
    }
    let name = |game: &Game, id| game.players[&id].name.clone();
    let (one, two) = (name(&game, first), name(&game, second));
    sent(&mut game, first);
    // West of the player, level with its feet.
    let output = run(&mut game, &format!("rotate {one} facing -9.5 64 0.5"));
    let success = english_message("commands.rotate.success", &[&one]);
    assert_eq!(output.lines, [format!("System chat: {success}")]);
    assert_eq!(looks(&game, first), [90.0, 0.0]);
    let out = sent(&mut game, first);
    let [Packet::PlayerLookAt(packet)] = &turns(&out)[..] else {
        panic!("{out:?}");
    };
    let point = |x, y, z| blazerod_protocol::play::Vec3 { x, y, z };
    assert_eq!(packet.position, point(-9.5, 64.0, 0.5));
    assert_eq!((packet.from, &packet.entity), (VarInt(0), &None));
    // The eyes of the other, 1.62 above and 10 ahead.
    run(&mut game, &format!("rotate {one} facing entity {two} eyes"));
    let [yaw, pitch] = looks(&game, first);
    assert!(
        yaw.abs() < 1e-3 && (pitch + 9.203).abs() < 1e-2,
        "{yaw} {pitch}"
    );
    let out = sent(&mut game, first);
    let [Packet::PlayerLookAt(packet)] = &turns(&out)[..] else {
        panic!("{out:?}");
    };
    assert_eq!(
        packet.position,
        point(0.5, 64.0 + f64::from(1.62_f32), 10.5)
    );
    let looked = LookedAt {
        entity_id: VarInt(second),
        anchor: VarInt(1),
    };
    assert_eq!(packet.entity, Some(looked));
    // Local coordinates are from the sender: one block ahead of the console.
    let [x, y, z] = game.rules.spawn.pos.map(f64::from);
    run(&mut game, &format!("rotate {one} facing ^ ^ ^1"));
    let out = sent(&mut game, first);
    let [Packet::PlayerLookAt(packet)] = &turns(&out)[..] else {
        panic!("{out:?}");
    };
    let ahead = packet.position;
    assert!((ahead.x - x).abs() + (ahead.y - y).abs() + (ahead.z - z - 1.0).abs() < 1e-3);
}

/// An item turns too, keeps its pitch when saved, and the selectors read it.
#[test]
fn rotate_turns_an_item() {
    let mut game = game();
    let id = game.spawn_item([0.5, 70.0, 0.5], stones());
    run(&mut game, "rotate @e[type=item,limit=1] 45 30");
    let item = game.items().get(id).unwrap();
    assert_eq!([item.yaw, item.pitch], [45.0, 30.0]);
    let saved = item.save();
    let angles = [Tag::Float(45.0), Tag::Float(30.0)].to_vec();
    assert_eq!(saved.get("Rotation"), Some(&Tag::List(angles)));
    run(&mut game, "rotate @e[x_rotation=30,limit=1] 0 0");
    let item = game.items().get(id).unwrap();
    assert_eq!([item.yaw, item.pitch], [0.0, 0.0]);
}

#[test]
fn rotate_refuses_what_it_cannot_read_or_find() {
    let mut game = game();
    join(&mut game, 1);
    join(&mut game, 2);
    for (line, key, args) in [
        (
            "rotate @e[type=item,limit=1] 0 0",
            "argument.entity.notfound.entity",
            &[][..],
        ),
        ("rotate @e 0 0", "argument.entity.toomany", &[]),
        ("rotate @p 0", "argument.rotation.incomplete", &[]),
        ("rotate @p ^ ^", "argument.pos.mixed", &[]),
        ("rotate @p facing 1 2", "argument.pos3d.incomplete", &[]),
        ("rotate @p facing ^ ^ 1", "argument.pos.mixed", &[]),
        (
            "rotate @p facing entity @p hand",
            "argument.anchor.invalid",
            &["hand"],
        ),
    ] {
        let lines = run(&mut game, line).lines;
        let message = english_message(key, args);
        assert_eq!(lines[0], format!("System chat: {message}"), "{line}");
    }
}

/// Where the player is told to go, among what was sent.
fn moves(sent: &[Out]) -> Vec<PlayerPosition> {
    let decoded = sent.iter().filter_map(|out| match out {
        Out::Packet(body) => Packet::decode(body).ok(),
        _ => None,
    });
    decoded
        .filter_map(|packet| match packet {
            Packet::PlayerPosition(to) => Some(to),
            _ => None,
        })
        .collect()
}

/// `performTeleport`: what is relative is told relative, and keeps its velocity; the client
/// is then sent the chunks there.
#[test]
fn teleport_moves_a_player_and_tells_them_what_is_relative() {
    let mut game = game();
    let id = join(&mut game, 1);
    let name = game.players[&id].name.clone();
    game.players.get_mut(&id).unwrap().player.position = [1.0, 64.0, 2.0];
    let go = |game: &mut Game, command: String| {
        sent(game, id);
        game.players.get_mut(&id).unwrap().body.velocity = [0.5, -1.0, 0.25];
        let lines = run(game, &command).lines;
        let out = sent(game, id);
        let [to] = &moves(&out)[..] else {
            panic!("{command}: {lines:?}");
        };
        let playing = &game.players[&id];
        let at = playing.player.position;
        let looks = [playing.player.yaw, playing.player.pitch];
        (to.clone(), at, looks, playing.body.velocity, lines)
    };

    // A whole x or z is the middle of the block; the rotation is kept.
    game.players.get_mut(&id).unwrap().player.yaw = 40.0;
    let (to, at, looks, velocity, lines) = go(&mut game, format!("teleport {name} 100 70 -100"));
    assert_eq!(at, [100.5, 70.0, -99.5]);
    assert_eq!([to.position.x, to.position.y, to.position.z], at);
    assert_eq!(to.relatives.0, 0b1_1000);
    assert_eq!([to.y_rot, to.x_rot], [0.0, 0.0]);
    assert_eq!(looks, [40.0, 0.0]);
    assert_eq!(velocity, [0.0; 3]);
    let said = english_message(
        "commands.teleport.success.location.single",
        &[&name, "100.500000", "70.000000", "-99.500000"],
    );
    assert_eq!(lines, [format!("System chat: {said}")]);

    // Relative to the sender, here the console at the spawn block: not to the target.
    let spawn = game.rules.spawn.pos.map(f64::from);
    let (to, at, ..) = go(&mut game, format!("tp {name} ~1 ~2 3"));
    assert_eq!(at, [spawn[0] + 1.0, spawn[1] + 2.0, 3.5]);
    assert_eq!(to.relatives.0, 0b0111_1011);
    assert_eq!(
        [to.position.x, to.position.y, to.position.z],
        [spawn[0] + 1.0 - 100.5, spawn[1] + 2.0 - 70.0, 3.5]
    );

    // Local coordinates are all relative: three blocks ahead of the console, to the south.
    let (to, at, _, velocity, _) = go(&mut game, format!("tp {name} ^ ^ ^3"));
    assert_eq!(to.relatives.0, 0b0_1111_1111);
    assert!((at[2] - spawn[2] - 3.0).abs() < 1e-3, "{at:?}");
    assert_eq!(velocity, [0.5, 0.0, 0.25]);

    // Angles: the yaw is wrapped, the pitch bounded.
    let (to, _, looks, ..) = go(&mut game, format!("tp {name} 0 70 0 400 100"));
    assert_eq!(looks, [40.0, 90.0]);
    assert_eq!([to.y_rot, to.x_rot], [40.0, 100.0]);
    assert_eq!(to.relatives.0, 0);

    game.update_view(id);
    game.players.get_mut(&id).unwrap().out.clear();
    run(&mut game, &format!("tp {name} 1000 70 1000"));
    game.update_view(id);
    let out = sent(&mut game, id);
    let centred = out.iter().any(|out| {
        matches!(out, Out::Packet(body) if matches!(Packet::decode(body), Ok(Packet::SetChunkCacheCenter(to)) if to.x.0 == 62))
    });
    assert!(centred, "{out:?}");
}

/// `LocalCoordinates.XYZ.apply` of vanilla 26.4.1 from (10.5, 64, -7.5): the pitch and the
/// yaw, the `^left ^up ^forwards` typed, and where that is.
#[test]
fn local_coordinates_are_those_of_vanilla() {
    for (looks, [left, up, forwards], vanilla) in [
        ([0.0, 0.0], [2.0, 0.0, 0.0], [12.5, 64.0, -7.5]),
        ([0.0, 0.0], [0.0, 3.0, 0.0], [10.5, 67.0, -7.5]),
        ([0.0, 0.0], [1.0, -2.0, 5.0], [11.5, 62.0, -2.5]),
        ([0.0, 90.0], [2.0, 0.0, 0.0], [10.5, 64.0, -5.5]),
        ([0.0, 90.0], [0.0, 3.0, 0.0], [10.5, 67.0, -7.5]),
        ([0.0, 90.0], [1.0, -2.0, 5.0], [5.5, 62.0, -6.5]),
        (
            [-30.0, 45.0],
            [2.0, 0.0, 0.0],
            [11.914213496155536, 64.0, -6.085786503844464],
        ),
        (
            [-30.0, 45.0],
            [0.0, 3.0, 0.0],
            [11.56060141324997, 66.59812408685684, -8.56060141324997],
        ),
        (
            [-30.0, 45.0],
            [1.0, -2.0, 5.0],
            [7.438120522949594, 64.76777884364128, -3.023907026794058],
        ),
        (
            [60.0, -135.0],
            [2.0, 0.0, 0.0],
            [9.085786503844464, 64.0, -8.914213496155536],
        ),
        (
            [60.0, -135.0],
            [0.0, 3.0, 0.0],
            [12.337151169776917, 65.4999169409275, -9.337151169776917],
        ),
        (
            [60.0, -135.0],
            [1.0, -2.0, 5.0],
            [10.33579482748757, 58.669848561286926, -8.750008323643106],
        ),
        ([90.0, 180.0], [2.0, 0.0, 0.0], [8.5, 64.0, -7.5]),
        ([90.0, 180.0], [0.0, 3.0, 0.0], [10.5, 64.0, -10.5]),
        ([90.0, 180.0], [1.0, -2.0, 5.0], [9.5, 59.0, -5.5]),
        (
            [12.5, 1000.0],
            [2.0, 0.0, 0.0],
            [10.847212433789284, 63.99999999509615, -9.469630281812385],
        ),
        (
            [12.5, 1000.0],
            [0.0, 3.0, 0.0],
            [11.139581948518753, 66.92886030673981, -7.387252550572157],
        ),
        (
            [12.5, 1000.0],
            [1.0, -2.0, 5.0],
            [15.05452835558559, 60.96502041571519, -7.712532816174843],
        ),
    ] {
        let asked = crate::command::Vec3::Local([left, up, forwards]);
        let at = asked.place([10.5, 64.0, -7.5], looks);
        assert_eq!(at, vanilla, "{looks:?} ^{left} ^{up} ^{forwards}");
    }
}

/// To an entity, and of entities: an item goes where it is told, into the section there.
#[test]
fn teleport_takes_players_and_items_to_one_another() {
    let mut game = game();
    let (first, second) = (join(&mut game, 1), join(&mut game, 2));
    let item = game.spawn_item([0.5, 70.0, 0.5], stones());
    let playing = game.players.get_mut(&second).unwrap();
    playing.player.position = [40.5, 80.0, -8.5];
    (playing.player.yaw, playing.player.pitch) = (30.0, 10.0);
    let name = playing.name.clone();

    let lines = run(&mut game, &format!("tp @e {name}")).lines;
    let said = english_message("commands.teleport.success.entity.multiple", &["3", &name]);
    assert_eq!(lines, [format!("System chat: {said}")]);
    for id in [first, second] {
        let player = &game.players[&id].player;
        assert_eq!(player.position, [40.5, 80.0, -8.5]);
        assert_eq!([player.yaw, player.pitch], [30.0, 10.0]);
    }
    let moved = game.items().get(item).unwrap();
    assert_eq!(moved.body.position, [40.5, 80.0, -8.5]);
    assert_eq!([moved.yaw, moved.pitch], [30.0, 10.0]);
    assert!(moved.body.on_ground);
    let at = game.entities.store.index(item).unwrap();
    assert_eq!(game.entities.store.in_chunk([2, -1]), [at]);
    assert!(game.entities.store.in_chunk([0, 0]).is_empty());

    run(
        &mut game,
        "tp @e[type=item,limit=1] 0.5 70 0.5 facing 0.5 70 10.5",
    );
    let moved = game.items().get(item).unwrap();
    assert_eq!([moved.yaw, moved.pitch], [0.0, 0.0]);
    // Alone, the sender goes; facing an entity or a point, as with `rotate`.
    operators(&mut game, &[(1, 2)]);
    sent(&mut game, first);
    let command = "tp @s 0 80 0 facing entity @p eyes".to_owned();
    game.input(first, Input::ChatCommand(command)).unwrap();
    game.tick();
    let out = sent(&mut game, first);
    assert_eq!(moves(&out).len(), 1);
    assert!(
        matches!(&turns(&out)[..], [Packet::PlayerLookAt(_)]),
        "{out:?}"
    );
}

#[test]
fn teleport_refuses_where_nothing_can_be_and_who_is_not_there() {
    let mut game = game();
    let id = join(&mut game, 1);
    let huge = "9".repeat(400);
    for (line, key) in [
        (
            "tp @p 30000000 70 0".to_owned(),
            "commands.teleport.invalidPosition",
        ),
        (
            "tp @p 0 20000000 0".to_owned(),
            "commands.teleport.invalidPosition",
        ),
        (
            "tp @p 0 70 -30000001".to_owned(),
            "commands.teleport.invalidPosition",
        ),
        (
            format!("tp @p {huge} 70 0"),
            "commands.teleport.invalidPosition",
        ),
        // Infinity times zero is not a number.
        (
            format!("tp @p ^ ^ ^{huge}"),
            "commands.teleport.invalidPosition",
        ),
        ("tp 0 70 0".to_owned(), "permissions.requires.entity"),
        ("tp nobody".to_owned(), "permissions.requires.entity"),
        (
            "tp @e[type=item] 0 70 0".to_owned(),
            "argument.entity.notfound.entity",
        ),
        (
            "tp @p @e[type=item,limit=1]".to_owned(),
            "argument.entity.notfound.entity",
        ),
    ] {
        sent(&mut game, id);
        let before = game.players[&id].player.position;
        let lines = run(&mut game, &line).lines;
        let message = english_message(key, &[]);
        assert_eq!(lines, [format!("System chat: {message}")], "{line}");
        assert_eq!(game.players[&id].player.position, before, "{line}");
        assert!(moves(&sent(&mut game, id)).is_empty(), "{line}");
    }
    // A rotation which is not a number leaves the angle.
    run(&mut game, &format!("tp @p 0 70 0 {huge} 5"));
    let player = &game.players[&id].player;
    assert_eq!([player.yaw, player.pitch], [0.0, 5.0]);
}

/// `ServerPlayer.teleportTo`: a sleeper gets up first.
#[test]
fn teleport_wakes_a_sleeper() {
    let (mut game, id) = crate::game::sleeping::tests::asleep(Block::RED_BED);
    run(&mut game, "tp @p 100 70 100");
    let player = &game.players[&id].player;
    assert_eq!(player.sleeping, None);
    assert_eq!(player.position, [100.5, 70.0, 100.5]);
}

/// A search is left to the server; its answer names the biome, where it is as a command to
/// click, and how far.
#[test]
fn locate_leaves_the_search_and_answers_once_it_is_over() {
    let mut game = game();
    let id = join(&mut game, 1);
    let spawn = game.rules.spawn.pos;
    let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();

    let output = run(&mut game, "locate biome plains");
    assert!(output.lines.is_empty(), "{:?}", output.lines);
    let [job] = &game.take_locate_jobs()[..] else {
        panic!("one search");
    };
    let wanted = Wanted::Biomes(vec![plains]);
    assert_eq!((job.origin, &job.wanted), (spawn, &wanted));
    assert_eq!(output.later, Some(job.request));
    let [x, y, z] = spawn;
    let answer = game.located(
        job.request,
        Some(([x + 2, y + 3, z + 6], "minecraft:plains")),
    );
    let coordinates = english_message(
        "chat.coordinates",
        &[
            &(x + 2).to_string(),
            &(y + 3).to_string(),
            &(z + 6).to_string(),
        ],
    );
    let square = english_message("chat.square_brackets", &[&coordinates]);
    let said = english_message(
        "commands.locate.biome.success",
        &["minecraft:plains", &square, "7"],
    );
    assert_eq!(answer.lines, [format!("System chat: {said}")]);
    assert_eq!((answer.later, answer.reply), (output.later, None));
    // Answered once.
    assert!(game.located(job.request, None).lines.is_empty());

    // A tag is named with what was found, and nothing found is said so. RCON gets it back.
    let output = game.run_rcon("locate biome #minecraft:is_ocean", false);
    let job = game.take_locate_jobs().remove(0);
    assert!(
        matches!(&job.wanted, Wanted::Biomes(ids) if ids.len() > 5),
        "{job:?}"
    );
    let answer = game.located(job.request, None);
    let said = english_message("commands.locate.biome.not_found", &["#minecraft:is_ocean"]);
    assert_eq!(answer.reply, Some(said));
    assert_eq!(answer.later, output.later);

    // A player is told, with the command a click writes.
    operators(&mut game, &[(1, 2)]);
    sent(&mut game, id);
    let command = "locate biome #is_ocean".to_owned();
    game.input(id, Input::ChatCommand(command)).unwrap();
    game.tick();
    let job = game.take_locate_jobs().remove(0);
    sent(&mut game, id);
    let answer = game.located(job.request, Some(([10, 63, -20], "minecraft:ocean")));
    assert_eq!((answer.later, answer.lines.len()), (None, 0));
    let out = sent(&mut game, id);
    let name = "#minecraft:is_ocean (minecraft:ocean)";
    let found = out.iter().find_map(|out| match out {
        Out::Packet(body) if matches!(Packet::decode(body), Ok(Packet::SystemChat(_))) => {
            Some(String::from_utf8_lossy(body).into_owned())
        }
        _ => None,
    });
    let found = found.unwrap();
    assert!(
        found.contains(name) && found.contains("/tp @s 10 63 -20"),
        "{found}"
    );
}

/// A structure is told by its column: no height, the distance over the ground, and a `~`
/// where a click writes it.
#[test]
fn locate_of_a_structure_answers_without_a_height() {
    let mut game = game();
    let [x, y, z] = game.rules.spawn.pos;
    run(&mut game, "locate structure #on_treasure_maps");
    let job = game.take_locate_jobs().remove(0);
    let wanted = Wanted::Structures(vec!["minecraft:buried_treasure"]);
    assert_eq!(job.wanted, wanted);
    let found = Some(([x + 3, y + 90, z + 4], "minecraft:buried_treasure"));
    let answer = game.located(job.request, found);
    let coordinates = english_message(
        "chat.coordinates",
        &[&(x + 3).to_string(), "~", &(z + 4).to_string()],
    );
    let square = english_message("chat.square_brackets", &[&coordinates]);
    let name = "#minecraft:on_treasure_maps (minecraft:buried_treasure)";
    let said = english_message("commands.locate.structure.success", &[name, &square, "5"]);
    assert_eq!(answer.lines, [format!("System chat: {said}")]);

    run(&mut game, "locate structure swamp_hut");
    let job = game.take_locate_jobs().remove(0);
    let answer = game.located(job.request, None);
    let said = english_message(
        "commands.locate.structure.not_found",
        &["minecraft:swamp_hut"],
    );
    assert_eq!(answer.lines, [format!("System chat: {said}")]);
    for (line, key, asked) in [
        (
            "nowhere",
            "argument.resource.not_found",
            "minecraft:nowhere",
        ),
        (
            "#nowhere",
            "argument.resource_tag.not_found",
            "minecraft:nowhere",
        ),
    ] {
        let lines = run(&mut game, &format!("locate structure {line}")).lines;
        let said = english_message(key, &[asked, "minecraft:worldgen/structure"]);
        assert!(lines[0].contains(&said), "{lines:?}");
    }
}

/// `/locate poi` asks the loaded chunks on the tick, and leaves the others to the search.
#[test]
fn locate_of_a_point_of_interest_tells_its_column() {
    let [x, _, z] = crate::game::Spawn::default().pos;
    let bell = [x + 3, -60, z + 4];
    let (mut game, id) =
        crate::game::movement::tests::world(GameType::Creative, &[(bell, Block::BELL)]);
    run(&mut game, "locate poi #village");
    let job = game.take_locate_jobs().remove(0);
    let Wanted::Points {
        kinds,
        loaded_closest,
        loaded,
    } = job.wanted
    else {
        panic!("{:?}", job.wanted);
    };
    assert_eq!(kinds.len(), 15);
    assert_eq!(loaded_closest.map(|(at, _)| at), Some(bell));
    assert!(!loaded.is_empty() && loaded.len() < 35 * 35);
    assert!(loaded.iter().all(|&pos| game.chunks.get(pos).is_some()));
    sent(&mut game, id);
    let answer = game.located(job.request, Some((bell, "minecraft:meeting")));
    let coordinates = english_message(
        "chat.coordinates",
        &[&bell[0].to_string(), "~", &bell[2].to_string()],
    );
    let square = english_message("chat.square_brackets", &[&coordinates]);
    let name = "#minecraft:village (minecraft:meeting)";
    let said = english_message("commands.locate.poi.success", &[name, &square, "5"]);
    assert_eq!(answer.lines, [format!("System chat: {said}")]);

    run(&mut game, "locate poi nether_portal");
    let job = game.take_locate_jobs().remove(0);
    let answer = game.located(job.request, None);
    let said = english_message(
        "commands.locate.poi.not_found",
        &["minecraft:nether_portal"],
    );
    assert_eq!(answer.lines, [format!("System chat: {said}")]);
    for (line, key, asked) in [
        (
            "nowhere",
            "argument.resource.not_found",
            "minecraft:nowhere",
        ),
        (
            "#nowhere",
            "argument.resource_tag.not_found",
            "minecraft:nowhere",
        ),
    ] {
        let lines = run(&mut game, &format!("locate poi {line}")).lines;
        let said = english_message(key, &[asked, "minecraft:point_of_interest_type"]);
        assert!(lines[0].contains(&said), "{lines:?}");
    }
}

/// A search which broke is a command which failed, not a biome which is nowhere.
#[test]
fn locate_answers_a_broken_search_as_a_failed_command() {
    let mut game = game();
    let id = join(&mut game, 1);
    let failed = english_message("command.failed", &[]);

    let output = game.run_rcon("locate biome desert", false);
    let job = game.take_locate_jobs().remove(0);
    let answer = game.locate_broke(job.request);
    assert_eq!(answer.reply, Some(failed.clone()));
    assert_eq!(answer.later, output.later);
    assert!(game.locate_broke(job.request).lines.is_empty());

    operators(&mut game, &[(1, 2)]);
    let command = "locate biome desert".to_owned();
    game.input(id, Input::ChatCommand(command)).unwrap();
    game.tick();
    let job = game.take_locate_jobs().remove(0);
    sent(&mut game, id);
    game.locate_broke(job.request);
    let out = sent(&mut game, id);
    assert!(
        out.iter().any(|out| matches!(out, Out::Packet(body)
            if String::from_utf8_lossy(body).contains("command.failed"))),
        "{out:?}"
    );
}

/// A search costs seconds: no more than eight wait.
#[test]
fn locate_bounds_the_searches_which_wait_and_refuses_unknown_biomes() {
    let mut game = game();
    for _ in 0..8 {
        assert!(run(&mut game, "locate biome desert").later.is_some());
    }
    let lines = run(&mut game, "locate biome desert").lines;
    let failed = english_message("command.failed", &[]);
    assert_eq!(lines, [format!("System chat: {failed}")]);
    assert_eq!(game.take_locate_jobs().len(), 8);
    for (line, key, args) in [
        (
            "locate biome nowhere",
            "argument.resource.not_found",
            ["minecraft:nowhere", "minecraft:worldgen/biome"],
        ),
        (
            "locate biome #nowhere",
            "argument.resource_tag.not_found",
            ["minecraft:nowhere", "minecraft:worldgen/biome"],
        ),
    ] {
        let lines = run(&mut game, line).lines;
        let message = english_message(key, &args);
        assert_eq!(lines[0], format!("System chat: {message}"), "{line}");
    }
    assert!(game.take_locate_jobs().is_empty());
}

/// Creatures go and turn as items do, head included, and those who see them are told.
#[test]
fn teleport_and_rotate_move_creatures() {
    let mut game = game();
    let id = join(&mut game, 1);
    game.players.get_mut(&id).unwrap().player.position = [0.5, 70.0, 0.5];
    run(&mut game, "summon cow 2 70 2");
    game.update_view(id);
    let cow = game.mobs().iter().next().unwrap().id;
    let at = |game: &Game| {
        let mob = game.mobs().get(cow).unwrap();
        (mob.body.position, [mob.yaw, mob.head_yaw, mob.pitch])
    };

    run(&mut game, "rotate @e[type=cow,limit=1] 45 30");
    assert_eq!(at(&game).1, [45.0, 45.0, 30.0]);
    run(&mut game, "rotate @e[type=cow,limit=1] facing 2.5 70 12.5");
    assert_eq!(at(&game).1, [0.0, 0.0, 0.0]);

    let lines = run(&mut game, "tp @e[type=cow] 40 80 -8 90 10").lines;
    let said = english_message(
        "commands.teleport.success.location.single",
        &[
            &english_message("entity.minecraft.cow", &[]),
            "40.500000",
            "80.000000",
            "-7.500000",
        ],
    );
    assert_eq!(lines, [format!("System chat: {said}")]);
    assert_eq!(at(&game), ([40.5, 80.0, -7.5], [90.0, 90.0, 10.0]));
    let index = game.entities.store.index(cow).unwrap();
    assert_eq!(game.entities.store.in_chunk([2, -1]), [index]);

    // A creature as destination, and as what is faced.
    run(&mut game, "tp @p @e[type=cow,limit=1]");
    let player = &game.players[&id].player;
    assert_eq!(player.position, [40.5, 80.0, -7.5]);
    assert_eq!(player.yaw, 90.0);
    sent(&mut game, id);
    let name = game.players[&id].name.clone();
    run(
        &mut game,
        &format!("rotate {name} facing entity @e[type=cow,limit=1] eyes"),
    );
    let eyes = game.mobs().get(cow).unwrap().eye_height();
    let out = sent(&mut game, id);
    let [Packet::PlayerLookAt(look)] = &turns(&out)[..] else {
        panic!("{out:?}");
    };
    assert_eq!(look.position.y, 80.0 + eyes);
}

/// What is relative is added to what a creature had, and keeps its velocity across; it
/// lands on the ground, and is named as it is called.
#[test]
fn teleport_of_a_creature_keeps_what_is_relative_and_names_it() {
    let mut game = game();
    join(&mut game, 1);
    run(&mut game, "summon cow 2 70 2 {CustomName:\"Bessie\"}");
    let cow = game.mobs().iter().next().unwrap().id;
    let mob = game.entities.store.get_mut::<Mob>(cow).unwrap();
    (mob.yaw, mob.pitch) = (30.0, 20.0);
    mob.body.velocity = [0.5, -0.25, 0.125];
    mob.body.on_ground = false;

    let lines = run(&mut game, "tp @e[type=cow] ~1 80 ~ ~15 ~-5").lines;
    let mob = game.mobs().get(cow).unwrap();
    // `~` of an angle is from the sender, whose angles are zero, not from the creature.
    assert_eq!([mob.yaw, mob.head_yaw, mob.pitch], [15.0, 15.0, -5.0]);
    // Across, the velocity goes on where the position is relative.
    assert_eq!(mob.body.velocity, [0.5, 0.0, 0.125]);
    assert!(mob.body.on_ground);
    assert!(lines[0].contains("Bessie"), "{lines:?}");

    run(&mut game, "tp @e[type=cow] 4 80 4");
    assert_eq!(game.mobs().get(cow).unwrap().body.velocity, [0.0; 3]);
}

/// The system messages among what was sent.
fn chats(sent: &[Out]) -> Vec<&Out> {
    let chat = |out: &&Out| matches!(out, Out::Packet(body) if matches!(Packet::decode(body), Ok(Packet::SystemChat(_))));
    sent.iter().filter(chat).collect()
}

/// The result of `random value`, from the answer to the console.
fn drawn(game: &mut Game, range: &str) -> String {
    let lines = run(game, &format!("random value {range}")).lines;
    lines.join(";")
}

/// The draws are those of the sequence: from the world seed and its name, `nextInt` of the
/// span, moved to the lower bound.
#[test]
fn a_random_sequence_gives_its_draws_and_starts_again_when_reset() {
    let mut game = game();
    let answer = |value: i32| {
        let message = english_message("commands.random.sample.success", &[&value.to_string()]);
        format!("System chat: {message}")
    };
    let mut model = XoroshiroRandom::sequence(game.world_seed(), Some("minecraft:a"));
    let expected: Vec<_> = (0..3).map(|_| 5 + model.next_int_bounded(96)).collect();
    for &value in &expected {
        assert_eq!(drawn(&mut game, "5..100 a"), answer(value));
    }
    let reset = run(&mut game, "random reset a").lines;
    let message = english_message("commands.random.reset.success", &["minecraft:a"]);
    assert_eq!(reset, [format!("System chat: {message}")]);
    assert_eq!(drawn(&mut game, "5..100 minecraft:a"), answer(expected[0]));
    // A seed of its own, without the world seed nor the name.
    run(&mut game, "random reset a 7 false false");
    let mut model = XoroshiroRandom::sequence(7, None);
    let value = model.next_int_bounded(10);
    assert_eq!(drawn(&mut game, "0..9 a"), answer(value));
    // The defaults of `reset *` hold for the sequences created after it, and it counts
    // those it forgets.
    let all = run(&mut game, "random reset * 3 false").lines;
    let message = english_message("commands.random.reset.all.success", &["1"]);
    assert_eq!(all, [format!("System chat: {message}")]);
    let mut model = XoroshiroRandom::sequence(3, Some("minecraft:b"));
    let value = model.next_int_bounded(10);
    assert_eq!(drawn(&mut game, "0..9 b"), answer(value));
}

/// `reset` alone does not ask for the sequences to be saved; a draw does.
#[test]
fn a_draw_has_the_random_sequences_saved() {
    let mut game = game();
    run(&mut game, "random reset a");
    assert!(game.take_random_sequences().is_none());
    // Refused: the sequence is made, and nothing drawn.
    run(&mut game, "random value 1..1 b");
    assert!(game.take_random_sequences().is_none());
    run(&mut game, "random value 1..2 a");
    let Some(Tag::Compound(data)) = game.take_random_sequences() else {
        panic!("not saved");
    };
    let Some(Tag::Compound(sequences)) = data.get("sequences") else {
        panic!("no sequences");
    };
    let names: Vec<_> = sequences
        .iter()
        .map(|(name, _)| name.to_string_lossy())
        .collect();
    assert_eq!(names, ["minecraft:a", "minecraft:b"]);
    // What `random reset` completes: those there are.
    let offered = game.offered(Offer::Sequences);
    assert_eq!(offered, ["minecraft:a", "minecraft:b"]);
    let parsed = TREE.parse("random reset minecraft:", 0, 2);
    let found = parsed.suggestions_among(23, &[], &|offer| game.offered(offer));
    assert_eq!((found.start, found.values), (13, offered));
}

/// The bounds: one value only and too many are refused, and a missing bound is that of an
/// `int`.
#[test]
fn a_random_range_is_checked() {
    let mut game = game();
    let failure = |key| format!("System chat: {}", english_message(key, &[]));
    for (range, key) in [
        ("3", "commands.random.error.range_too_small"),
        ("3..3", "commands.random.error.range_too_small"),
        ("..0", "commands.random.error.range_too_large"),
        ("0..", "commands.random.error.range_too_large"),
        ("-1..2147483646", "commands.random.error.range_too_large"),
    ] {
        assert_eq!(drawn(&mut game, range), failure(key), "{range}");
    }
    // The widest which is drawn from: 2147483647 values.
    for range in ["0..2147483646", "..-2", "2147483646.."] {
        let line = drawn(&mut game, range);
        assert!(!line.contains(';') && line.contains("Randomized"), "{line}");
    }
    for (range, key) in [
        ("2..1", "argument.range.swapped"),
        ("..", "argument.range.empty"),
        ("a", "argument.range.empty"),
    ] {
        let lines = run(&mut game, &format!("random value {range}")).lines;
        assert_eq!(lines[0], failure(key), "{range}");
    }
    // The second line is cut where the range starts, not where it ends.
    let lines = run(&mut game, "random value 2..1").lines;
    let here = english_message("command.context.here", &[]);
    assert_eq!(lines[1], format!("System chat: ...dom value 2..1{here}"));
    let lines = run(&mut game, "random value 1..2.5").lines;
    let message = english_message("parsing.int.invalid", &["2.5"]);
    assert_eq!(lines[0], format!("System chat: {message}"));
}

/// `roll` is said to everyone and to the log, `value` to who asked, and only operators name
/// a sequence or reset one.
#[test]
fn a_roll_is_told_to_everyone_and_sequences_are_for_operators() {
    let mut game = game();
    let (first, second) = (join(&mut game, 1), join(&mut game, 2));
    for id in [first, second] {
        sent(&mut game, id);
    }
    let typed = |game: &mut Game, line: &str| {
        game.input(first, Input::ChatCommand(line.to_owned()))
            .unwrap();
        game.tick();
    };
    typed(&mut game, "random value 1..2");
    assert_eq!(chats(&sent(&mut game, first)).len(), 1);
    assert!(chats(&sent(&mut game, second)).is_empty());
    typed(&mut game, "random roll 1..2");
    for id in [first, second] {
        assert_eq!(chats(&sent(&mut game, id)).len(), 1);
    }
    let lines = run(&mut game, "random roll 1..2").lines;
    assert_eq!(lines.len(), 1, "{lines:?}");
    sent(&mut game, first);
    for refused in ["random value 1..2 a", "random reset a"] {
        typed(&mut game, refused);
    }
    assert!(game.take_random_sequences().is_none());
    assert_eq!(game.loot.sequences.names().count(), 0);
}

#[test]
fn save_off_and_save_on_are_refused_when_already_so() {
    let mut game = game();
    let id = join(&mut game, 1);
    operators(&mut game, &[(1, 4)]);
    sent(&mut game, id);
    let said = |key| format!("System chat: {}", english_message(key, &[]));
    assert!(game.saves_world());
    for (command, key, saves) in [
        ("save-on", "commands.save.alreadyOn", true),
        ("save-off", "commands.save.disabled", false),
        ("save-off", "commands.save.alreadyOff", false),
        ("save-on", "commands.save.enabled", true),
    ] {
        let lines = run(&mut game, command).lines;
        assert_eq!(lines, [said(key)], "{command}");
        assert_eq!(game.saves_world(), saves, "{command}");
        // What changed something is told to the operators, a refusal is not.
        let heard = sent(&mut game, id).len();
        assert_eq!(heard, usize::from(!key.contains("already")), "{command}");
    }
}

/// `RconConsoleSource`: what a command says goes back, under the name `Rcon`.
#[test]
fn rcon_gets_the_output_and_operators_hear_of_it_when_asked() {
    let mut game = game();
    let (op, other) = (join(&mut game, 1), join(&mut game, 2));
    operators(&mut game, &[(1, 4)]);
    for id in [op, other] {
        sent(&mut game, id);
    }
    // The messages follow each other without a line break.
    let help = game.run_rcon("/help", true);
    let reply = trees::by_name(&help.reply.unwrap());
    assert_eq!(reply, trees::help_lines().concat());
    assert!(help.lines.is_empty());
    assert_eq!(
        game.run_rcon("stop now", true).reply.unwrap(),
        format!(
            "{}stop now<--[HERE]",
            english_message("command.unknown.argument", &[])
        )
    );
    let say = game.run_rcon("say hi", true);
    assert_eq!(say.reply.unwrap(), "");
    assert_eq!(say.lines, ["[Not Secure] [Rcon] hi"]);
    for id in [op, other] {
        sent(&mut game, id);
    }

    let stop = game.run_rcon("stop", true);
    assert!(stop.stop);
    assert_eq!(
        stop.reply.unwrap(),
        english_message("commands.stop.stopping", &[])
    );
    assert_eq!(
        stop.lines,
        [format!(
            "System chat: [Rcon: {}]",
            english_message("commands.stop.stopping", &[])
        )]
    );
    let told = sent(&mut game, op);
    let [Out::Packet(body)] = &told[..] else {
        panic!("{told:?}");
    };
    let Ok(Packet::SystemChat(chat)) = Packet::decode(body) else {
        panic!("not a system message");
    };
    let shown = network(
        r#"{"translate":"chat.type.admin","color":"gray","italic":true,
            "with":["Rcon",{"translate":"commands.stop.stopping"}]}"#,
    );
    assert_eq!(chat.content.0, shown);
    assert!(sent(&mut game, other).is_empty());

    // `broadcast-rcon-to-ops=false`.
    let stop = game.run_rcon("stop", false);
    assert!(stop.stop && stop.lines.is_empty());
    assert_eq!(
        stop.reply.unwrap(),
        english_message("commands.stop.stopping", &[])
    );
    assert!(sent(&mut game, op).is_empty());
}

#[test]
fn gamemode_changes_the_mode_and_says_so() {
    let mut game = game();
    operators(&mut game, &[(1, 2), (2, 2)]);
    let id = quiet(&mut game, 1, ChatVisibility::Full);
    let other = quiet(&mut game, 2, ChatVisibility::Full);
    sent(&mut game, id);
    sent(&mut game, other);
    let command = || Input::ChatCommand("gamemode spectator".to_owned());
    game.input(id, command()).unwrap();
    let mine = names(&sent(&mut game, id));
    assert_eq!(
        mine,
        [
            "PlayerAbilities",
            "PlayerInfoUpdate",
            "GameEvent",
            "PlayerAbilities",
            "SystemChat",
        ]
    );
    let player = &game.players[&id].player;
    assert_eq!(player.game_mode, GameType::Spectator);
    assert_eq!(player.previous_game_mode, Some(GameType::Creative));
    assert!(player.abilities.flying && !player.abilities.may_build);
    // The other operator hears of it.
    assert_eq!(
        names(&sent(&mut game, other)),
        ["PlayerInfoUpdate", "SystemChat"]
    );

    // The same mode again changes and says nothing.
    game.input(id, command()).unwrap();
    assert!(sent(&mut game, id).is_empty());
    game.input(id, Input::ChatCommand("gamemode survival".to_owned()))
        .unwrap();
    assert!(!game.players[&id].player.abilities.flying);
}

/// `isInRangeOfGround`: one who flies less than a block above the ground lands when turned
/// creative, and one a block above or more goes on flying.
#[test]
fn a_creative_flyer_near_the_ground_lands() {
    for (above, flies) in [(0.0, false), (0.99, false), (1.0, true), (3.0, true)] {
        let (mut game, id) = world(GameType::Spectator, &[]);
        let uuid = game.players[&id].uuid;
        operators(&mut game, &[(uuid, 2)]);
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.position[1] = -60.0 + above;
        playing.player.abilities.flying = true;
        game.input(id, Input::ChatCommand("gamemode creative".to_owned()))
            .unwrap();
        let flying = game.players[&id].player.abilities.flying;
        assert_eq!(flying, flies, "{above}");
    }
}

/// Where no chunk is loaded, nothing is there to land on.
#[test]
fn a_creative_flyer_over_nothing_keeps_flying() {
    let mut game = game();
    operators(&mut game, &[(1, 2)]);
    let id = quiet(&mut game, 1, ChatVisibility::Full);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.game_mode = GameType::Spectator;
    playing.player.abilities.flying = true;
    game.input(id, Input::ChatCommand("gamemode creative".to_owned()))
        .unwrap();
    assert!(game.players[&id].player.abilities.flying);
}

#[test]
fn gamemode_needs_a_player_a_known_mode_and_level_2() {
    let mut game = game();
    let id = quiet(&mut game, 1, ChatVisibility::Full);
    assert_eq!(
        run(&mut game, "gamemode creative").lines,
        [format!(
            "System chat: {}",
            english_message("permissions.requires.player", &[])
        )]
    );
    assert_eq!(
        run(&mut game, "gamemode Creative").lines[0],
        format!(
            "System chat: {}",
            english_message("argument.gamemode.invalid", &["Creative"])
        )
    );
    for (line, key, cursor) in [
        ("gamemode foo", "argument.gamemode.invalid", 12),
        ("gamemode !", "argument.gamemode.invalid", 9),
        ("gamemode ", "command.unknown.argument", 8),
    ] {
        let error = TREE.parse(line, 0, 2).stages().unwrap_err();
        assert_eq!(error.cursor(), cursor, "{line}");
        assert!(format!("{:?}", error.message()).contains(key), "{line}");
    }
    let found = TREE.parse("gamemode s", 0, 2).suggestions(10);
    assert_eq!(found.values, ["spectator", "survival"]);
    assert_eq!(found.start, 9);
    let found = TREE.parse("gamemode C", 0, 2).suggestions(10);
    assert_eq!(found.values, ["creative"]);

    sent(&mut game, id);
    game.input(id, Input::ChatCommand("gamemode survival".to_owned()))
        .unwrap();
    assert_eq!(game.players[&id].player.game_mode, GameType::Creative);
}

/// Three players at 0, 10 and 20 blocks east of the first, operators of level 2.
fn line_up(game: &mut Game) -> [i32; 3] {
    operators(game, &[(1, 2), (2, 2), (3, 2)]);
    [1, 2, 3].map(|uuid| {
        let id = quiet(game, uuid, ChatVisibility::Full);
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.position = [(uuid - 1) as f64 * 10.0, -60.0, 0.0];
        playing.player.xp_level = uuid as i32;
        playing.player.yaw = uuid as f32 * 100.0;
        id
    })
}

/// The players a selector names, typed by `from`.
fn find(game: &mut Game, from: Option<i32>, line: &str) -> Vec<i32> {
    let mut tree = Tree::default();
    // `entities`, which takes a UUID where `players` does not.
    let entities = ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: false,
    });
    let argument = tree.argument(Tree::<()>::ROOT, "target", entities);
    tree.executes(argument, ());
    let stages = tree.parse(line, 0, 2).stages().unwrap();
    let Value::Selector(selector) = &stages[0].arguments[0].1 else {
        panic!("{line}");
    };
    let source = Source {
        at: None,
        muted: false,
        level: 2,
        player: from,
        entity: from,
        looking: [0.0; 2],
        anchored: false,
        forked: false,
        stores: Vec::new(),
        dimension: 0,
        name: Text::literal("test"),
        informs_admins: false,
        signed: false,
        chat: None,
    };
    game.find_players(&source, selector)
}

/// What vanilla's `EntitySelector.findPlayers` found: the spawn point, the players, then
/// for each selector who typed it and the places of those it named. Made by a Java program
/// which calls it on players allocated with the fields it reads, without a world. The
/// player marked `buried` is in the player list and no longer in the level.
const FOUND: &str = include_str!("found.tsv");

#[test]
fn selectors_find_the_players_vanilla_finds() {
    let mut game = game();
    let mut ids = Vec::new();
    let mut lines = 0;
    for line in FOUND.lines() {
        let part: Vec<_> = line.split('\t').collect();
        let number = |at: usize| part[at].parse::<f64>().unwrap();
        match part[0] {
            "spawn" => game.rules.spawn.pos = [1, 2, 3].map(|at| number(at) as i32),
            "player" => {
                let id = join(&mut game, ids.len() as u128 + 1);
                let playing = game.players.get_mut(&id).unwrap();
                playing.name = part[1].to_owned();
                playing.player.position = [2, 3, 4].map(number);
                playing.player.yaw = number(5) as f32;
                playing.player.pitch = number(6) as f32;
                playing.player.xp_level = number(7) as i32;
                let modes = [
                    ("survival", GameType::Survival),
                    ("creative", GameType::Creative),
                    ("adventure", GameType::Adventure),
                    ("spectator", GameType::Spectator),
                ];
                let mode = modes.iter().find(|(name, _)| *name == part[8]).unwrap();
                playing.player.game_mode = mode.1;
                playing.player.health = number(9) as f32;
                playing.death.buried = part.get(10) == Some(&"buried");
                ids.push(id);
            }
            _ => {
                let from = usize::try_from(number(1) as i64).ok().map(|at| ids[at]);
                let places = part[3].split(',').filter(|&place| place != "-");
                let expected: Vec<i32> = places
                    .map(|place| ids[place.parse::<usize>().unwrap()])
                    .collect();
                let found = find(&mut game, from, part[2]);
                assert_eq!(found, expected, "{line}");
                lines += 1;
            }
        }
    }
    assert_eq!((ids.len(), lines), (7, 30));
}

/// `ORDER_RANDOM`: every player can come first, and the dead are not `@e`'s.
#[test]
fn a_random_order_is_drawn() {
    let mut game = game();
    let ids = line_up(&mut game);
    let mut first = std::collections::HashSet::new();
    for _ in 0..100 {
        first.extend(find(&mut game, None, "@r"));
        let mut all = find(&mut game, None, "@a[sort=random]");
        all.sort_unstable();
        assert_eq!(all, ids);
    }
    assert_eq!(first.len(), 3);
}

#[test]
fn selectors_name_the_players_vanilla_names() {
    let mut game = game();
    let [first, second, third] = line_up(&mut game);
    let name = game.players[&second].name.clone();
    let mut found = |from: Option<i32>, line: &str| find(&mut game, from, line);
    let all = vec![first, second, third];
    let upper = name.to_uppercase();
    for (line, expected) in [
        ("@a", all.clone()),
        ("@e[type=player]", all.clone()),
        ("@s", vec![second]),
        ("@p", vec![second]),
        ("@n[type=player]", vec![second]),
        (upper.as_str(), vec![second]),
        ("00000000-0000-0000-0000-000000000003", vec![third]),
        ("Nobody", vec![]),
        ("@a[limit=2]", vec![first, second]),
        ("@a[sort=nearest]", vec![second, first, third]),
        ("@a[sort=furthest,limit=1]", vec![first]),
        ("@a[distance=..9]", vec![second]),
        ("@a[distance=10..]", vec![first, third]),
        ("@a[x=20,distance=..1]", vec![third]),
        ("@a[x=-0.5,y=-60,z=-0.5,dx=0,dy=0,dz=0]", vec![first]),
        ("@a[dx=8]", vec![second]),
        ("@a[dx=9]", vec![second, third]),
        ("@a[dx=-9]", vec![second]),
        ("@a[dx=-10]", vec![first, second]),
        ("@a[level=2..]", vec![second, third]),
        ("@a[y_rotation=90..110]", vec![first]),
        ("@a[y_rotation=170..-50]", vec![second, third]),
        ("@a[gamemode=creative]", all.clone()),
        ("@a[gamemode=!creative]", vec![]),
        ("@a[type=player]", all.clone()),
        ("@a[type=!player]", vec![]),
        ("@a[type=pig]", vec![]),
    ] {
        assert_eq!(found(Some(second), line), expected, "{line}");
    }
    let exact = format!("@a[name={name}]");
    assert_eq!(found(Some(second), &exact), [second]);
    let others = format!("@a[name=!{name}]");
    assert_eq!(found(Some(second), &others), [first, third]);
    // The console is nobody, and stands at the spawn point.
    assert!(found(None, "@s").is_empty());
    assert_eq!(found(None, "@p"), [first]);
    for _ in 0..20 {
        assert_eq!(found(None, "@r").len(), 1);
    }
}

#[test]
fn gamemode_changes_the_players_named_and_tells_them() {
    let mut game = game();
    let [first, second, third] = line_up(&mut game);
    for id in [first, second, third] {
        sent(&mut game, id);
    }
    let output = run(&mut game, "gamemode survival @a");
    assert_eq!(output.lines.len(), 3);
    assert!(
        output.lines[0].ends_with("game mode to Survival Mode"),
        "{:?}",
        output.lines
    );
    for id in [first, second, third] {
        assert_eq!(game.players[&id].player.game_mode, GameType::Survival);
    }
    let mut chats = 0;
    sent(&mut game, second);
    game.input(first, Input::ChatCommand("gamemode creative @s".to_owned()))
        .unwrap();
    assert_eq!(game.players[&first].player.game_mode, GameType::Creative);
    for name in names(&sent(&mut game, second)) {
        chats += usize::from(name == "SystemChat");
    }
    // An operator hears of it once, and is not told their own mode changed.
    assert_eq!(chats, 1);
    assert_eq!(
        run(&mut game, "gamemode creative Nobody").lines,
        [format!(
            "System chat: {}",
            english_message("argument.entity.notfound.player", &[])
        )]
    );
    assert_eq!(
        run(&mut game, "gamemode creative @s").lines,
        [format!(
            "System chat: {}",
            english_message("argument.entity.notfound.player", &[])
        )]
    );
}

/// The thread of the commands has 1 MiB on Windows: the deepest values are read, refused,
/// shown, stacked, saved and dropped with three quarters of it, in debug.
#[test]
fn the_deepest_value_fits_the_stack_of_the_command_thread() {
    let thread = std::thread::Builder::new().stack_size(768 * 1024);
    let thread = thread.spawn(|| {
        let mut game = game();
        let id = join(&mut game, 1);
        let name = game.players[&id].name.clone();
        let nested = |depth: usize, inside: &str| {
            format!("{}{inside}{}", "[".repeat(depth), "]".repeat(depth))
        };
        // The compound around the list is one level.
        let deepest = format!("{{a:{}}}", nested(127, ""));
        let item = format!("stick[custom_data={deepest}]");
        // Twice, so that the stacks are compared to be merged.
        for _ in 0..2 {
            run(&mut game, &format!("give {name} {item}"));
        }
        assert_eq!(held(&game, id), [("minecraft:stick", 2)]);
        for item in [
            format!("stick[custom_data='{deepest}']"),
            format!("stick[custom_data={}]", nested(128, "")),
            format!("stick[unbreakable={}]", nested(128, "")),
        ] {
            run(&mut game, &format!("give {name} {item}"));
        }
        let deeper = format!("give {name} stick[custom_data={{a:{}}}]", nested(128, ""));
        let lines = run(&mut game, &deeper).lines;
        assert!(lines[0].contains("Too deeply nested"), "{lines:?}");
        game.tick();
    });
    thread.unwrap().join().unwrap();
}

/// The lists a command names are asked of the server; the names are completed from their
/// start or from what follows a dot, a bar or an underscore.
#[test]
fn the_list_commands_complete_their_names() {
    let offered = |offer| match offer {
        Offer::Ops => vec!["Big_Al".to_owned(), "alex".to_owned(), "bob".to_owned()],
        _ => Vec::new(),
    };
    let complete = |line: &str, level| {
        let parsed = TREE.parse(line, 0, level);
        parsed.suggestions_among(line.len(), &[], &offered).values
    };
    assert_eq!(complete("deop ", 3), ["alex", "Big_Al", "bob"]);
    assert_eq!(complete("deop al", 3), ["alex", "Big_Al"]);
    assert!(complete("deop bob", 3).is_empty());
    assert!(complete("deop ", 2).is_empty());
    assert!(complete("op ", 3).is_empty());
    // A name is any word; a selector names players only.
    let mut game = game();
    assert_eq!(
        run(&mut game, "op @e").lines[0],
        format!(
            "System chat: {}",
            english_message("argument.player.entities", &[])
        )
    );
    assert!(TREE.parse("op !é?", 0, 4).stages().is_ok());
    assert_eq!(asked_by_command(&tree_packet(3).nodes), ASKED);
}

/// How many arguments of each command at the root ask the server for their suggestions, in
/// alphabetical order, as vanilla's tree has them.
const ASKED: &[(&str, usize)] = &[
    // The criteria of `grant` and `revoke`.
    ("advancement", 2),
    ("attribute", 2),
    ("data", 34),
    ("deop", 1),
    ("execute", 18),
    ("op", 1),
    ("pardon", 1),
    ("pardon-ip", 1),
    ("random", 3),
    ("recipe", 2),
    ("scoreboard", 12),
    ("tag", 1),
    ("time", 4),
    ("trigger", 1),
    ("whitelist", 2),
];

/// `ASKED` of a tree: what a redirect leads to is another command's.
fn asked_by_command<'a>(nodes: &'a [Node<'_>]) -> Vec<(&'a str, usize)> {
    let at = |index: i32| &nodes[usize::try_from(index).unwrap()];
    let mut found = Vec::new();
    for &root in &nodes[0].children {
        let mut below = vec![root];
        let mut asked = 0;
        while let Some(index) = below.pop() {
            let node = at(index);
            below.extend(node.children.iter().copied());
            if let NodeKind::Argument { suggestions, .. } = &node.kind {
                asked += usize::from(*suggestions == Some(Suggestions::AskServer));
            }
        }
        if let NodeKind::Literal(name) = &at(root).kind
            && asked > 0
        {
            found.push((name.0.as_ref(), asked));
        }
    }
    found.sort_unstable();
    found
}

/// Every message argument is signed (`SignableCommand.of`).
#[test]
fn the_reason_of_a_kick_or_a_ban_is_signed() {
    for command in ["kick p1", "ban p1", "ban-ip p1"] {
        assert_eq!(signable_argument(command), None, "{command}");
        let with = signable_argument(&format!("{command} go away"));
        assert_eq!(with, Some(("reason", "go away".to_owned())), "{command}");
    }
}

/// `copyOnClickText`, and the levels of the settings commands.
#[test]
fn the_seed_can_be_copied_and_hardcore_stays_hard() {
    let mut game = game();
    operators(&mut game, &[(1, 2)]);
    let id = join(&mut game, 1);
    sent(&mut game, id);
    game.input(id, Input::ChatCommand("seed".to_owned()))
        .unwrap();
    game.tick();
    let shown = network(
        r#"{"translate":"commands.seed.success","with":[{"translate":"chat.square_brackets",
            "with":[{"text":"0","color":"green","insertion":"0",
            "click_event":{"action":"copy_to_clipboard","value":"0"},
            "hover_event":{"action":"show_text","value":{"translate":"chat.copy.click"}}}]}]}"#,
    );
    let chats: Vec<Vec<u8>> = sent(&mut game, id)
        .iter()
        .filter_map(|out| match out {
            Out::Packet(body) => match Packet::decode(body) {
                Ok(Packet::SystemChat(chat)) => Some(chat.content.0.to_vec()),
                _ => None,
            },
            _ => None,
        })
        .collect();
    assert_eq!(chats, [shown]);
    // Levels 3 and 4 are not those of this operator.
    for refused in ["setidletimeout 1", "save-all", "save-off"] {
        game.input(id, Input::ChatCommand(refused.to_owned()))
            .unwrap();
    }
    game.tick();
    assert_eq!(game.rules.player_idle_timeout, 0);
    assert!(game.take_saves_asked().is_empty());

    game.rules.hardcore = true;
    let output = run(&mut game, "difficulty normal");
    assert_eq!(
        output.lines,
        [format!(
            "System chat: {}",
            english_message("commands.difficulty.success", &["Normal"])
        )]
    );
    assert_eq!(game.level_settings().0, Difficulty::Hard);
}

/// An IPv6 address is one argument, from the console and from a player.
#[test]
fn an_address_with_colons_is_read_whole_and_signs_the_reason() {
    for target in ["2001:db8::1", "::ffff:203.0.113.7", "1.2.3.4", "p1"] {
        let line = format!("ban-ip {target} go away");
        let signed = signable_argument(&line);
        assert_eq!(signed, Some(("reason", "go away".to_owned())), "{line}");
    }
}

#[test]
fn a_new_difficulty_reaches_every_player_and_the_other_operators() {
    let mut game = game();
    operators(&mut game, &[(1, 2), (2, 2)]);
    let (first, second) = (join(&mut game, 1), join(&mut game, 2));
    sent(&mut game, first);
    sent(&mut game, second);
    game.input(first, Input::ChatCommand("difficulty hard".to_owned()))
        .unwrap();
    game.tick();
    for id in [first, second] {
        let out = sent(&mut game, id);
        let (mut difficulties, mut chats) = (Vec::new(), Vec::new());
        for out in &out {
            let Out::Packet(body) = out else { continue };
            match Packet::decode(body) {
                Ok(Packet::ChangeDifficulty(packet)) => difficulties.push(packet.difficulty),
                Ok(Packet::SystemChat(chat)) => chats.push(chat.content.0.to_vec()),
                _ => {}
            }
        }
        assert_eq!(difficulties.len(), 1, "{id}");
        let success = r#"{"translate":"commands.difficulty.success",
            "with":[{"translate":"options.difficulty.hard"}]}"#;
        if id == first {
            assert_eq!(chats, [network(success)]);
        } else {
            let [told] = &chats[..] else {
                panic!("not told once");
            };
            assert!(told.windows(15).any(|at| at == b"chat.type.admin"));
        }
    }
}

/// A structure tag may name other tags: their structures are its own.
#[test]
fn a_structure_tag_of_tags_holds_their_structures() {
    let tags = blazerod_data::STRUCTURE_TAGS;
    let (_, held) = tags
        .iter()
        .find(|(name, _)| *name == "minecraft:dolphin_located")
        .unwrap();
    for name in ["minecraft:shipwreck", "minecraft:ocean_ruin_cold"] {
        assert!(held.contains(&name), "{held:?}");
    }
}

/// `suggestAdvancementCriteria`: those of the advancement named before.
#[test]
fn the_criteria_of_the_named_advancement_are_suggested() {
    let complete = |line: &str| {
        let parsed = TREE.parse(line, 0, 2);
        parsed.suggestions(line.len()).values
    };
    let node = VANILLA
        .iter()
        .find(|node| node.requirements.len() > 1)
        .expect("several criteria");
    let line = format!("advancement grant p1 only {} ", node.id);
    let mut all: Vec<String> = node.requirements.iter().flatten().cloned().collect();
    all.sort_by_key(|name| name.to_ascii_lowercase());
    assert_eq!(complete(&line), all);
    assert_eq!(complete(&format!("{line}{}", &all[0][..3]))[0], all[0]);
    assert!(complete("advancement grant p1 only minecraft:no/such ").is_empty());
}
