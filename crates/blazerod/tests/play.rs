//! A player in the flat world, on the running binary: entry, chunks, departure and return,
//! and what keeps a player out.

#[allow(dead_code)]
use crate::common;
use blazerod_text::english_message;
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::Shutdown;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::packets::play::serverbound;
use blazerod_game::chunk_view::ChunkView;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::common::KeepAlive;
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::login::Serverbound as Login;
use blazerod_protocol::login::serverbound::{Hello, LoginAcknowledged};
use blazerod_protocol::ping::PingRequest;
use blazerod_protocol::play::clientbound::GameEventKind;
use blazerod_protocol::play::entity::{EntityValue, Pose, player_info};
use blazerod_protocol::play::serverbound::{
    AcceptTeleportation, Chat, ChatAck, ChatCommand, ChatCommandSigned, ChunkBatchReceived,
    ClientTickEnd, CommandSuggestion, Input, MovePlayerPos, MovementFlags, PlayerCommand,
    PlayerCommandAction, PlayerInput, PlayerLoaded, Punch,
};
use blazerod_protocol::play::{Clientbound, Serverbound, Vec3};
use blazerod_protocol::status;
use blazerod_protocol::{
    Decode, Encode, FrameDecoder, List, McString, PROTOCOL_VERSION, Reader, Uuid, VarInt,
};
use blazerod_world::ChunkPos;
use blazerod_world::save::WorldDir;

use crate::common::client::{
    Client, assert_registries, assert_start, client_information, finish, known, packs,
};
use crate::common::service::{Service, response};
use crate::common::watch::Watch;
use crate::common::{DISCOVERY, PATIENCE, Server, frame, intention, read_to_close};

const NOTCH: u128 = 0xb50a_d385_829d_3141_a216_7e7d_7539_ba7f;
const SETTINGS: &str = "online-mode=false\nview-distance=3";

/// Up to `finish_configuration`, received.
fn configure(server: &Server, name: &str) -> Client {
    let client = Client::join_as(server, name, Some(256), ClientIntent::Login);
    configured(client)
}

fn configured(mut client: Client) -> Client {
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client
}

fn enter(server: &Server, name: &str) -> Client {
    let mut client = configure(server, name);
    client.send(finish());
    client
}

fn id_of(body: &[u8]) -> i32 {
    VarInt::decode(&mut Reader::new(body)).unwrap().0
}

fn play(client: &mut Client, packet: Serverbound) {
    let bytes = client.encode(&packet);
    client.stream.write_all(&bytes).unwrap();
}

/// Reads up to a packet of this id, and returns the chunks received on the way.
fn until(client: &mut Client, id: i32) -> (Vec<u8>, HashSet<ChunkPos>) {
    let mut chunks = HashSet::new();
    loop {
        let body = client.packet();
        if id_of(&body) == ids::LEVEL_CHUNK_WITH_LIGHT {
            let mut rest = Reader::new(&body[1..]);
            let x = i32::decode(&mut rest).unwrap();
            let z = i32::decode(&mut rest).unwrap();
            assert!(chunks.insert(ChunkPos { x, z }), "sent twice");
        }
        if id_of(&body) == id {
            return (body, chunks);
        }
    }
}

/// Acknowledges batches until the whole view has arrived.
fn chunks_of_the_view(client: &mut Client, count: usize) -> HashSet<ChunkPos> {
    let mut chunks = HashSet::new();
    while chunks.len() < count {
        let (_, batch) = until(client, ids::CHUNK_BATCH_FINISHED);
        chunks.extend(batch);
        play(
            client,
            Serverbound::ChunkBatchReceived(ChunkBatchReceived {
                desired_chunks_per_tick: 25.0,
            }),
        );
    }
    chunks
}

fn view(center: ChunkPos) -> HashSet<ChunkPos> {
    let view = ChunkView {
        center,
        distance: 3,
    };
    let around = |c: i32| c - 8..=c + 8;
    around(center.x)
        .flat_map(|x| around(center.z).map(move |z| ChunkPos { x, z }))
        .filter(|&pos| view.contains(pos))
        .collect()
}

/// The number of players the server list shows.
fn online(server: &Server) -> i64 {
    let mut bytes = intention(-1, ClientIntent::Status, "localhost");
    bytes.extend(frame(&status::Serverbound::StatusRequest(
        status::StatusRequest {},
    )));
    let mut stream = server.connect();
    stream.write_all(&bytes).unwrap();
    let mut decoder = FrameDecoder::default();
    let mut buffer = [0; 4096];
    let body = loop {
        if let Some(body) = decoder.next_packet(None).unwrap() {
            break body.into_owned();
        }
        let length = stream.read(&mut buffer).unwrap();
        decoder.push(&buffer[..length]);
    };
    let Ok(status::Clientbound::StatusResponse(response)) = status::Clientbound::decode(&body)
    else {
        panic!("not a status response");
    };
    let json = response.json.0;
    let (_, count) = json.split_once("\"online\":").unwrap();
    let digits: String = count.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().unwrap()
}

