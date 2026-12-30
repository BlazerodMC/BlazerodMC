//! `/op`, `/deop` and `/whitelist` on players in the world, and their files.

use blazerod_protocol::play::clientbound::SystemChat;
use blazerod_text::english_message;

use blazerod_game::game::access::Access;

use blazerod_world::save::{Difficulty, GameType};

use super::*;

const SETTINGS: &str = "max-players=10\nonline-mode=false\nop-permission-level=3\n\
    enforce-whitelist=true";

fn console(players: &mut Players, line: &str) -> Vec<String> {
    players.run_console(line, true).lines
}

fn said(players: &mut Players, line: &str, expected: &str) {
    let expected = format!("System chat: {expected}");
    assert_eq!(console(players, line), [expected], "{line}");
}

/// What was sent since the last call: the permission level, whether the command tree came
/// with `op`, the system messages and why the player was put out.
fn heard(queue: &mut Queue) -> (Vec<i8>, Vec<bool>, Vec<String>, Option<Text>) {
    let (mut levels, mut trees, mut messages, mut out) = (Vec::new(), Vec::new(), Vec::new(), None);
    while let Some(batch) = queue.try_next() {
        for message in batch {
            let body = match message {
                ToClient::Game(Out::Packet(body)) => body,
                ToClient::Disconnect(text) => {
                    out = Some(text);
                    continue;
                }
                ToClient::Game(_) => continue,
            };
            match Clientbound::decode(&body) {
                Ok(Clientbound::EntityEvent(packet)) if (24..=28).contains(&packet.event) => {
                    levels.push(packet.event - 24);
                }
                Ok(Clientbound::Commands(packet)) => {
                    let op = |node: &blazerod_protocol::commands::Node| {
                        matches!(&node.kind, blazerod_protocol::commands::NodeKind::Literal(name)
                            if name.0 == "op")
                    };
                    trees.push(packet.nodes.iter().any(op));
                }
                Ok(Clientbound::SystemChat(SystemChat { content, .. })) => {
                    let tag = blazerod_nbt::read_network(content.0, u64::MAX)
                        .unwrap()
                        .0
                        .unwrap();
                    messages.push(Text::from_nbt(&tag).0.unwrap().plain());
                }
                _ => {}
            }
        }
    }
    (levels, trees, messages, out)
}

fn step(players: &mut Players) {
    players.receive();
    players.tick();
    players.flush();
}

