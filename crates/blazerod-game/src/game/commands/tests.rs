use blazerod_data::{CommandArgumentType, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::commands::{Argument, EntityFlags, Node, NodeKind, Suggestions};
use blazerod_protocol::common::serverbound::ChatVisibility;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_text::english_message;
use blazerod_world::save::{Difficulty, GameType, hyphenated};

use super::*;
use crate::command::{ArgumentType, Offer, Tree, Value};
use crate::game::Input;
use crate::game::movement::tests::world;
use crate::game::tests::{game, join};
use crate::inventory::{Slot, Stack};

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
    assert_eq!(
        run(&mut game, "help").lines,
        [
            "System chat: /defaultgamemode <gamemode>",
            "System chat: /difficulty [peaceful|easy|normal|hard]",
            "System chat: /effect (clear|give)",
            "System chat: /me <action>",
            "System chat: /gamemode <gamemode> [<target>]",
            "System chat: /gamerule (advance_time|minecraft:advance_time|advance_weather|minecraft:advance_weather|block_drops|minecraft:block_drops|drowning_damage|minecraft:drowning_damage|fall_damage|minecraft:fall_damage|fire_damage|minecraft:fire_damage|fire_spread_radius_around_player|minecraft:fire_spread_radius_around_player|freeze_damage|minecraft:freeze_damage|lava_source_conversion|minecraft:lava_source_conversion|max_snow_accumulation_height|minecraft:max_snow_accumulation_height|natural_health_regeneration|minecraft:natural_health_regeneration|player_movement_check|minecraft:player_movement_check|players_sleeping_percentage|minecraft:players_sleeping_percentage|pvp|minecraft:pvp|random_tick_speed|minecraft:random_tick_speed|spread_vines|minecraft:spread_vines|water_source_conversion|minecraft:water_source_conversion)",
            "System chat: /give <targets> <item> [<count>]",
            "System chat: /help [<command>]",
            "System chat: /kick <targets> [<reason>]",
            "System chat: /kill [<targets>]",
            "System chat: /list [uuids]",
            "System chat: /msg <targets> <message>",
            "System chat: /tell -> msg",
            "System chat: /w -> msg",
            "System chat: /say <message>",
            "System chat: /seed",
            "System chat: /time (set|add|pause|resume|rate|query|of)",
            "System chat: /weather (clear|rain|thunder)",
            "System chat: /worldborder (add|set|center|damage|get|warning)",
            "System chat: /ban-ip <target> [<reason>]",
            "System chat: /banlist [ips|players]",
            "System chat: /ban <targets> [<reason>]",
            "System chat: /deop <targets>",
            "System chat: /op <targets>",
            "System chat: /pardon <targets>",
            "System chat: /pardon-ip <target>",
            "System chat: /save-all [flush]",
            "System chat: /save-off",
            "System chat: /save-on",
            "System chat: /setidletimeout <minutes>",
            "System chat: /stop",
            "System chat: /whitelist (on|off|list|add|remove|reload)",
        ]
    );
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
            ["me", "help", "list", "msg", "tell", "w", "uuids"]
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
    pub const ENTRY: [(u8, &str, &str); 4] = [
        (
            0,
            "110c0006010203040506010107026d650501080468656c70050109046c69737401010a036d73670900040474656c6c0900040177060006616374696f6e21060007636f6d6d616e6414050005757569647302010b07746172676574730c020600076d6573736167652100",
            "230000000118",
        ),
        (
            2,
            "11aa0100120102030405060708090a0b0c0d0e0f1011122101130f64656661756c7467616d656d6f64652504141516170a646966666963756c7479210218190665666665637401011a026d6521011b0867616d656d6f646521221c1d1e1f202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d0867616d6572756c6521013e046769766505013f0468656c70250140046b696c6c050141046c697374010142036d736709000b0474656c6c09000b0177210143037361792500047365656421074445464748494a0474696d6521034b4c4d077765617468657221064e4f505152530b776f726c64626f7264657206000867616d656d6f646513050008706561636566756c050004656173790500066e6f726d616c0500046861726405015405636c6561720101550467697665060006616374696f6e210601560867616d656d6f6465130501570c616476616e63655f74696d65050158166d696e6563726166743a616476616e63655f74696d650501590f616476616e63655f7765617468657205015a196d696e6563726166743a616476616e63655f7765617468657205015b0b626c6f636b5f64726f707305015c156d696e6563726166743a626c6f636b5f64726f707305015d0f64726f776e696e675f64616d61676505015e196d696e6563726166743a64726f776e696e675f64616d61676505015f0b66616c6c5f64616d616765050160156d696e6563726166743a66616c6c5f64616d6167650501610b666972655f64616d616765050162156d696e6563726166743a666972655f64616d61676505016320666972655f7370726561645f7261646975735f61726f756e645f706c617965720501642a6d696e6563726166743a666972655f7370726561645f7261646975735f61726f756e645f706c617965720501650d667265657a655f64616d616765050166176d696e6563726166743a667265657a655f64616d616765050167166c6176615f736f757263655f636f6e76657273696f6e050168206d696e6563726166743a6c6176615f736f757263655f636f6e76657273696f6e0501691c6d61785f736e6f775f616363756d756c6174696f6e5f68656967687405016a266d696e6563726166743a6d61785f736e6f775f616363756d756c6174696f6e5f68656967687405016b1b6e61747572616c5f6865616c74685f726567656e65726174696f6e05016c256d696e6563726166743a6e61747572616c5f6865616c74685f726567656e65726174696f6e05016d15706c617965725f6d6f76656d656e745f636865636b05016e1f6d696e6563726166743a706c617965725f6d6f76656d656e745f636865636b05016f1b706c61796572735f736c656570696e675f70657263656e74616765050170256d696e6563726166743a706c61796572735f736c656570696e675f70657263656e74616765050171037076700501720d6d696e6563726166743a7076700501731172616e646f6d5f7469636b5f73706565640501741b6d696e6563726166743a72616e646f6d5f7469636b5f73706565640501750c7370726561645f76696e6573050176166d696e6563726166743a7370726561645f76696e65730501771777617465725f736f757263655f636f6e76657273696f6e050178216d696e6563726166743a77617465725f736f757263655f636f6e76657273696f6e02017907746172676574730c02060007636f6d6d616e6414060007746172676574730c00050005757569647302017a07746172676574730c020600076d6573736167652101027b7c0373657401017d036164640500057061757365050006726573756d6501017e047261746501037f8001810105717565727901018201026f660501830105636c65617205018401047261696e05018501077468756e64657201018601036164640101870103736574010188010663656e746572010289018a010664616d61676505000367657401028b018c01077761726e696e6706018d0107746172676574730c0002018e0107746172676574730c000600067461726765740c0206000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75651801ffffffff06000576616c75651801ffffffff06000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75651803000000000000000806000576616c75651803000000000000000806000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c756518010000000006000576616c756518010000000006000576616c75650406000576616c75650406000576616c756518010000000006000576616c756518010000000006000576616c75650406000576616c75650406000576616c75650406000576616c75650406018f01046974656d1c0600076d6573736167652106000474696d653a010000000016000a74696d656d61726b65722c0006000474696d653a00060004726174650f033727c5ac447a000005000474696d65160190010874696d656c696e652b126d696e6563726166743a74696d656c696e650005000867616d6574696d65020691019201930194019501960105636c6f636b2b156d696e6563726166743a776f726c645f636c6f636b0600086475726174696f6e3a01000000010600086475726174696f6e3a01000000010600086475726174696f6e3a0100000001060197010864697374616e63650b03c18c9c3700000000418c9c3700000000060198010864697374616e63650b03c18c9c3700000000418c9c3700000000060003706f733c010101990106616d6f756e7401019a010662756666657201019b010864697374616e636501019c010474696d650600066566666563742d146d696e6563726166743a6d6f625f65666665637406029d019e01066566666563742d146d696e6563726166743a6d6f625f656666656374060005636f756e7418010000000105000a72657065746974696f6e01029f01a001037365740101a101036164640500057061757365050006726573756d650101a20104726174650102a301a40105717565727906000474696d653a010000000006000474696d653a010000000006000e64616d616765506572426c6f636b0f010000000006000864697374616e63650f010000000006000864697374616e636518010000000006000474696d653a01000000000601a501077365636f6e6473180300000001000f42400501a60108696e66696e69746506000474696d653a010000000016000a74696d656d61726b65722c0006000474696d653a00060004726174650f033727c5ac447a000005000474696d651601a7010874696d656c696e652b126d696e6563726166743a74696d656c696e65000601a80109616d706c6966696572180300000000000000ff0601a90109616d706c6966696572180300000000000000ff05000a72657065746974696f6e06000d686964655061727469636c65730406000d686964655061727469636c65730400",
            "23000000011a",
        ),
        (
            3,
            "11c901001c0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c21011d0f64656661756c7467616d656d6f646525041e1f20210a646966666963756c74792102222306656666656374010124026d652101250867616d656d6f64652122262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f40414243444546470867616d6572756c6521014804676976650501490468656c7021014a046b69636b25014b046b696c6c05014c046c69737401014d036d736709000c0474656c6c09000c017721014e037361792500047365656421074f5051525354550474696d65210356575807776561746865722106595a5b5c5d5e0b776f726c64626f7264657221015f0662616e2d6970250260610762616e6c6973742101620362616e2101630464656f70210164026f7021016506706172646f6e21016609706172646f6e2d69702101670e73657469646c6574696d656f7574210668696a6b6c6d0977686974656c69737406000867616d656d6f646513050008706561636566756c050004656173790500066e6f726d616c0500046861726405016e05636c65617201016f0467697665060006616374696f6e210601700867616d656d6f6465130501710c616476616e63655f74696d65050172166d696e6563726166743a616476616e63655f74696d650501730f616476616e63655f77656174686572050174196d696e6563726166743a616476616e63655f776561746865720501750b626c6f636b5f64726f7073050176156d696e6563726166743a626c6f636b5f64726f70730501770f64726f776e696e675f64616d616765050178196d696e6563726166743a64726f776e696e675f64616d6167650501790b66616c6c5f64616d61676505017a156d696e6563726166743a66616c6c5f64616d61676505017b0b666972655f64616d61676505017c156d696e6563726166743a666972655f64616d61676505017d20666972655f7370726561645f7261646975735f61726f756e645f706c6179657205017e2a6d696e6563726166743a666972655f7370726561645f7261646975735f61726f756e645f706c6179657205017f0d667265657a655f64616d61676505018001176d696e6563726166743a667265657a655f64616d61676505018101166c6176615f736f757263655f636f6e76657273696f6e05018201206d696e6563726166743a6c6176615f736f757263655f636f6e76657273696f6e050183011c6d61785f736e6f775f616363756d756c6174696f6e5f68656967687405018401266d696e6563726166743a6d61785f736e6f775f616363756d756c6174696f6e5f686569676874050185011b6e61747572616c5f6865616c74685f726567656e65726174696f6e05018601256d696e6563726166743a6e61747572616c5f6865616c74685f726567656e65726174696f6e0501870115706c617965725f6d6f76656d656e745f636865636b050188011f6d696e6563726166743a706c617965725f6d6f76656d656e745f636865636b050189011b706c61796572735f736c656570696e675f70657263656e7461676505018a01256d696e6563726166743a706c61796572735f736c656570696e675f70657263656e7461676505018b010370767005018c010d6d696e6563726166743a70767005018d011172616e646f6d5f7469636b5f737065656405018e011b6d696e6563726166743a72616e646f6d5f7469636b5f737065656405018f010c7370726561645f76696e657305019001166d696e6563726166743a7370726561645f76696e6573050191011777617465725f736f757263655f636f6e76657273696f6e05019201216d696e6563726166743a77617465725f736f757263655f636f6e76657273696f6e0201930107746172676574730c02060007636f6d6d616e64140601940107746172676574730c02060007746172676574730c0005000575756964730201950107746172676574730c020600076d657373616765210102960197010373657401019801036164640500057061757365050006726573756d6501019901047261746501039a019b019c0105717565727901019d01026f6605019e0105636c65617205019f01047261696e0501a001077468756e6465720101a101036164640101a201037365740101a3010663656e7465720102a401a5010664616d6167650500036765740102a601a701077761726e696e670601a801067461726765743e050003697073050007706c61796572730601a9010774617267657473121600077461726765747312001600077461726765747312001600077461726765747312001600067461726765743e000600076d696e757465731801000000000500026f6e0500036f66660500046c6973740101aa01036164640101ab010672656d6f766505000672656c6f61640601ac0107746172676574730c000201ad0107746172676574730c000600067461726765740c0206000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75651801ffffffff06000576616c75651801ffffffff06000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75651803000000000000000806000576616c75651803000000000000000806000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c756518010000000006000576616c756518010000000006000576616c75650406000576616c75650406000576616c756518010000000006000576616c756518010000000006000576616c75650406000576616c75650406000576616c75650406000576616c7565040601ae01046974656d1c060006726561736f6e210600076d6573736167652106000474696d653a010000000016000a74696d656d61726b65722c0006000474696d653a00060004726174650f033727c5ac447a000005000474696d651601af010874696d656c696e652b126d696e6563726166743a74696d656c696e650005000867616d6574696d650206b001b101b201b301b401b50105636c6f636b2b156d696e6563726166743a776f726c645f636c6f636b0600086475726174696f6e3a01000000010600086475726174696f6e3a01000000010600086475726174696f6e3a01000000010601b6010864697374616e63650b03c18c9c3700000000418c9c37000000000601b7010864697374616e63650b03c18c9c3700000000418c9c3700000000060003706f733c010101b80106616d6f756e740101b901066275666665720101ba010864697374616e63650101bb010474696d65060006726561736f6e21060006726561736f6e211600077461726765747312001600077461726765747312000600066566666563742d146d696e6563726166743a6d6f625f6566666563740602bc01bd01066566666563742d146d696e6563726166743a6d6f625f656666656374060005636f756e7418010000000105000a72657065746974696f6e0102be01bf01037365740101c001036164640500057061757365050006726573756d650101c10104726174650102c201c30105717565727906000474696d653a010000000006000474696d653a010000000006000e64616d616765506572426c6f636b0f010000000006000864697374616e63650f010000000006000864697374616e636518010000000006000474696d653a01000000000601c401077365636f6e6473180300000001000f42400501c50108696e66696e69746506000474696d653a010000000016000a74696d656d61726b65722c0006000474696d653a00060004726174650f033727c5ac447a000005000474696d651601c6010874696d656c696e652b126d696e6563726166743a74696d656c696e65000601c70109616d706c6966696572180300000000000000ff0601c80109616d706c6966696572180300000000000000ff05000a72657065746974696f6e06000d686964655061727469636c65730406000d686964655061727469636c65730400",
            "23000000011b",
        ),
        (
            4,
            "11ce0100200102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f202101210f64656661756c7467616d656d6f64652504222324250a646966666963756c74792102262706656666656374010128026d652101290867616d656d6f646521222a2b2c2d2e2f303132333435363738393a3b3c3d3e3f404142434445464748494a4b0867616d6572756c6521014c046769766505014d0468656c7021014e046b69636b25014f046b696c6c050150046c697374010151036d736709000c0474656c6c09000c017721015203736179250004736565642107535455565758590474696d6521035a5b5c077765617468657221065d5e5f6061620b776f726c64626f726465722101630662616e2d6970250264650762616e6c6973742101660362616e2101670464656f70210168026f7021016906706172646f6e21016a09706172646f6e2d697025016b08736176652d616c6c250008736176652d6f6666250007736176652d6f6e21016c0e73657469646c6574696d656f757425000473746f7021066d6e6f7071720977686974656c69737406000867616d656d6f646513050008706561636566756c050004656173790500066e6f726d616c0500046861726405017305636c6561720101740467697665060006616374696f6e210601750867616d656d6f6465130501760c616476616e63655f74696d65050177166d696e6563726166743a616476616e63655f74696d650501780f616476616e63655f77656174686572050179196d696e6563726166743a616476616e63655f7765617468657205017a0b626c6f636b5f64726f707305017b156d696e6563726166743a626c6f636b5f64726f707305017c0f64726f776e696e675f64616d61676505017d196d696e6563726166743a64726f776e696e675f64616d61676505017e0b66616c6c5f64616d61676505017f156d696e6563726166743a66616c6c5f64616d616765050180010b666972655f64616d61676505018101156d696e6563726166743a666972655f64616d6167650501820120666972655f7370726561645f7261646975735f61726f756e645f706c61796572050183012a6d696e6563726166743a666972655f7370726561645f7261646975735f61726f756e645f706c61796572050184010d667265657a655f64616d61676505018501176d696e6563726166743a667265657a655f64616d61676505018601166c6176615f736f757263655f636f6e76657273696f6e05018701206d696e6563726166743a6c6176615f736f757263655f636f6e76657273696f6e050188011c6d61785f736e6f775f616363756d756c6174696f6e5f68656967687405018901266d696e6563726166743a6d61785f736e6f775f616363756d756c6174696f6e5f68656967687405018a011b6e61747572616c5f6865616c74685f726567656e65726174696f6e05018b01256d696e6563726166743a6e61747572616c5f6865616c74685f726567656e65726174696f6e05018c0115706c617965725f6d6f76656d656e745f636865636b05018d011f6d696e6563726166743a706c617965725f6d6f76656d656e745f636865636b05018e011b706c61796572735f736c656570696e675f70657263656e7461676505018f01256d696e6563726166743a706c61796572735f736c656570696e675f70657263656e746167650501900103707670050191010d6d696e6563726166743a707670050192011172616e646f6d5f7469636b5f7370656564050193011b6d696e6563726166743a72616e646f6d5f7469636b5f7370656564050194010c7370726561645f76696e657305019501166d696e6563726166743a7370726561645f76696e6573050196011777617465725f736f757263655f636f6e76657273696f6e05019701216d696e6563726166743a77617465725f736f757263655f636f6e76657273696f6e0201980107746172676574730c02060007636f6d6d616e64140601990107746172676574730c02060007746172676574730c00050005757569647302019a0107746172676574730c020600076d6573736167652101029b019c010373657401019d01036164640500057061757365050006726573756d6501019e01047261746501039f01a001a1010571756572790101a201026f660501a30105636c6561720501a401047261696e0501a501077468756e6465720101a601036164640101a701037365740101a8010663656e7465720102a901aa010664616d6167650500036765740102ab01ac01077761726e696e670601ad01067461726765743e050003697073050007706c61796572730601ae010774617267657473121600077461726765747312001600077461726765747312001600077461726765747312001600067461726765743e00050005666c7573680600076d696e757465731801000000000500026f6e0500036f66660500046c6973740101af01036164640101b0010672656d6f766505000672656c6f61640601b10107746172676574730c000201b20107746172676574730c000600067461726765740c0206000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75651801ffffffff06000576616c75651801ffffffff06000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c75651803000000000000000806000576616c75651803000000000000000806000576616c75650406000576616c75650406000576616c75650406000576616c75650406000576616c756518010000000006000576616c756518010000000006000576616c75650406000576616c75650406000576616c756518010000000006000576616c756518010000000006000576616c75650406000576616c75650406000576616c75650406000576616c7565040601b301046974656d1c060006726561736f6e210600076d6573736167652106000474696d653a010000000016000a74696d656d61726b65722c0006000474696d653a00060004726174650f033727c5ac447a000005000474696d651601b4010874696d656c696e652b126d696e6563726166743a74696d656c696e650005000867616d6574696d650206b501b601b701b801b901ba0105636c6f636b2b156d696e6563726166743a776f726c645f636c6f636b0600086475726174696f6e3a01000000010600086475726174696f6e3a01000000010600086475726174696f6e3a01000000010601bb010864697374616e63650b03c18c9c3700000000418c9c37000000000601bc010864697374616e63650b03c18c9c3700000000418c9c3700000000060003706f733c010101bd0106616d6f756e740101be01066275666665720101bf010864697374616e63650101c0010474696d65060006726561736f6e21060006726561736f6e211600077461726765747312001600077461726765747312000600066566666563742d146d696e6563726166743a6d6f625f6566666563740602c101c201066566666563742d146d696e6563726166743a6d6f625f656666656374060005636f756e7418010000000105000a72657065746974696f6e0102c301c401037365740101c501036164640500057061757365050006726573756d650101c60104726174650102c701c80105717565727906000474696d653a010000000006000474696d653a010000000006000e64616d616765506572426c6f636b0f010000000006000864697374616e63650f010000000006000864697374616e636518010000000006000474696d653a01000000000601c901077365636f6e6473180300000001000f42400501ca0108696e66696e69746506000474696d653a010000000016000a74696d656d61726b65722c0006000474696d653a00060004726174650f033727c5ac447a000005000474696d651601cb010874696d656c696e652b126d696e6563726166743a74696d656c696e65000601cc0109616d706c6966696572180300000000000000ff0601cd0109616d706c6966696572180300000000000000ff05000a72657065746974696f6e06000d686964655061727469636c65730406000d686964655061727469636c65730400",
            "23000000011c",
        ),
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

/// The tree of vanilla, but for the targets of `ban-ip` and `pardon-ip`, which here can
/// hold an IPv6 address (`docs/ARCHITECTURE.md`).
fn with_our_addresses(tree: &str) -> String {
    let bytes: Vec<u8> = (0..tree.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&tree[at..at + 2], 16).unwrap())
        .collect();
    let Ok(Packet::Commands(mut commands)) = Packet::decode(&bytes) else {
        panic!("not a command tree");
    };
    let targets: Vec<i32> = commands
        .nodes
        .iter()
        .filter(|node| matches!(literal(node).as_deref(), Some("ban-ip" | "pardon-ip")))
        .flat_map(|node| node.children.clone())
        .collect();
    for target in targets {
        let node = &mut commands.nodes[target as usize];
        let NodeKind::Argument { parser, .. } = &mut node.kind else {
            panic!("not an argument");
        };
        *parser = Argument::Plain(CommandArgumentType::GAME_PROFILE);
    }
    bodies(&[encoded(&Clientbound::Commands(commands)).unwrap()]).remove(0)
}

#[test]
fn the_packets_are_those_of_vanilla() {
    for (level, tree, event) in vanilla::ENTRY {
        let mut game = game();
        operators(&mut game, &[(1, level)]);
        let id = join(&mut game, 1);
        let entry = bodies(&sent(&mut game, id));
        let tree = with_our_addresses(tree);
        assert!(entry.contains(&tree), "level {level}");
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
    assert_eq!(
        help.reply.unwrap(),
        "/defaultgamemode <gamemode>/difficulty [peaceful|easy|normal|hard]/effect (clear|give)/me <action>/gamemode <gamemode> [<target>]/gamerule (advance_time|minecraft:advance_time|advance_weather|minecraft:advance_weather|block_drops|minecraft:block_drops|drowning_damage|minecraft:drowning_damage|fall_damage|minecraft:fall_damage|fire_damage|minecraft:fire_damage|fire_spread_radius_around_player|minecraft:fire_spread_radius_around_player|freeze_damage|minecraft:freeze_damage|lava_source_conversion|minecraft:lava_source_conversion|max_snow_accumulation_height|minecraft:max_snow_accumulation_height|natural_health_regeneration|minecraft:natural_health_regeneration|player_movement_check|minecraft:player_movement_check|players_sleeping_percentage|minecraft:players_sleeping_percentage|pvp|minecraft:pvp|random_tick_speed|minecraft:random_tick_speed|spread_vines|minecraft:spread_vines|water_source_conversion|minecraft:water_source_conversion)/give <targets> <item> [<count>]/help [<command>]/kick <targets> [<reason>]/kill [<targets>]/list [uuids]\
         /msg <targets> <message>/tell -> msg/w -> msg/say <message>/seed/time (set|add|pause|resume|rate|query|of)/weather (clear|rain|thunder)/worldborder (add|set|center|damage|get|warning)/ban-ip <target> [<reason>]/banlist [ips|players]/ban <targets> [<reason>]/deop <targets>/op <targets>/pardon <targets>/pardon-ip <target>/save-all [flush]/save-off/save-on/setidletimeout <minutes>/stop/whitelist (on|off|list|add|remove|reload)"
    );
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
        level: 2,
        player: from,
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
    let asked = |node: &Node| {
        matches!(&node.kind, NodeKind::Argument { suggestions, .. }
            if *suggestions == Some(Suggestions::AskServer))
    };
    // `op`, `deop`, `pardon`, `pardon-ip`, `whitelist add` and `whitelist remove`, and the
    // time markers and timelines of `time`, with and without `of`.
    assert_eq!(tree_packet(3).nodes.iter().filter(|n| asked(n)).count(), 10);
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