/// Waits for a tick to publish it.
fn wait_online(server: &Server, expected: i64) {
    let deadline = std::time::Instant::now() + PATIENCE;
    while online(server) != expected {
        assert!(
            std::time::Instant::now() < deadline,
            "not {expected} online"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn leave(server: &mut Server, mut client: Client, name: &str) {
    client.stream.shutdown(Shutdown::Write).unwrap();
    read_to_close(&mut client.stream);
    let lost = format!("{name} lost connection: ");
    server.read_until(|line| line.contains(&lost));
}

#[test]
fn a_player_enters_sees_the_world_moves_and_leaves() {
    let mut server = Server::start("play", SETTINGS);
    let mut client = enter(&server, "Notch");
    let (position, _) = until(&mut client, ids::PLAYER_POSITION);
    let Ok(Clientbound::PlayerPosition(position)) = Clientbound::decode(&position) else {
        panic!("not a position");
    };
    let spawn = position.position;
    assert!((spawn.y - -60.0).abs() < f64::EPSILON, "{spawn:?}");
    let center = ChunkPos {
        x: spawn.x.floor() as i32 >> 4,
        z: spawn.z.floor() as i32 >> 4,
    };
    let expected = view(center);
    assert_eq!(chunks_of_the_view(&mut client, expected.len()), expected);
    wait_online(&server, 1);

    play(
        &mut client,
        Serverbound::PingRequest(PingRequest { time: 5 }),
    );
    until(&mut client, ids::PONG_RESPONSE);
    play(
        &mut client,
        Serverbound::AcceptTeleportation(AcceptTeleportation {
            teleport_id: position.teleport_id,
            position: spawn,
            y_rot: 0.0,
            x_rot: 0.0,
        }),
    );
    play(&mut client, Serverbound::PlayerLoaded(PlayerLoaded {}));
    let moved = further(spawn);
    play(
        &mut client,
        Serverbound::MovePlayerPos(MovePlayerPos {
            position: moved,
            flags: MovementFlags {
                on_ground: true,
                horizontal_collision: false,
            },
        }),
    );
    let next = ChunkPos {
        x: moved.x.floor() as i32 >> 4,
        z: center.z,
    };
    let entered: HashSet<_> = view(next).difference(&expected).copied().collect();
    until(&mut client, ids::SET_CHUNK_CACHE_CENTER);
    assert_eq!(chunks_of_the_view(&mut client, entered.len()), entered);
    until(&mut client, ids::SET_TIME);

    leave(&mut server, client, "Notch");
    wait_online(&server, 0);
    let mut client = enter(&server, "Notch");
    until(&mut client, ids::CHUNK_BATCH_FINISHED);
    server.stop();
}

/// Whatever the step, the player is freed and can come back.
#[test]
fn a_connection_cut_at_any_step_frees_the_player() {
    let mut server = Server::start("play-cut", SETTINGS);
    for step in 0..5 {
        match step {
            // After the login, then before the acknowledgement of the configuration.
            0 => drop(Client::join(&server, Some(256), ClientIntent::Login)),
            1 => drop(configure(&server, "Notch")),
            // At once after it, then in the middle of the entry and of the chunks.
            2 => drop(enter(&server, "Notch")),
            _ => {
                let mut client = enter(&server, "Notch");
                let id = if step == 3 {
                    ids::LOGIN
                } else {
                    ids::CHUNK_BATCH_FINISHED
                };
                until(&mut client, id);
                drop(client);
            }
        }
        // The tick has to see the connection go first.
        std::thread::sleep(std::time::Duration::from_millis(200));
        let mut client = enter(&server, "Notch");
        until(&mut client, ids::LOGIN);
        leave(&mut server, client, "Notch");
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    server.stop();
}

const DUPLICATE: &str = "multiplayer.disconnect.duplicate_login";

/// What the other tests are told when their connection ends under them.
#[test]
fn a_wait_cut_short_says_why() {
    let mut server = Server::start("play-why", SETTINGS);
    let mut first = enter(&server, "Notch");
    let _second = enter(&server, "Notch");
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        loop {
            first.packet();
        }
    }));
    let failed: Result<(), _> = failed;
    let report = *failed.unwrap_err().downcast::<String>().unwrap();
    assert!(
        report.starts_with("Notch: the connection closed"),
        "{report}"
    );
    assert!(report.contains("after the last packet"), "{report}");
    assert!(report.contains("disconnect: ") && report.contains(DUPLICATE));
    assert!(report.contains("lost connection: "), "{report}");
    server.stop();
}

/// The packet of this id, or else the disconnection that came instead, and its text.
fn entry_or_reason(client: &mut Client, id: i32) -> Option<String> {
    loop {
        let body = client.packet();
        if id_of(&body) == id {
            return None;
        }
        if id_of(&body) == ids::DISCONNECT {
            return Some(String::from_utf8_lossy(&body).into_owned());
        }
    }
}

/// `disconnectAllPlayersWithProfile`: the newcomer takes the place, where the first was.
#[test]
fn a_second_connection_of_the_same_player_puts_the_first_one_out() {
    let mut server = Server::start("play-twice", SETTINGS);
    let (mut first, spawn) = arrive(&server);
    let there = further(spawn);
    walk(&mut first, there);
    let (mut second, position) = arrive(&server);
    assert_eq!(position, there);
    let reason = entry_or_reason(&mut first, ids::PONG_RESPONSE).expect("still in");
    assert!(reason.contains(DUPLICATE), "{reason}");
    play(
        &mut second,
        Serverbound::PingRequest(PingRequest { time: 1 }),
    );
    until(&mut second, ids::PONG_RESPONSE);
    wait_online(&server, 1);
    // Cut at once: the next one is not held up, nor the first position lost.
    for cut in 0..4 {
        match cut {
            0 => {
                let mut stream = server.connect();
                stream.write_all(&hello("Notch")).unwrap();
            }
            1 => drop(Client::join(&server, Some(256), ClientIntent::Login)),
            2 => drop(configure(&server, "Notch")),
            _ => drop(enter(&server, "Notch")),
        }
    }
    let (_last, position) = arrive(&server);
    assert_eq!(position, there);
    wait_online(&server, 1);
    server.stop();
}

/// However the connections cross, one is left in the world.
#[test]
fn many_connections_of_one_player_at_once_leave_one() {
    let mut server = Server::start("play-burst", SETTINGS);
    for _ in 0..3 {
        // Every login is under way before the first one goes on.
        let mut clients: Vec<Client> = (0..6)
            .map(|_| {
                let mut stream = server.connect();
                stream.write_all(&hello("Notch")).unwrap();
                Client {
                    stream,
                    decoder: FrameDecoder::default(),
                    compression: None,
                    watch: Watch::new(&server, "Notch"),
                }
            })
            .collect();
        for client in &mut clients {
            // `set_compression` and `login_finished`.
            client.take(2);
            let acknowledged = Login::LoginAcknowledged(LoginAcknowledged {});
            client.stream.write_all(&frame(&acknowledged)).unwrap();
            client.compression = Some(256);
        }
        let mut clients: Vec<Client> = clients.into_iter().map(configured).collect();
        for client in &mut clients {
            client.send(finish());
        }
        // Entering or refused, each is told.
        let entered: Vec<bool> = clients
            .iter_mut()
            .map(|client| {
                let reason = entry_or_reason(client, ids::LOGIN);
                assert!(reason.as_ref().is_none_or(|r| r.contains(DUPLICATE)));
                reason.is_none()
            })
            .collect();
        wait_online(&server, 1);
        let mut left = 0;
        for (mut client, entered) in clients.into_iter().zip(entered) {
            if !entered {
                continue;
            }
            let ping = Serverbound::PingRequest(PingRequest { time: 1 });
            let bytes = client.encode(&ping);
            // It may be closed already.
            let _ = client.stream.write_all(&bytes);
            match entry_or_reason(&mut client, ids::PONG_RESPONSE) {
                Some(reason) => assert!(reason.contains(DUPLICATE), "{reason}"),
                None => left += 1,
            }
        }
        assert_eq!(left, 1);
        wait_online(&server, 0);
    }
    server.stop();
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    assert!(world.load_player(NOTCH).unwrap().value.is_some());
}

fn hello(name: &str) -> Vec<u8> {
    let hello = Login::Hello(Hello {
        name: McString(name.into()),
        profile_id: Uuid(0),
    });
    let start = intention(PROTOCOL_VERSION, ClientIntent::Login, "localhost");
    [start, frame(&hello)].concat()
}

/// The reason of the only packet answered to the `hello` of Notch.
fn turned_away(server: &Server) -> String {
    let received = server.exchange(&hello("Notch"));
    let mut decoder = FrameDecoder::default();
    decoder.push(&received);
    let body = decoder
        .next_packet(None)
        .unwrap()
        .expect("nothing")
        .into_owned();
    assert_eq!(decoder.buffered(), 0);
    let Ok(blazerod_protocol::login::Clientbound::LoginDisconnect(packet)) =
        blazerod_protocol::login::Clientbound::decode(&body)
    else {
        panic!("not a disconnect: {body:?}");
    };
    packet.reason.0.into_owned()
}

/// Refused at the login, before `set_compression`, from the files of vanilla.
#[test]
fn the_lists_keep_players_out() {
    let notch = format!(r#""uuid":"{}","name":"Notch""#, uuid());
    let until = r#""reason":"grief","expires":"2999-01-02 12:00:00 +0000""#;
    for (name, settings, file, content, expected) in [
        (
            "banned",
            "",
            "banned-players.json",
            format!("[{{{notch},{until}}}]"),
            "\"multiplayer.disconnect.banned.reason\",\"with\":[\"grief\"]",
        ),
        (
            "banned-ip",
            "",
            "banned-ips.json",
            r#"[{"ip":"127.0.0.1"}]"#.to_owned(),
            "multiplayer.disconnect.banned_ip.reason",
        ),
        (
            "unlisted",
            "white-list=true",
            "whitelist.json",
            "[]".to_owned(),
            "multiplayer.disconnect.not_whitelisted",
        ),
        (
            "full",
            "max-players=0",
            "ops.json",
            format!("[{{{notch},\"level\":4}}]"),
            "multiplayer.disconnect.server_full",
        ),
    ] {
        let settings = format!("{SETTINGS}\n{settings}");
        let mut server = Server::start_with(&format!("play-list-{name}"), &settings, &[], |dir| {
            std::fs::write(dir.join(file), &content).unwrap();
        });
        let reason = turned_away(&server);
        assert!(reason.contains(expected), "{name}: {reason}");
        server.stop();
        let written = std::fs::read_to_string(server.dir.join(file)).unwrap();
        assert_eq!(written, content);
    }
}

#[test]
fn a_list_that_cannot_be_read_stops_the_start() {
    let dir = Server::directory("play-list-broken", SETTINGS);
    std::fs::write(dir.join("banned-players.json"), "[{").unwrap();
    let output = common::blazerod().current_dir(&dir).output().unwrap();
    // As vanilla, the status is 0 even so.
    let text = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
    let failed = "Failed to start the minecraft server: banned-players.json";
    assert!(text.contains(failed), "{text}");
    assert!(!dir.join("world").exists());
    let kept = std::fs::read_to_string(dir.join("banned-players.json")).unwrap();
    assert_eq!(kept, "[{");
    std::fs::remove_dir_all(dir).unwrap();
}

/// The others are told who comes and goes, in the order of vanilla.
#[test]
fn arrivals_and_departures_are_announced() {
    let mut server = Server::start("play-announce", SETTINGS);
    let mut alice = enter(&server, "Alice");
    until(&mut alice, ids::CHUNK_BATCH_FINISHED);
    let mut bob = enter(&server, "Bob");
    for (key, info) in [
        ("multiplayer.player.joined", ids::PLAYER_INFO_UPDATE),
        ("multiplayer.player.left", ids::PLAYER_INFO_REMOVE),
    ] {
        let (body, _) = until(&mut alice, ids::SYSTEM_CHAT);
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains(key) && text.contains("Bob"), "{text}");
        // As vanilla, Bob is taken out of sight before he is taken off the list, and put on
        // the list before he appears.
        if key.ends_with("left") {
            assert_eq!(id_of(&alice.packet()), ids::REMOVE_ENTITIES);
        }
        assert_eq!(id_of(&alice.packet()), info);
        if key.ends_with("joined") {
            for packet in [ids::BUNDLE_DELIMITER, ids::ADD_ENTITY] {
                assert_eq!(id_of(&alice.packet()), packet);
            }
            until(&mut bob, ids::LOGIN);
            bob.stream.shutdown(Shutdown::Write).unwrap();
            read_to_close(&mut bob.stream);
        }
    }
    server.read_until(|line| line.contains(&english_message("multiplayer.player.left", &["Bob"])));
    server.stop();
}

/// The reason given to a client that is refused at the preparation.
fn refusal(server: &Server) -> String {
    let mut client = Client::join(server, Some(256), ClientIntent::Login);
    assert_start(&mut client);
    client.send(packs(known()));
    loop {
        let body = client.packet();
        let text = String::from_utf8_lossy(&body).into_owned();
        if let Ok(blazerod_protocol::configuration::Clientbound::Disconnect(_)) =
            blazerod_protocol::configuration::Clientbound::decode(&body)
        {
            return text;
        }
        assert!(!matches!(
            blazerod_protocol::configuration::Clientbound::decode(&body),
            Ok(blazerod_protocol::configuration::Clientbound::FinishConfiguration(_))
        ));
    }
}

/// A saved player that cannot be placed where it was is refused, its file untouched.
#[test]
fn a_player_from_another_dimension_or_version_is_refused_and_kept() {
    let file = format!("world/players/data/{}.dat", uuid());
    let mut nether = Compound::default();
    nether.insert("Dimension", Tag::String("minecraft:the_nether".into()));
    for (name, data, expected) in [
        ("nether", Some(nether), "saved in minecraft:the_nether"),
        (
            "version",
            None,
            "multiplayer.disconnect.configuration_error",
        ),
    ] {
        let mut server = Server::start_with(&format!("play-{name}"), SETTINGS, &[], |dir| {
            let world = WorldDir::open(dir.join("world")).unwrap();
            match data.clone() {
                Some(data) => world.save_player(NOTCH, data).unwrap(),
                // No `DataVersion`: an old file.
                None => {
                    let path = dir.join(format!("world/players/data/{}.dat", uuid()));
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    let mut nbt = Vec::new();
                    blazerod_nbt::write_named(&Compound::default(), &mut nbt);
                    let file = std::fs::File::create(path).unwrap();
                    let mut gzip = flate2::write::GzEncoder::new(file, Default::default());
                    gzip.write_all(&nbt).unwrap();
                    gzip.finish().unwrap();
                }
            }
        });
        let before = std::fs::read(server.dir.join(&file)).unwrap();
        let reason = refusal(&server);
        assert!(reason.contains(expected), "{reason}");
        assert_eq!(std::fs::read(server.dir.join(&file)).unwrap(), before);
        server.stop();
        assert_eq!(std::fs::read(server.dir.join(&file)).unwrap(), before);
    }
}

fn uuid() -> String {
    let hex = format!("{NOTCH:032x}");
    [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ]
    .join("-")
}

/// Without terrain nobody enters, and no chunk nor player is written.
#[test]
fn a_world_without_terrain_lets_nobody_in() {
    let mut server = Server::start("play-normal", "online-mode=false\nlevel-type=normal");
    let reason = refusal(&server);
    assert!(
        reason.contains("only generates the terrain of flat"),
        "{reason}"
    );
    server.stop();
    assert!(!server.dir.join("world/region").exists());
    let players = std::fs::read_dir(server.dir.join("world/players/data"));
    assert_eq!(players.map_or(0, Iterator::count), 0);
}

#[test]
fn a_new_world_gets_its_spawn() {
    let mut server = Server::start("play-spawn", SETTINGS);
    server.stop();
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    let level = world.load_level().unwrap().unwrap().value;
    assert!(level.initialized);
    assert_eq!(level.spawn.pos[1], -60);
}

#[test]
fn a_stop_during_an_entry_is_clean() {
    let mut server = Server::start("play-stop", SETTINGS);
    let _configuring = configure(&server, "Alice");
    let mut playing = enter(&server, "Bob");
    until(&mut playing, ids::LOGIN);
    server.stop();
    // Released: the world can be opened again.
    WorldDir::open(server.dir.join("world")).unwrap();
}

/// A player keeps the server from pausing.
#[test]
fn a_connected_player_keeps_the_server_awake() {
    let settings = "online-mode=false\nview-distance=3\npause-when-empty-seconds=1";
    let mut server = Server::start("play-pause", settings);
    let client = enter(&server, "Notch");
    server.read_until(|line| line.contains("logged in"));
    std::thread::sleep(std::time::Duration::from_secs(3));
    leave(&mut server, client, "Notch");
    let output = server.read_until(|line| line.contains("Server empty for 1 seconds"));
    // Only once the player was gone.
    assert_eq!(output.matches("Server empty").count(), 1, "{output}");
}

/// Enters, accepts the position the server gives and returns it with the client.
fn arrive(server: &Server) -> (Client, Vec3) {
    let mut client = enter(server, "Notch");
    let (position, _) = until(&mut client, ids::PLAYER_POSITION);
    let Ok(Clientbound::PlayerPosition(position)) = Clientbound::decode(&position) else {
        panic!("not a position");
    };
    let accept = AcceptTeleportation {
        teleport_id: position.teleport_id,
        position: position.position,
        y_rot: position.y_rot,
        x_rot: position.x_rot,
    };
    play(&mut client, Serverbound::AcceptTeleportation(accept));
    play(&mut client, Serverbound::PlayerLoaded(PlayerLoaded {}));
    (client, position.position)
}

/// Moves and waits until the server has taken it: its chunk is another one.
fn walk(client: &mut Client, to: Vec3) {
    let flags = MovementFlags {
        on_ground: true,
        horizontal_collision: false,
    };
    let step = MovePlayerPos {
        position: to,
        flags,
    };
    play(client, Serverbound::MovePlayerPos(step));
    // The entry names a centre too: what is queued when a connection closes is ignored, so
    // the one of the destination is waited for.
    let chunk = |x: f64| (x.floor() as i32) >> 4;
    loop {
        let (body, _) = until(client, ids::SET_CHUNK_CACHE_CENTER);
        let Ok(Clientbound::SetChunkCacheCenter(center)) = Clientbound::decode(&body) else {
            panic!("not a centre");
        };
        if (center.x.0, center.z.0) == (chunk(to.x), chunk(to.z)) {
            break;
        }
    }
}

/// Into the next chunk along x, by its nearer side: at most nine blocks, which one move
/// may cover.
fn further(from: Vec3) -> Vec3 {
    let start = (from.x / 16.0).floor() * 16.0;
    let x = if from.x - start < 8.0 {
        start - 0.75
    } else {
        start + 16.25
    };
    Vec3 { x, ..from }
}

#[test]
fn a_player_comes_back_where_it_was_even_after_a_restart() {
    let mut server = Server::start("play-return", SETTINGS);
    let (mut client, spawn) = arrive(&server);
    let first = further(spawn);
    walk(&mut client, first);
    leave(&mut server, client, "Notch");
    // At once: the file is read after it is written.
    let (mut client, position) = arrive(&server);
    assert_eq!(position, first);
    let second = further(first);
    walk(&mut client, second);
    // The stop tells the player, saves it and releases the world.
    server
        .child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"stop\n")
        .unwrap();
    let (body, _) = until(&mut client, ids::DISCONNECT);
    let text = String::from_utf8_lossy(&body);
    assert!(
        text.contains("multiplayer.disconnect.server_shutdown"),
        "{text}"
    );
    assert_eq!(server.wait(), Some(0));
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    let data = world.load_player(NOTCH).unwrap().value.unwrap();
    let saved = [second.x, second.y, second.z].map(Tag::Double).to_vec();
    assert_eq!(data.get("Pos"), Some(&Tag::List(saved)));
    drop(world);

    let command = common::blazerod();
    let dir = server.dir.clone();
    // The same folder: `server` is kept so that it is not removed yet.
    let mut again = Server::spawn(command, dir);
    let (client, position) = arrive(&again);
    assert_eq!(position, second);
    drop(client);
    again.stop();
    drop(again);
}