#[test]
fn op_and_whitelist_change_who_may_do_what_at_once() {
    let dir = test_dir("players-admin");
    std::fs::write(dir.join("server.properties"), "white-list=false\n").unwrap();
    let (world, mut players, requests) = reopen(&dir, SETTINGS);
    let (_first, mut first) = connect(&mut players, &requests, 1);
    let (_second, mut second) = connect(&mut players, &requests, 2);
    settle(&mut players);
    step(&mut players);
    heard(&mut first);
    heard(&mut second);

    said(
        &mut players,
        "op p1",
        &english_message("commands.op.success", &["p1"]),
    );
    step(&mut players);
    let (levels, trees, ..) = heard(&mut first);
    assert_eq!((levels, trees), (vec![3], vec![true]));
    assert_eq!(heard(&mut second).0, Vec::<i8>::new());
    said(
        &mut players,
        "op p1",
        &english_message("commands.op.failed", &[]),
    );
    said(
        &mut players,
        "deop p2",
        &english_message("commands.deop.failed", &[]),
    );
    // An operator of level 3 may, and the others hear of it; who is not one may not.
    let id = players.game.entity_id(2).unwrap();
    let command = |line: &str| Input::ChatCommand(line.to_owned());
    players.game.input(id, command("whitelist on")).unwrap();
    step(&mut players);
    let unknown = heard(&mut second).2;
    assert_eq!(unknown[0], english_message("command.unknown.command", &[]));
    let id = players.game.entity_id(1).unwrap();
    players.game.input(id, command("whitelist add @p")).unwrap();
    step(&mut players);
    assert_eq!(
        heard(&mut first).2,
        [english_message("commands.whitelist.add.success", &["p1"])]
    );

    said(
        &mut players,
        "whitelist on",
        &english_message("commands.whitelist.enabled", &[]),
    );
    step(&mut players);
    // `enforce-whitelist`: who is not listed leaves.
    let not_listed = Text::translatable("multiplayer.disconnect.not_whitelisted");
    assert_eq!(heard(&mut second).3, Some(not_listed.clone()));
    assert_eq!(players.game.len(), 1);
    assert_eq!(
        heard(&mut first).2,
        [
            format!(
                "[Server: {}]",
                english_message("commands.whitelist.enabled", &[])
            ),
            english_message("multiplayer.player.left", &["p2"])
        ]
    );
    said(
        &mut players,
        "whitelist on",
        &english_message("commands.whitelist.alreadyOn", &[]),
    );
    said(
        &mut players,
        "whitelist list",
        &english_message("commands.whitelist.list", &["1", "p1"]),
    );
    said(
        &mut players,
        "whitelist add p1",
        &english_message("commands.whitelist.add.failed", &[]),
    );

    // Offline, a name never seen is that of who then joins with it.
    let alex = crate::network::offline_uuid("Alex").0;
    let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
    assert_eq!(players.game.refusal(alex, ip, 1), Some(not_listed.clone()));
    said(
        &mut players,
        "whitelist add Alex",
        &english_message("commands.whitelist.add.success", &["Alex"]),
    );
    assert_eq!(players.game.refusal(alex, ip, 1), None);
    said(
        &mut players,
        "whitelist remove Alex",
        &english_message("commands.whitelist.remove.success", &["Alex"]),
    );
    assert_eq!(players.game.refusal(alex, ip, 1), Some(not_listed.clone()));
    said(
        &mut players,
        "whitelist remove Alex",
        &english_message("commands.whitelist.remove.failed", &[]),
    );

    said(
        &mut players,
        "deop @a",
        &english_message("commands.deop.success", &["p1"]),
    );
    step(&mut players);
    let (levels, trees, ..) = heard(&mut first);
    assert_eq!((levels, trees), (vec![0], vec![false]));
    assert_eq!(players.game.len(), 1);
    said(
        &mut players,
        "op p1",
        &english_message("commands.op.success", &["p1"]),
    );
    step(&mut players);
    heard(&mut first);
    // `kickUnlistedPlayers` asks the file only: an operator who is not in it leaves too,
    // and may come back.
    said(
        &mut players,
        "whitelist remove p1",
        &english_message("commands.whitelist.remove.success", &["p1"]),
    );
    said(
        &mut players,
        "whitelist list",
        &english_message("commands.whitelist.none", &[]),
    );
    step(&mut players);
    assert_eq!(heard(&mut first).3, Some(not_listed.clone()));
    assert_eq!(players.game.len(), 0);
    assert_eq!(players.game.refusal(1, ip, 0), None);
    said(
        &mut players,
        "op @a",
        &english_message("argument.entity.notfound.player", &[]),
    );
    said(
        &mut players,
        "deop p1",
        &english_message("commands.deop.success", &["p1"]),
    );
    assert_eq!(players.game.refusal(1, ip, 0), Some(not_listed));
    said(
        &mut players,
        "whitelist off",
        &english_message("commands.whitelist.disabled", &[]),
    );
    said(
        &mut players,
        "whitelist off",
        &english_message("commands.whitelist.alreadyOff", &[]),
    );
    said(
        &mut players,
        "whitelist reload",
        &english_message("commands.whitelist.reloaded", &[]),
    );
    said(
        &mut players,
        "op Alex",
        &english_message("commands.op.success", &["Alex"]),
    );

    players.close();
    drop(world);
    // The files say the same to the next start.
    let lists = Lists::load(&dir, &Config::load(&mut Properties::default()).unwrap()).unwrap();
    assert_eq!(lists.operators(), HashMap::from([(alex, 3)]));
    let settings = std::fs::read_to_string(dir.join("server.properties")).unwrap();
    assert!(settings.contains("white-list=false"), "{settings}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn kick_and_bans_put_players_out_and_keep_them_out() {
    let dir = test_dir("players-bans");
    let (world, mut players, requests) = reopen(&dir, SETTINGS);
    let (_first, mut first) = connect(&mut players, &requests, 1);
    let (_second, mut second) = connect(&mut players, &requests, 2);
    let (_third, mut third) = connect(&mut players, &requests, 3);
    settle(&mut players);
    step(&mut players);
    heard(&mut first);
    heard(&mut third);

    said(
        &mut players,
        "kick p3 too loud",
        &english_message("commands.kick.success", &["p3", "too loud"]),
    );
    // At once, as vanilla's `disconnect`.
    assert_eq!(players.game.len(), 2);
    let out = heard(&mut third).3;
    assert_eq!(out, Some(Text::literal("too loud")));
    said(
        &mut players,
        "kick p3",
        &english_message("argument.entity.notfound.player", &[]),
    );
    let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
    assert_eq!(players.game.refusal(3, ip, 2), None);

    said(
        &mut players,
        "ban p1 bad manners",
        &english_message("commands.ban.success", &["p1", "bad manners"]),
    );
    let told = Text::translatable("multiplayer.disconnect.banned");
    assert_eq!(heard(&mut first).3, Some(told));
    said(
        &mut players,
        "ban p1",
        &english_message("commands.ban.failed", &[]),
    );
    let refusal = players.game.refusal(1, ip, 1).map(|text| text.plain());
    let expected = english_message("multiplayer.disconnect.banned.reason", &["bad manners"]);
    assert_eq!(refusal, Some(expected));
    assert_eq!(
        console(&mut players, "banlist"),
        [
            format!(
                "System chat: {}",
                english_message("commands.banlist.list", &["1"])
            ),
            format!(
                "System chat: {}",
                english_message("commands.banlist.entry", &["p1", "Server", "bad manners"])
            )
        ]
    );
    said(
        &mut players,
        "banlist ips",
        &english_message("commands.banlist.none", &[]),
    );
    said(
        &mut players,
        "pardon p1",
        &english_message("commands.pardon.success", &["p1"]),
    );
    said(
        &mut players,
        "pardon p1",
        &english_message("commands.pardon.failed", &[]),
    );
    assert_eq!(players.game.refusal(1, ip, 1), None);

    said(
        &mut players,
        "ban-ip nobody",
        &english_message("commands.banip.invalid", &[]),
    );
    let lines = console(&mut players, "ban-ip P2");
    assert_eq!(
        lines[..2],
        [
            format!(
                "System chat: {}",
                english_message(
                    "commands.banip.success",
                    &[
                        "127.0.0.1",
                        &english_message("multiplayer.disconnect.banned.reason.default", &[])
                    ]
                )
            ),
            format!(
                "System chat: {}",
                english_message("commands.banip.info", &["1", "p2"])
            )
        ]
    );
    let told = Text::translatable("multiplayer.disconnect.ip_banned");
    assert_eq!(heard(&mut second).3, Some(told));
    assert_eq!(players.game.len(), 0);
    said(
        &mut players,
        "ban-ip 127.0.0.1",
        &english_message("commands.banip.failed", &[]),
    );
    assert!(players.game.refusal(1, ip, 0).is_some());
    said(
        &mut players,
        "pardon-ip here",
        &english_message("commands.pardonip.invalid", &[]),
    );
    said(
        &mut players,
        "pardon-ip 127.0.0.1",
        &english_message("commands.pardonip.success", &["127.0.0.1"]),
    );
    said(
        &mut players,
        "pardon-ip 127.0.0.1",
        &english_message("commands.pardonip.failed", &[]),
    );
    assert_eq!(players.game.refusal(1, ip, 0), None);
    said(
        &mut players,
        "ban p2",
        &english_message(
            "commands.ban.success",
            &[
                "p2",
                &english_message("multiplayer.disconnect.banned.reason.default", &[]),
            ],
        ),
    );

    players.close();
    drop(world);
    let lists = Lists::load(&dir, &Config::load(&mut Properties::default()).unwrap()).unwrap();
    assert!(lists.banned(2) && !lists.banned(1) && !lists.ip_banned("127.0.0.1"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn server_settings_apply_at_once_and_save_all_writes_them() {
    let dir = test_dir("players-server");
    std::fs::write(dir.join("server.properties"), "white-list=false\n").unwrap();
    let settings = format!("{SETTINGS}\nforce-gamemode=true\ndifficulty=easy");
    let (world, mut players, requests) = reopen(&dir, &settings);
    let (_first, mut first) = connect(&mut players, &requests, 1);
    settle(&mut players);
    step(&mut players);
    heard(&mut first);
    let modes = |players: &mut Players| -> Vec<GameType> {
        let saved = players.game.save_players();
        saved.map(|(_, _, player)| player.game_mode).collect()
    };
    assert_eq!(modes(&mut players), [GameType::Survival]);

    said(
        &mut players,
        "difficulty",
        &english_message("commands.difficulty.query", &["Easy"]),
    );
    said(
        &mut players,
        "difficulty hard",
        &english_message("commands.difficulty.success", &["Hard"]),
    );
    said(
        &mut players,
        "difficulty hard",
        &english_message("commands.difficulty.failure", &["Hard"]),
    );
    said(
        &mut players,
        "defaultgamemode creative",
        &english_message(
            "commands.defaultgamemode.success",
            &[&english_message("gameMode.creative", &[])],
        ),
    );
    // `force-gamemode`: who plays, then who was already read when the mode changed.
    assert_eq!(modes(&mut players), [GameType::Creative]);
    let (_second, _queue) = connect(&mut players, &requests, 2);
    // Its file is read, it is not placed yet.
    players.storage.wait();
    said(
        &mut players,
        "defaultgamemode adventure",
        &english_message(
            "commands.defaultgamemode.success",
            &[&english_message("gameMode.adventure", &[])],
        ),
    );
    settle(&mut players);
    assert_eq!(modes(&mut players), [GameType::Adventure; 2]);
    said(
        &mut players,
        "defaultgamemode creative",
        &english_message(
            "commands.defaultgamemode.success",
            &[&english_message("gameMode.creative", &[])],
        ),
    );

    said(
        &mut players,
        "setidletimeout 7",
        &english_message("commands.setidletimeout.success", &["7"]),
    );
    assert_eq!(players.game.rules.player_idle_timeout, 7);
    said(
        &mut players,
        "setidletimeout 0",
        &english_message("commands.setidletimeout.success.disabled", &[]),
    );
    said(
        &mut players,
        "setidletimeout 9",
        &english_message("commands.setidletimeout.success", &["9"]),
    );
    let seed = console(&mut players, "seed");
    assert_eq!(seed, [format!("System chat: Seed: [{}]", world.seed)]);

    assert!(!saved(&world.dir, 1));
    assert_eq!(
        console(&mut players, "save-all flush"),
        [
            format!(
                "System chat: {}",
                english_message("commands.save.saving", &[])
            ),
            format!(
                "System chat: {}",
                english_message("commands.save.success", &[])
            )
        ]
    );
    // On the disk when the command returns.
    assert!(saved(&world.dir, 1));
    let level = world.dir.load_level().unwrap().unwrap().value;
    assert_eq!(
        (level.difficulty, level.game_type),
        (Difficulty::Hard, GameType::Creative)
    );
    players.close();
    let properties = std::fs::read_to_string(dir.join("server.properties")).unwrap();
    assert!(properties.contains("player-idle-timeout=9"), "{properties}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn every_form_of_an_address_bans_and_pardons_it() {
    let dir = test_dir("players-addresses");
    let (world, mut players, requests) = reopen(&dir, SETTINGS);
    let v6: IpAddr = "2001:db8::1".parse().unwrap();
    let (_sender, mut queue, join) = configured(&mut players, &requests, 1);
    let Inbound::Join(mut join) = join else {
        panic!("not a join");
    };
    join.ip = v6;
    assert!(_sender.try_send(Inbound::Join(join)).is_ok());
    players.receive();
    settle(&mut players);
    step(&mut players);
    heard(&mut queue);

    let lines = console(&mut players, "ban-ip p1");
    let banned = format!(
        "System chat: {}",
        english_message(
            "commands.banip.success",
            &[
                "2001:db8::1",
                &english_message("multiplayer.disconnect.banned.reason.default", &[])
            ]
        )
    );
    assert_eq!(lines[0], banned);
    assert_eq!(players.game.len(), 0);
    assert!(players.game.refusal(1, v6, 0).is_some());
    said(
        &mut players,
        "pardon-ip 2001:DB8:0:0::1",
        &english_message("commands.pardonip.success", &["2001:DB8:0:0::1"]),
    );
    assert_eq!(players.game.refusal(1, v6, 0), None);

    // Typed in any form, the list holds the one which is compared.
    let v4: IpAddr = "203.0.113.7".parse().unwrap();
    for (typed, held, lifted) in [
        ("2001:DB8::0001", "2001:db8::1", "2001:db8::1"),
        ("::ffff:203.0.113.7", "203.0.113.7", "203.0.113.7"),
        ("203.0.113.7", "203.0.113.7", "::FFFF:203.0.113.7"),
    ] {
        said(
            &mut players,
            &format!("ban-ip {typed}"),
            &english_message(
                "commands.banip.success",
                &[
                    held,
                    &english_message("multiplayer.disconnect.banned.reason.default", &[]),
                ],
            ),
        );
        let ip = if held == "203.0.113.7" { v4 } else { v6 };
        assert!(players.game.refusal(1, ip, 0).is_some(), "{typed}");
        said(
            &mut players,
            &format!("pardon-ip {lifted}"),
            &english_message("commands.pardonip.success", &[lifted]),
        );
        assert_eq!(players.game.refusal(1, ip, 0), None, "{typed}");
    }
    said(
        &mut players,
        "ban-ip @a",
        &english_message("commands.banip.invalid", &[]),
    );
    said(
        &mut players,
        "pardon-ip ::1",
        &english_message("commands.pardonip.failed", &[]),
    );
    players.close();
    drop(world);

    // What a hand wrote is lifted as it is shown, or in the usual form; an expired ban is
    // removed too, as vanilla does.
    let ips = r#"[{"ip":"2001:DB8::2"},{"ip":"somewhere"},
        {"ip":"1.2.3.4","expires":"2000-01-01 00:00:00 +0000","created":5}]"#;
    std::fs::write(dir.join("banned-ips.json"), ips).unwrap();
    let players_ban = r#"[{"uuid":"00000000-0000-0000-0000-000000000009","name":"old",
        "expires":"2000-01-01 00:00:00 +0000"}]"#;
    std::fs::write(dir.join("banned-players.json"), players_ban).unwrap();
    let config = Config::load(&mut Properties::default()).unwrap();
    let mut lists = Lists::load(&dir, &config).unwrap();
    assert!(lists.pardon_ip("2001:db8::2"));
    assert!(lists.pardon_ip("somewhere"));
    assert!(lists.pardon_ip("1.2.3.4") && !lists.pardon_ip("1.2.3.4"));
    assert!(lists.pardon(9) && !lists.pardon(9));
    drop(lists);
    for file in ["banned-ips.json", "banned-players.json"] {
        assert_eq!(std::fs::read_to_string(dir.join(file)).unwrap(), "[]");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// Each of the three file threads is asked, and what it could not write is said.
#[test]
fn save_all_flush_says_when_something_could_not_be_written() {
    let overworld = "dimensions/minecraft/overworld";
    for (case, folder) in [
        ("players", "players/data".to_owned()),
        ("chunks", format!("{overworld}/region")),
        ("entities", format!("{overworld}/entities")),
    ] {
        let dir = test_dir(&format!("players-flush-{case}"));
        let (world, mut players, requests) = reopen(&dir, SETTINGS);
        let (_sender, mut queue) = connect(&mut players, &requests, 1);
        settle(&mut players);
        step(&mut players);
        heard(&mut queue);
        // An item on the ground, so that there is an entity to write.
        console(&mut players, "give p1 stone");
        console(&mut players, "kill p1");
        // Their chunk is read, so that what a broken folder refuses below is the write. A
        // chunk which is not read yet is the case of `save/held_read.rs`.
        let deadline = patient();
        while players.game.entities_held_back() {
            waited(deadline);
            players.receive();
        }
        // And a changed chunk.
        let spawn = ChunkPos { x: 0, z: 0 };
        let glass = Block::GLASS.default_state();
        assert!(
            players
                .game
                .set_block(spawn, (0, world::MIN_Y, 0), glass)
                .is_some()
        );
        // A file where the folder goes: nothing can be written in it.
        let folder = dir.join(folder);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
        std::fs::write(&folder, b"").unwrap();
        let saving = format!(
            "System chat: {}",
            english_message("commands.save.saving", &[])
        );
        assert_eq!(
            console(&mut players, "save-all flush"),
            [
                saving.clone(),
                format!(
                    "System chat: {}",
                    english_message("commands.save.failed", &[])
                )
            ],
            "{case}"
        );
        // Without `flush`, the answer says it was handed over, as vanilla.
        assert_eq!(
            console(&mut players, "save-all"),
            [
                saving.clone(),
                format!(
                    "System chat: {}",
                    english_message("commands.save.success", &[])
                )
            ],
            "{case}"
        );
        // And once it can be written again, it is.
        std::fs::remove_file(&folder).unwrap();
        assert_eq!(
            console(&mut players, "save-all flush"),
            [
                saving.clone(),
                format!(
                    "System chat: {}",
                    english_message("commands.save.success", &[])
                )
            ],
            "{case}"
        );
        players.close();
        drop(world);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// `weather.dat` across a restart, under the game rule `advance_weather`.
#[test]
fn the_weather_of_a_world_is_kept_and_its_rule_read() {
    let dir = test_dir("players-weather");
    let (world, mut players, _requests) = reopen(&dir, SETTINGS);
    console(&mut players, "weather thunder 500");
    let kept = players.game.weather();
    players.close();
    let saved = |world: &World| world.dir.load_saved_data(None, "minecraft:weather");
    assert_eq!(saved(&world).unwrap(), Some(kept.clone()));
    drop(world);
    let mut rules = Compound::new();
    rules.insert("minecraft:advance_weather", Tag::Byte(0));
    let (world, players, _requests) = reopen(&dir, SETTINGS);
    players.close();
    let rules = Tag::Compound(rules);
    let written = world
        .dir
        .save_saved_data(None, "minecraft:game_rules", rules);
    written.unwrap();
    drop(world);
    let (world, mut players, _requests) = reopen(&dir, SETTINGS);
    assert_eq!(players.game.weather(), kept);
    step(&mut players);
    assert_eq!(players.game.weather(), kept, "a timer moved");
    players.close();
    // What cannot be read is set aside, and the weather starts clear.
    let broken = Tag::Compound(Compound::new());
    let written = world.dir.save_saved_data(None, "minecraft:weather", broken);
    written.unwrap();
    drop(world);
    let (world, players, _requests) = reopen(&dir, SETTINGS);
    let clear = players.game.weather();
    assert_ne!(clear, kept);
    // Written over the file, a copy of which is kept.
    players.close();
    assert_eq!(saved(&world).unwrap(), Some(clear));
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_new_world_spawn_is_where_the_next_player_begins_and_is_saved() {
    let dir = test_dir("players-world-spawn");
    let (world, mut players, requests) = reopen(&dir, SETTINGS);
    said(
        &mut players,
        "setworldspawn 500 -60 -500 90 0",
        &english_message(
            "commands.setworldspawn.success",
            &["500", "-60", "-500", "90.0", "0.0", "minecraft:overworld"],
        ),
    );
    let (_first, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    // Around the new spawn, within the radius of the search.
    let mut saved = players.game.save_players();
    let (.., player) = saved.next().unwrap();
    let [x, _, z] = player.position;
    assert!(
        (x - 500.0).abs() <= 11.0 && (z + 500.0).abs() <= 11.0,
        "{x} {z}"
    );
    drop(saved);

    players.close();
    drop(world);
    let (world, players, _requests) = reopen(&dir, SETTINGS);
    assert_eq!(world.level.spawn.pos, [500, -60, -500]);
    assert_eq!(world.level.spawn.yaw, 90.0);
    players.close();
    drop(world);
    std::fs::remove_dir_all(dir).unwrap();
}
