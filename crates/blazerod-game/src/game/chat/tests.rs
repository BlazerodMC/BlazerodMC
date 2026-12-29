use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use blazerod_protocol::Encode;
use blazerod_protocol::common::serverbound::ChatVisibility;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::clientbound::{PackedSignature, PlayerChat};

use super::*;
use crate::game::SignedChat;
use crate::game::tests::{game, join};
use crate::game::{CommandRules, Input, Out, signable_argument};

/// `ClientboundPlayerChatPacket` as the vanilla 26.4.1 codec writes it, from a Java program
/// outside the repository: the fourth message of its reader, `hé all` by `p1` of UUID 1, at
/// 1700000000123 with the salt -2.
const VANILLA: &str = "43030000000000000000000000000000000100000768c3a920616c6c0000018bcfe5687bfffffffffffffffe000000010a0a000b636c69636b5f6576656e74080006616374696f6e000f737567676573745f636f6d6d616e64080007636f6d6d616e6400092f74656c6c2070312000080009696e73657274696f6e0002703108000474657874000270310a000b686f7665725f6576656e740800046e616d6500027031080006616374696f6e000b73686f775f656e74697479080002696400106d696e6563726166743a706c617965720b0004757569640000000400000000000000000000000000000001000000";

fn rules(game: &mut Game, operators: &[u128], enforces_secure_profile: bool) {
    game.set_command_rules(CommandRules {
        operators: operators.iter().map(|&uuid| (uuid, 4)).collect(),
        enforces_secure_profile,
        profile_keys_known: Arc::new(true.into()),
        ..CommandRules::default()
    });
}

fn sent(game: &mut Game, id: i32) -> Vec<Vec<u8>> {
    let out = game
        .players
        .get_mut(&id)
        .map(|p| std::mem::take(&mut p.out));
    let body = |out| match out {
        Out::Packet(body) | Out::Signed(body, _) => body.to_vec(),
        Out::Chunk(_) => Vec::new(),
    };
    out.unwrap_or_default().into_iter().map(body).collect()
}

fn said(body: &[u8]) -> PlayerChat<'_> {
    let Ok(Packet::PlayerChat(chat)) = Packet::decode(body) else {
        panic!("not a player message");
    };
    chat
}

fn say(game: &mut Game, id: i32, message: &str) {
    game.input(id, Input::Chat(message.to_owned())).unwrap();
}

fn joined<const N: usize>(game: &mut Game) -> [i32; N] {
    let ids = std::array::from_fn(|i| join(game, i as u128 + 1));
    for id in ids {
        sent(game, id);
    }
    ids
}

/// The key of the only system message `id` was sent.
fn told(game: &mut Game, id: i32, key: &str) {
    let got = sent(game, id);
    let [body] = &got[..] else {
        panic!("{got:?}");
    };
    let Ok(Packet::SystemChat(chat)) = Packet::decode(body) else {
        panic!("not a system message");
    };
    let expected = Text::translatable(key.to_owned()).color(Color::RED);
    assert_eq!(chat.content.0, network_nbt(&expected).unwrap(), "{key}");
}

#[test]
fn a_message_is_that_of_vanilla() {
    let mut game = game();
    let [id] = joined(&mut game);
    for _ in 0..3 {
        say(&mut game, id, "x");
    }
    sent(&mut game, id);
    say(&mut game, id, "hé all");
    let got = sent(&mut game, id);
    let mut chat = said(&got[0]);
    // The server's clock stamps it.
    assert!(chat.timestamp > 1_700_000_000_000);
    (chat.timestamp, chat.salt) = (1_700_000_000_123, -2);
    let mut bytes = Vec::new();
    Packet::PlayerChat(chat).encode(&mut bytes).unwrap();
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, VANILLA);
}

#[test]
fn chat_reaches_who_reads_it_each_counting_their_own() {
    let mut game = game();
    let [first, second, system, hidden] = joined(&mut game);
    let visibility = |game: &mut Game, id, value| {
        game.players.get_mut(&id).unwrap().client.chat_visibility = value;
    };
    say(&mut game, first, "one");
    visibility(&mut game, system, ChatVisibility::System);
    visibility(&mut game, hidden, ChatVisibility::Hidden);
    for id in [first, second, system, hidden] {
        sent(&mut game, id);
    }
    say(&mut game, second, "two");
    // Commands only: they may talk, and do not read.
    say(&mut game, system, "three");
    for (id, index) in [(first, 1), (second, 1)] {
        let got = sent(&mut game, id);
        let read: Vec<_> = got.iter().map(|body| said(body)).collect();
        assert_eq!(read[0].global_index.0, index);
        assert_eq!(read[0].content.0, "two");
        assert_eq!((read[1].global_index.0, read[1].sender.0), (index + 1, 3));
    }
    assert!(sent(&mut game, system).is_empty());
    assert!(sent(&mut game, hidden).is_empty());
    say(&mut game, hidden, "four");
    told(&mut game, hidden, "chat.disabled.options");
    assert!(sent(&mut game, first).is_empty());
}