/// Kicked or cut, the player is saved where the server last saw it.
#[test]
fn a_player_that_is_kicked_is_saved() {
    let mut server = Server::start("play-kicked", SETTINGS);
    let (mut client, spawn) = arrive(&server);
    let there = further(spawn);
    walk(&mut client, there);
    let nowhere = Vec3 {
        x: f64::NAN,
        ..there
    };
    let flags = MovementFlags {
        on_ground: true,
        horizontal_collision: false,
    };
    let step = MovePlayerPos {
        position: nowhere,
        flags,
    };
    play(&mut client, Serverbound::MovePlayerPos(step));
    let (body, _) = until(&mut client, ids::DISCONNECT);
    let text = String::from_utf8_lossy(&body);
    assert!(
        text.contains("multiplayer.disconnect.invalid_player_movement"),
        "{text}"
    );
    server.read_until(|line| line.contains("Notch lost connection"));
    let (_client, position) = arrive(&server);
    assert_eq!(position, there);
    server.stop();
}

/// Read but refused by vanilla when it places the player: said once in the play state, the
/// file untouched.
#[test]
fn invalid_player_data_is_refused_and_kept() {
    let mut data = Compound::default();
    data.insert("SelectedItemSlot", Tag::Int(12));
    let mut server = Server::start_with("play-invalid", SETTINGS, &[], |dir| {
        let world = WorldDir::open(dir.join("world")).unwrap();
        world.save_player(NOTCH, data.clone()).unwrap();
    });
    let file = server
        .dir
        .join(format!("world/players/data/{}.dat", uuid()));
    let before = std::fs::read(&file).unwrap();
    let mut client = enter(&server, "Notch");
    let body = client.packet();
    assert_eq!(id_of(&body), ids::DISCONNECT);
    let text = String::from_utf8_lossy(&body);
    assert!(
        text.contains("multiplayer.disconnect.invalid_player_data"),
        "{text}"
    );
    server.stop();
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

/// Entered, loaded and with all the chunks of its view.
fn settle(server: &Server, name: &str) -> (Client, Vec3) {
    let mut client = enter(server, name);
    let (position, _) = until(&mut client, ids::PLAYER_POSITION);
    let Ok(Clientbound::PlayerPosition(position)) = Clientbound::decode(&position) else {
        panic!("not a position");
    };
    let spawn = position.position;
    let center = ChunkPos {
        x: spawn.x.floor() as i32 >> 4,
        z: spawn.z.floor() as i32 >> 4,
    };
    chunks_of_the_view(&mut client, view(center).len());
    let accept = AcceptTeleportation {
        teleport_id: position.teleport_id,
        position: spawn,
        y_rot: position.y_rot,
        x_rot: position.x_rot,
    };
    play(&mut client, Serverbound::AcceptTeleportation(accept));
    play(&mut client, Serverbound::PlayerLoaded(PlayerLoaded {}));
    (client, spawn)
}

/// The next set_entity_data with a value of this field.
fn data_of(client: &mut Client, field: u8) -> EntityValue<'static> {
    loop {
        let (body, _) = until(client, ids::SET_ENTITY_DATA);
        let Ok(Clientbound::SetEntityData(data)) = Clientbound::decode(&body) else {
            panic!("not entity data");
        };
        match data.values.into_iter().find(|value| value.0 == field) {
            Some((_, EntityValue::Byte(value))) => return EntityValue::Byte(value),
            Some((_, EntityValue::Pose(pose))) => return EntityValue::Pose(pose),
            _ => {}
        }
    }
}

/// What a client does reaches the others: arrival, step, sneak, arm, departure and return.
#[test]
fn players_see_each_other() {
    let mut server = Server::start("play-see", SETTINGS);
    let (mut alice, spawn) = settle(&server, "Alice");
    let (mut bob, _) = settle(&server, "Bob");
    until(&mut alice, ids::ADD_ENTITY);
    let step = |x| {
        Serverbound::MovePlayerPos(MovePlayerPos {
            position: Vec3 { x, ..spawn },
            flags: MovementFlags {
                on_ground: true,
                horizontal_collision: false,
            },
        })
    };
    play(&mut bob, step(spawn.x + 0.5));
    until(&mut bob, ids::ADD_ENTITY);
    // The first step leaves the ground, as the server knows it: an absolute position.
    until(&mut alice, ids::ENTITY_POSITION_SYNC);
    play(&mut bob, Serverbound::ClientTickEnd(ClientTickEnd {}));
    play(&mut bob, step(spawn.x + 1.0));
    until(&mut alice, ids::MOVE_ENTITY_POS);
    let input = Input {
        shift: true,
        ..Input::default()
    };
    play(&mut bob, Serverbound::PlayerInput(PlayerInput { input }));
    assert_eq!(data_of(&mut alice, 0), EntityValue::Byte(2));
    assert_eq!(data_of(&mut alice, 6), EntityValue::Pose(Pose::Crouching));
    let sprint = PlayerCommand {
        entity_id: VarInt(2),
        action: PlayerCommandAction::StartSprinting,
        data: VarInt(0),
    };
    play(&mut bob, Serverbound::PlayerCommand(sprint));
    assert_eq!(data_of(&mut alice, 0), EntityValue::Byte(10));
    play(&mut bob, Serverbound::Punch(Punch {}));
    until(&mut alice, ids::SWING_ANIMATION);
    leave(&mut server, bob, "Bob");
    until(&mut alice, ids::REMOVE_ENTITIES);
    let _bob = settle(&server, "Bob");
    until(&mut alice, ids::ADD_ENTITY);
    server.stop();
}