#[test]
fn enforced_secure_profiles_refuse_what_is_not_signed() {
    let mut game = game();
    rules(&mut game, &[1], true);
    let [op, other] = joined(&mut game);
    say(&mut game, op, "hello");
    told(&mut game, op, "chat.disabled.missingProfileKey");
    assert!(sent(&mut game, other).is_empty());

    let unsigned = Input::ChatCommand("say hi".to_owned());
    game.input(op, unsigned).unwrap();
    told(&mut game, op, "chat.disabled.invalid_command_signature");
    let signed = Input::SignedCommand("say hi".to_owned());
    game.input(op, signed).unwrap();
    told(&mut game, op, "chat.disabled.missingProfileKey");
    for line in ["me waves", "msg @a hi"] {
        let unsigned = Input::ChatCommand(line.to_owned());
        game.input(op, unsigned).unwrap();
        told(&mut game, op, "chat.disabled.invalid_command_signature");
    }
    assert!(sent(&mut game, other).is_empty());
    // The console signs nothing and is not asked to.
    game.run_console("say hi", true);
    assert_eq!(sent(&mut game, other).len(), 1);
}

#[test]
fn too_much_chat_expels_who_is_not_an_operator() {
    let mut game = game();
    rules(&mut game, &[1], false);
    let [op, other] = joined(&mut game);
    for i in 1..=10 {
        say(&mut game, op, "spam");
        say(&mut game, other, "spam");
        let expected: &[(i32, &str)] = match i {
            10 => &[(other, "disconnect.spam")],
            _ => &[],
        };
        assert_eq!(game.take_expelled(), expected, "message {i}");
    }
}

#[test]
fn without_the_keys_of_the_services_nothing_is_enforced() {
    let mut game = game();
    rules(&mut game, &[], true);
    let keys = Arc::new(AtomicBool::new(false));
    game.follow_profile_keys(keys.clone());
    let id = join(&mut game, 1);
    sent(&mut game, id);
    let say = |game: &mut Game| {
        game.input(id, Input::Chat("hi".to_owned())).unwrap();
        sent(game, id)
    };
    let chat = |packets: Vec<Vec<u8>>| packets.iter().any(|body| body[0] == 0x43);
    assert!(chat(say(&mut game)));
    keys.store(true, Ordering::Release);
    assert!(!chat(say(&mut game)));
}

/// `Decoder.unsigned` gives a signed command a message of the player; a command without
/// signatures, and the console, one of the server.
#[test]
fn say_is_a_player_message_only_from_a_signed_command() {
    let mut game = game();
    rules(&mut game, &[1], false);
    let [op] = joined(&mut game);
    say(&mut game, op, "first");
    sent(&mut game, op);
    let signed = Input::SignedCommand("say hi".to_owned());
    game.input(op, signed).unwrap();
    let got = sent(&mut game, op);
    let [body] = &got[..] else {
        panic!("{got:?}");
    };
    let message = said(body);
    let kind = CHAT_TYPE.registry.id("minecraft:say_command").unwrap();
    assert_eq!(message.chat_type.0, i32::from(kind) + 1);
    let fields = (message.sender.0, message.index.0, message.global_index.0);
    assert_eq!((fields, &*message.content.0), ((1, 0, 1), "hi"));

    let disguised = |packets: Vec<Vec<u8>>| {
        let [body] = &packets[..] else {
            panic!("{packets:?}");
        };
        assert!(matches!(Packet::decode(body), Ok(Packet::DisguisedChat(_))));
    };
    let unsigned = Input::ChatCommand("say hi".to_owned());
    game.input(op, unsigned).unwrap();
    disguised(sent(&mut game, op));
    game.run_console("say hi", true);
    disguised(sent(&mut game, op));
}