/// `rate-limit` follows the connection into the game. The entry is far under it.
#[test]
fn a_player_over_the_rate_limit_is_put_out() {
    let mut server = Server::start("play-rate", "online-mode=false\nrate-limit=50");
    let mut client = enter(&server, "Notch");
    until(&mut client, ids::LOGIN);
    let punch = client.encode(&Serverbound::Punch(Punch {}));
    client.stream.write_all(&punch.repeat(1000)).unwrap();
    let (body, _) = until(&mut client, ids::DISCONNECT);
    let reason = String::from_utf8_lossy(&body).into_owned();
    assert!(
        reason.contains("disconnect.exceeded_packet_rate"),
        "{reason}"
    );
    server
        .read_until(|line| line.contains(&english_message("multiplayer.player.left", &["Notch"])));
    server.stop();
}

fn text<const MAX: usize>(value: &str) -> McString<'static, MAX> {
    McString(value.to_owned().into())
}

/// What the client sends for a message argument, with nothing signed.
fn signed_command(command: &str) -> Serverbound<'static> {
    Serverbound::ChatCommandSigned(ChatCommandSigned {
        command: text(command),
        timestamp: 0,
        salt: 0,
        signatures: List(Vec::new()),
        offset: VarInt(0),
        acknowledged: [0; 3],
        checksum: 0,
    })
}

#[test]
fn a_say_which_the_client_signs_is_a_message_of_the_player() {
    let mut server = Server::start_with("play-say", SETTINGS, &[], |dir| {
        let ops = format!(r#"[{{"uuid":"{}","name":"Notch","level":4}}]"#, uuid());
        std::fs::write(dir.join("ops.json"), ops).unwrap();
    });
    let mut client = enter(&server, "Notch");
    until(&mut client, ids::PLAYER_POSITION);
    play(&mut client, signed_command("say hi"));
    // The other form, that of the server, would come in its place.
    let chat = loop {
        let body = client.packet();
        if [ids::PLAYER_CHAT, ids::DISGUISED_CHAT].contains(&id_of(&body)) {
            break body;
        }
    };
    let Ok(Clientbound::PlayerChat(said)) = Clientbound::decode(&chat) else {
        panic!("not a message of the player");
    };
    assert_eq!((said.sender.0, &*said.content.0), (NOTCH, "hi"));
    server.stop();
}

#[test]
fn gamemode_is_run_by_an_operator_and_refused_to_the_console() {
    let mut server = Server::start_with("play-gamemode", SETTINGS, &[], |dir| {
        let ops = format!(r#"[{{"uuid":"{}","name":"Notch","level":2}}]"#, uuid());
        std::fs::write(dir.join("ops.json"), ops).unwrap();
    });
    let console = server.child.stdin.as_mut().unwrap();
    console.write_all(b"gamemode creative\n").unwrap();
    server.read_until(|line| line.ends_with(&english_message("permissions.requires.player", &[])));
    let mut client = enter(&server, "Notch");
    until(&mut client, ids::PLAYER_POSITION);
    play(&mut client, signed_command("gamemode spectator"));
    // Past the game events of the join.
    loop {
        let (event, _) = until(&mut client, ids::GAME_EVENT);
        let Ok(Clientbound::GameEvent(event)) = Clientbound::decode(&event) else {
            panic!("not a game event");
        };
        if event.event == GameEventKind::ChangeGameMode {
            assert_eq!(event.param, 3.0);
            break;
        }
    }
    let (told, _) = until(&mut client, ids::SYSTEM_CHAT);
    let needle = b"commands.gamemode.success.self";
    assert!(told.windows(needle.len()).any(|bytes| bytes == needle));
    // The console names a player, who is told.
    let console = server.child.stdin.as_mut().unwrap();
    console.write_all(b"gamemode survival @a\n").unwrap();
    server.read_until(|line| {
        line.contains(&english_message(
            "commands.gamemode.success.other",
            &["Notch", &english_message("gameMode.survival", &[])],
        ))
    });
    loop {
        let (told, _) = until(&mut client, ids::SYSTEM_CHAT);
        let needle = b"gameMode.changed";
        if told.windows(needle.len()).any(|bytes| bytes == needle) {
            break;
        }
    }
    server.stop();
}

#[test]
fn a_player_runs_commands_and_asks_for_suggestions() {
    let mut server = Server::start("play-commands", SETTINGS);
    let mut client = enter(&server, "Notch");
    play(
        &mut client,
        Serverbound::CommandSuggestion(CommandSuggestion {
            id: VarInt(7),
            command: text("/he"),
        }),
    );
    let (body, _) = until(&mut client, ids::COMMAND_SUGGESTIONS);
    let Ok(Clientbound::CommandSuggestions(found)) = Clientbound::decode(&body) else {
        panic!("not suggestions");
    };
    assert_eq!((found.id.0, found.start.0, found.length.0), (7, 1, 2));
    assert_eq!(found.suggestions.0[0].text.0, "help");

    play(&mut client, signed_command("list"));
    until(&mut client, ids::SYSTEM_CHAT);

    play(
        &mut client,
        Serverbound::ChatCommand(ChatCommand {
            command: text("help\u{a7}"),
        }),
    );
    read_to_close(&mut client.stream);
    server.read_until(|line| line.contains("Notch lost connection: Illegal characters"));
}

#[test]
fn only_an_operator_hears_the_console_stop_the_server() {
    let mut server = Server::start_with("play-ops", SETTINGS, &[], |dir| {
        let ops = format!(r#"[{{"uuid":"{}","name":"Notch","level":4}}]"#, uuid());
        std::fs::write(dir.join("ops.json"), ops).unwrap();
    });
    let mut clients = [enter(&server, "Notch"), enter(&server, "Steve")];
    for client in &mut clients {
        until(client, ids::PLAYER_POSITION);
    }
    wait_online(&server, 2);
    server.stop();
    let told = clients.map(|mut client| {
        let mut found = false;
        while let Some(body) = client.next() {
            let needle = b"chat.type.admin";
            found |= body.windows(needle.len()).any(|bytes| bytes == needle);
        }
        found
    });
    assert_eq!(told, [true, false]);
}

/// The answer of `save-all` comes once the command has run, and is logged like any other.
#[test]
fn a_player_s_save_all_is_logged() {
    let mut server = Server::start_with("play-save-log", SETTINGS, &[], |dir| {
        let ops = format!(r#"[{{"uuid":"{}","name":"Notch","level":4}}]"#, uuid());
        std::fs::write(dir.join("ops.json"), ops).unwrap();
    });
    let mut client = enter(&server, "Notch");
    until(&mut client, ids::PLAYER_POSITION);
    let save = Serverbound::ChatCommand(ChatCommand {
        command: text("save-all"),
    });
    play(&mut client, save);
    let saved = english_message("commands.save.success", &[]);
    let told = english_message("chat.type.admin", &["Notch", &saved]);
    server.read_until(|line| line.contains(&told));
    server.stop();
}

/// Sends `body` as a packet, and waits for the server to put the player out for `reason`.
fn refused(server: &mut Server, name: &str, bodies: &[Vec<u8>], reason: &str) {
    let mut client = enter(server, name);
    until(&mut client, ids::PLAYER_POSITION);
    for body in bodies {
        let bytes = client.framed(body);
        client.stream.write_all(&bytes).unwrap();
    }
    while client.next().is_some() {}
    let lost = format!("{name} lost connection: ");
    let line = server.read_until(|line| line.contains(&lost));
    assert!(line.lines().last().unwrap().contains(reason), "{line}");
}

fn body(packet: &impl Encode) -> Vec<u8> {
    let mut body = Vec::new();
    packet.encode(&mut body).unwrap();
    body
}

#[test]
fn hostile_command_packets_put_their_sender_out() {
    let mut server = Server::start("play-hostile", SETTINGS);
    let list = body(&Serverbound::ChatCommand(ChatCommand {
        command: text("list"),
    }));
    // Control characters and delete, as the section sign.
    for (name, line) in [("Breaker", "help\nstop"), ("Deleter", "help\u{7f}")] {
        let command = body(&Serverbound::ChatCommand(ChatCommand {
            command: text(line),
        }));
        refused(&mut server, name, &[command], "Illegal characters");
    }
    // 20 a command against 200: the tenth in a row is one too many.
    let spam = vec![list; 15];
    refused(
        &mut server,
        "Spammer",
        &spam,
        &english_message("disconnect.spam", &[]),
    );

    // A suggestion request of 32501 units.
    let mut long = body(&Serverbound::CommandSuggestion(CommandSuggestion {
        id: VarInt(1),
        command: text(""),
    }));
    long.pop();
    McString::<40_000>("a".repeat(32_501).into())
        .encode(&mut long)
        .unwrap();
    refused(&mut server, "Long", &[long], "Internal Exception");

    // Nine argument signatures.
    let mut signed = body(&Serverbound::ChatCommandSigned(ChatCommandSigned {
        command: text("list"),
        timestamp: 0,
        salt: 0,
        signatures: List(Vec::new()),
        offset: VarInt(0),
        acknowledged: [0; 3],
        checksum: 0,
    }));
    // The count, before the offset, the 3 bytes and the checksum.
    let count = signed.len() - 6;
    signed[count] = 9;
    refused(&mut server, "Signer", &[signed], "Internal Exception");
    server.stop();
}

#[test]
fn a_player_who_is_no_operator_cannot_stop_the_server() {
    let mut server = Server::start("play-no-stop", SETTINGS);
    let mut client = enter(&server, "Notch");
    until(&mut client, ids::PLAYER_POSITION);
    play(
        &mut client,
        Serverbound::ChatCommand(ChatCommand {
            command: text("stop"),
        }),
    );
    // The join message is a system message too: read on to the refusal.
    let needle = b"command.unknown.command";
    loop {
        let (body, _) = until(&mut client, ids::SYSTEM_CHAT);
        if body.windows(needle.len()).any(|bytes| bytes == needle) {
            break;
        }
    }
    assert!(server.child.try_wait().unwrap().is_none());
    server.stop();
}

#[test]
fn an_operator_stops_the_server_from_the_game() {
    let mut server = Server::start_with("play-op-stop", SETTINGS, &[], |dir| {
        let ops = format!(r#"[{{"uuid":"{}","name":"Notch","level":4}}]"#, uuid());
        std::fs::write(dir.join("ops.json"), ops).unwrap();
    });
    let mut client = enter(&server, "Notch");
    until(&mut client, ids::PLAYER_POSITION);
    play(
        &mut client,
        Serverbound::ChatCommand(ChatCommand {
            command: text("stop"),
        }),
    );
    let stopping = english_message("commands.stop.stopping", &[]);
    let told = english_message("chat.type.admin", &["Notch", &stopping]);
    server.read_until(|line| line.contains(&format!("]: System chat: {told}")));
    while client.next().is_some() {}
    assert_eq!(server.wait(), Some(0));
    let saved = format!("world/players/data/{}.dat", uuid());
    assert!(server.dir.join(saved).is_file());
}

#[test]
fn the_configured_spam_threshold_is_the_one_applied() {
    let settings = format!("{SETTINGS}\ncommand-spam-threshold-seconds=1");
    let mut server = Server::start("play-threshold", &settings);
    // 20 against 20: a single command.
    let list = body(&Serverbound::ChatCommand(ChatCommand {
        command: text("list"),
    }));
    refused(
        &mut server,
        "Once",
        &[list],
        &english_message("disconnect.spam", &[]),
    );
    server.stop();
}

#[test]
fn players_talk_over_the_network() {
    let mut server = Server::start("play-chat", SETTINGS);
    let mut reader = enter(&server, "Reader");
    until(&mut reader, ids::PLAYER_POSITION);
    let mut client = enter(&server, "Notch");
    until(&mut client, ids::PLAYER_POSITION);
    play(
        &mut client,
        Serverbound::ChatAck(ChatAck { offset: VarInt(0) }),
    );
    play(&mut client, chat("h\u{e9} all", [0; 3]));
    let (body, _) = until(&mut reader, ids::PLAYER_CHAT);
    let Ok(Clientbound::PlayerChat(heard)) = Clientbound::decode(&body) else {
        panic!("not a player message");
    };
    assert_eq!((heard.sender.0, &*heard.content.0), (NOTCH, "h\u{e9} all"));
    server.read_until(|line| line.contains("[Not Secure] <Notch> h\u{e9} all"));
    server.stop();
}

fn chat(message: &str, acknowledged: [u8; 3]) -> Serverbound<'_> {
    Serverbound::Chat(Chat {
        message: McString(message.into()),
        timestamp: 0,
        salt: 0,
        signature: None,
        offset: VarInt(0),
        acknowledged,
        checksum: 0,
    })
}

#[test]
fn hostile_chat_packets_put_their_sender_out() {
    let mut server = Server::start("play-chat-hostile", SETTINGS);
    let validation = english_message("multiplayer.disconnect.chat_validation_failed", &[]);
    let moved = body(&Serverbound::ChatAck(ChatAck { offset: VarInt(1) }));
    refused(&mut server, "Ahead", &[moved], &validation);
    refused(
        &mut server,
        "Seen",
        &[body(&chat("a", [1, 0, 0]))],
        &validation,
    );
    let mut sum = body(&chat("a", [0; 3]));
    *sum.last_mut().unwrap() = 2;
    refused(&mut server, "Summed", &[sum], &validation);
    let section = body(&chat("\u{a7}4red", [0; 3]));
    refused(&mut server, "Color", &[section], "Illegal characters");
    let mut long = body(&chat("", [0; 3]));
    long.truncate(1);
    McString::<400>("a".repeat(257).into())
        .encode(&mut long)
        .unwrap();
    refused(&mut server, "Long", &[long], "Internal Exception");
    let spam = vec![body(&chat("a", [0; 3])); 15];
    refused(
        &mut server,
        "Talker",
        &spam,
        &english_message("disconnect.spam", &[]),
    );
    server.stop();
}

/// Made by vanilla's codecs, see `src/network/profile_key/tests.rs`.
const SESSIONS: &str = include_str!("chat_sessions.txt");

fn vector(name: &str) -> Vec<u8> {
    let line = SESSIONS.lines().find_map(|line| line.strip_prefix(name));
    let hex = line.expect("a known vector").trim().as_bytes();
    let byte = |pair: &[u8]| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
    hex.chunks(2).map(byte).collect()
}

/// A `chat_session_update` of a session of the vectors.
fn session(name: &str) -> Vec<u8> {
    let mut body = vec![u8::try_from(serverbound::CHAT_SESSION_UPDATE).unwrap()];
    body.extend(vector(name));
    body
}

/// Reads up to what the player list says of a chat session, and returns it.
fn listed_session(client: &mut Client) -> Vec<u8> {
    loop {
        let (body, _) = until(client, ids::PLAYER_INFO_UPDATE);
        if body[1] == player_info::INITIALIZE_CHAT {
            return body;
        }
    }
}

/// The answer of the services to `line`: the discovery, then `keys`.
fn services(base: &str, line: &str, keys: &str) -> String {
    let discovery = format!(
        r#"{{"discovery":{{"authentication":{{"endpoints":{{"getPublicKeys":{{"uri":"{base}/publickeys"}}}}}}}}}}"#
    );
    match line.starts_with("GET /publickeys ") {
        true => keys.to_owned(),
        false => response(200, &discovery),
    }
}

/// The keys of the services of the vectors.
fn key_set() -> String {
    let key = STANDARD.encode(vector("services"));
    format!(r#"{{"playerCertificateKeys":[{{"publicKey":"{key}"}}]}}"#)
}

/// An offline server, which starts without waiting for its services: each request for the
/// keys gets what `keys` makes.
fn with_services(
    name: &str,
    keys: impl Fn() -> String + Send + Sync + 'static,
) -> (Server, Service) {
    let service = Service::raw(move |base, line| {
        let keys = line.starts_with("GET /publickeys ").then(&keys);
        services(base, line, keys.as_deref().unwrap_or_default())
    });
    let mut command = common::blazerod();
    command.env(DISCOVERY, &service.url);
    let server = Server::spawn(command, Server::directory(name, SETTINGS));
    (server, service)
}

fn send(client: &mut Client, body: &[u8]) {
    let bytes = client.framed(body);
    client.stream.write_all(&bytes).unwrap();
}

/// Until the keys have arrived: a player who sends the session of another is put out, and
/// before that the session is ignored.
fn wait_for_keys(server: &mut Server) {
    for probe in 0.. {
        let name = format!("Probe{probe}");
        let mut client = enter(server, &name);
        until(&mut client, ids::PLAYER_POSITION);
        send(&mut client, &session("late"));
        let ignored = format!("Ignoring chat session from {name} due");
        let lost = format!("{name} lost connection: Invalid signature");
        let line = server.read_until(|line| line.contains(&ignored) || line.contains(&lost));
        if line.contains(&lost) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

#[test]
#[cfg_attr(not(debug_assertions), ignore = "a release build takes no stand-in")]
fn a_verified_chat_session_is_listed_to_everyone() {
    let (mut server, _service) = with_services("play-session", || response(200, &key_set()));
    wait_for_keys(&mut server);
    let mut watcher = enter(&server, "Watcher");
    until(&mut watcher, ids::PLAYER_POSITION);
    let mut client = enter(&server, "Notch");
    until(&mut client, ids::PLAYER_POSITION);
    // `INITIALIZE_CHAT` alone, one player, a session present.
    let mut listed = vec![u8::try_from(ids::PLAYER_INFO_UPDATE).unwrap(), 2, 1];
    listed.extend(NOTCH.to_be_bytes());
    listed.push(1);
    let late = [listed, vector("late")].concat();

    // A key which expires later replaces the one listed.
    send(&mut client, &session("early"));
    let early = listed_session(&mut client);
    assert_eq!(listed_session(&mut watcher), early);
    send(&mut client, &session("late"));
    assert_eq!(listed_session(&mut client), late);
    assert_eq!(listed_session(&mut watcher), late);

    // Who joins then is told of it, among the players present.
    let mut newcomer = enter(&server, "Newcomer");
    let present = loop {
        let (body, _) = until(&mut newcomer, ids::PLAYER_INFO_UPDATE);
        if body[2] > 1 {
            break body;
        }
    };
    let session_bytes = vector("late");
    assert!(
        present
            .windows(session_bytes.len())
            .any(|w| w == session_bytes)
    );

    // The same key again changes nothing; one which expires earlier is refused.
    send(&mut client, &session("late"));
    let command = text("list");
    play(
        &mut client,
        Serverbound::ChatCommand(ChatCommand { command }),
    );
    // Up to the answer of `list`, past the messages of who joined.
    let answer = b"commands.list.players";
    loop {
        let body = client.packet();
        if id_of(&body) == ids::SYSTEM_CHAT && body.windows(answer.len()).any(|w| w == answer) {
            break;
        }
        let listed = id_of(&body) == ids::PLAYER_INFO_UPDATE;
        let again = listed && body[1] == player_info::INITIALIZE_CHAT;
        assert!(!again, "listed a second time");
    }
    send(&mut client, &session("early"));
    let last = std::iter::from_fn(|| client.next())
        .last()
        .expect("no word");
    let reason = b"multiplayer.disconnect.expired_public_key";
    assert!(last.windows(reason.len()).any(|w| w == reason), "{last:?}");
    let line = server.read_until(|line| line.contains("Notch lost connection: "));
    assert!(
        line.lines()
            .last()
            .unwrap()
            .contains("Expired profile public key"),
        "{line}"
    );
    server.stop();
}

#[test]
#[cfg_attr(not(debug_assertions), ignore = "a release build takes no stand-in")]
fn chat_sessions_are_checked_before_they_are_listed() {
    let (mut server, _service) =
        with_services("play-session-refused", || response(200, &key_set()));
    wait_for_keys(&mut server);
    let refusal = "Invalid signature for profile public key";
    // Signed for Notch, sent by another.
    refused(&mut server, "Thief", &[session("late")], refusal);
    // The last byte is the signature's.
    let mut forged = session("late");
    *forged.last_mut().unwrap() ^= 1;
    refused(&mut server, "Notch", &[forged], refusal);

    // An expired key passes, and is listed as no session.
    let mut client = enter(&server, "Notch");
    until(&mut client, ids::PLAYER_POSITION);
    send(&mut client, &session("past"));
    let listed = listed_session(&mut client);
    assert_eq!(listed.len(), 3 + 16 + 1);
    assert_eq!(listed.last(), Some(&0));
    server.stop();
}

/// Whether the services hang, answer with an error or answer nonsense, players stay, and
/// are kept alive.
#[test]
#[cfg_attr(not(debug_assertions), ignore = "a release build takes no stand-in")]
fn services_which_fail_keep_no_player_waiting() {
    let answers = [
        String::new(),
        response(500, "{}"),
        response(200, "not json"),
        response(200, r#"{"playerCertificateKeys":[{"publicKey":"?"}]}"#),
    ];
    let cases: Vec<_> = answers
        .into_iter()
        .enumerate()
        .map(|(i, answer)| {
            std::thread::spawn(move || {
                let name = format!("play-services-{i}");
                let (mut server, _service) = with_services(&name, move || answer.clone());
                let mut client = enter(&server, "Notch");
                until(&mut client, ids::PLAYER_POSITION);
                send(&mut client, &session("late"));
                let ignored = "Ignoring chat session from Notch due to missing Services public key";
                server.read_until(|line| line.contains(ignored));
                // The next keep alive, fifteen seconds on: answered, and the player is heard.
                let (body, _) = until(&mut client, ids::KEEP_ALIVE);
                let id = i64::decode(&mut Reader::new(&body[1..])).unwrap();
                play(&mut client, Serverbound::KeepAlive(KeepAlive { id }));
                list(&mut client);
                server.stop();
            })
        })
        .collect();
    for case in cases {
        case.join().unwrap();
    }
}

fn list(client: &mut Client) {
    let command = text("list");
    play(client, Serverbound::ChatCommand(ChatCommand { command }));
    until(client, ids::SYSTEM_CHAT);
}

#[test]
#[cfg_attr(not(debug_assertions), ignore = "a release build takes no stand-in")]
fn keys_which_come_late_are_used_from_then_on() {
    let (mut server, service) = with_services("play-services-late", || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        response(200, &key_set())
    });
    let mut client = enter(&server, "Notch");
    until(&mut client, ids::PLAYER_POSITION);
    send(&mut client, &session("late"));
    list(&mut client);
    server.read_until(|line| {
        line.contains("Ignoring chat session from Notch due to missing Services public key")
    });
    wait_for_keys(&mut server);
    send(&mut client, &session("late"));
    listed_session(&mut client);
    // Asked for once, and never on behalf of a player.
    let asked = service.requests.lock().unwrap();
    assert_eq!(asked.len(), 2, "{asked:?}");
    drop(asked);
    server.stop();
}

#[test]
fn the_configured_chat_spam_threshold_is_the_one_applied() {
    let settings = format!("{SETTINGS}\nchat-spam-threshold-seconds=1");
    let mut server = Server::start("play-chat-threshold", &settings);
    // 20 against 20: a single message.
    let message = body(&chat("a", [0; 3]));
    refused(
        &mut server,
        "Once",
        &[message],
        &english_message("disconnect.spam", &[]),
    );
    server.stop();
}