#[test]
fn a_signed_msg_is_a_message_of_its_sender_to_each_target() {
    let mut game = game();
    let [first, second] = joined(&mut game);
    let name = game.players[&second].name.clone();
    let signed = Input::SignedCommand(format!("msg {name} hi"));
    game.input(first, signed).unwrap();
    for (id, kind, target) in [
        (first, "minecraft:msg_command_outgoing", Some(&name)),
        (second, "minecraft:msg_command_incoming", None),
    ] {
        let got = sent(&mut game, id);
        let [body] = &got[..] else {
            panic!("{got:?}");
        };
        let message = said(body);
        let kind = CHAT_TYPE.registry.id(kind).unwrap();
        assert_eq!(message.chat_type.0, i32::from(kind) + 1);
        assert_eq!((message.sender.0, &*message.content.0), (1, "hi"));
        let shown = message.target_name.map(|shown| shown.0.to_vec());
        let named = |name: &String| {
            let needle = name.as_bytes();
            shown
                .as_ref()
                .is_some_and(|bytes| bytes.windows(needle.len()).any(|w| w == needle))
        };
        assert_eq!(target.map(named), target.map(|_| true));
        assert_eq!(shown.is_some(), target.is_some());
    }
}

/// `SignableCommand.of`: what a client signs of each command.
#[test]
fn the_message_of_a_command_is_what_is_signed() {
    for (line, expected) in [
        ("say a b", Some(("message", "a b"))),
        ("msg @a a b", Some(("message", "a b"))),
        ("tell p2 a b", Some(("message", "a b"))),
        ("w p2 a b", Some(("message", "a b"))),
        ("me a b", Some(("action", "a b"))),
        ("list", None),
        ("msg p2", None),
    ] {
        let found = signable_argument(line);
        let found = found.as_ref().map(|(name, text)| (*name, text.as_str()));
        assert_eq!(found, expected, "{line}");
    }
}

#[test]
fn commands_and_chat_are_counted_apart() {
    let mut game = game();
    let [id] = joined(&mut game);
    // 180 each, against 200.
    for _ in 0..9 {
        say(&mut game, id, "x");
        let command = Input::ChatCommand("list".to_owned());
        game.input(id, command).unwrap();
    }
    assert!(game.take_expelled().is_empty());
}

#[test]
fn the_chat_count_goes_down_with_the_ticks() {
    let mut game = game();
    let [id] = joined(&mut game);
    let nine = |game: &mut Game| (0..9).for_each(|_| say(game, id, "x"));
    nine(&mut game);
    (0..180).for_each(|_| game.judge_players());
    nine(&mut game);
    assert!(game.take_expelled().is_empty());
}

/// What was verified goes to each reader as it came, under its own count, and is what
/// the reader may acknowledge; what was refused is told to its sender alone.
#[test]
fn a_verified_message_keeps_its_signature_and_a_refused_one_goes_nowhere() {
    let mut game = game();
    rules(&mut game, &[1], true);
    let [op, other] = joined(&mut game);
    let chat = Box::new(SignedChat {
        signature: Box::new([3; 256]),
        index: 4,
        timestamp: 5,
        salt: 6,
        last_seen: vec![[7; 256]],
        expired: false,
    });
    let verified = [
        Input::VerifiedChat("hi".to_owned(), chat.clone()),
        Input::VerifiedCommand("say hi".to_owned(), chat),
    ];
    for input in verified {
        game.input(op, input).unwrap();
        for id in [op, other] {
            let out = std::mem::take(&mut game.players.get_mut(&id).unwrap().out);
            let [Out::Signed(body, signature)] = &out[..] else {
                panic!("{out:?}");
            };
            assert_eq!(**signature, [3; 256]);
            let message = said(body);
            let fields = (message.index.0, message.timestamp, message.salt);
            assert_eq!((fields, message.signature), ((4, 5, 6), Some([3; 256])));
            let full = |s: &PackedSignature| match s {
                PackedSignature::Full(signature) => **signature,
                PackedSignature::Cached(id) => panic!("the tick sends no id: {id}"),
            };
            let seen: Vec<_> = message.last_seen.0.iter().map(full).collect();
            assert_eq!(seen, [[7; 256]]);
        }
    }

    sent(&mut game, op);
    let refused = [
        Input::RefusedChat("chat.disabled.chain_broken"),
        Input::RefusedCommand("chat.disabled.chain_broken"),
    ];
    for input in refused {
        game.input(op, input).unwrap();
        assert_eq!(sent(&mut game, op).len(), 1);
        assert!(sent(&mut game, other).is_empty());
    }
}

#[test]
fn refused_commands_count_as_commands() {
    let mut game = game();
    let [id] = joined(&mut game);
    for _ in 0..10 {
        let input = Input::RefusedCommand("chat.disabled.chain_broken");
        game.input(id, input).unwrap();
    }
    assert_eq!(game.take_expelled(), [(id, "disconnect.spam")]);
}
