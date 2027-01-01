//! What an administrator sets in `server.properties` and on the command line, as a client and
//! the machine see it, on the running binary.

use crate::common;
use blazerod_text::english_message;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr};
use std::time::{Duration, Instant};

use blazerod_bot::{Bot, Local};
use blazerod_data::packets::play::clientbound as ids;
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::play::clientbound::{ChangeDifficulty, Difficulty, GameType, Login};
use blazerod_protocol::play::serverbound::{ClientTickEnd, MovePlayerPos, MovementFlags};
use blazerod_protocol::play::{Clientbound, Serverbound, Vec3};
use blazerod_protocol::{FrameDecoder, status};
use blazerod_world::save::{self, WorldDir};

use crate::common::client::{Client, assert_registries, assert_start, client_information, finish};
use crate::common::client::{known, packs};
use crate::common::{Server, frame, intention, read_to_close};

const SETTINGS: &str = "online-mode=false\nview-distance=2";

/// Enters as `Notch` and reads the two first packets which say what the settings are.
fn enter(server: &Server) -> (Client, Login, ChangeDifficulty) {
    let mut client = Client::join_as(server, "Notch", Some(256), ClientIntent::Login);
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client.send(finish());
    let (mut login, mut difficulty) = (None, None);
    while difficulty.is_none() {
        let body = client.packet();
        let id = i32::from(body[0]);
        if id != ids::LOGIN && id != ids::CHANGE_DIFFICULTY {
            continue;
        }
        match Clientbound::decode(&body) {
            Ok(Clientbound::Login(packet)) => login = Some(packet),
            Ok(Clientbound::ChangeDifficulty(packet)) => difficulty = Some(packet),
            other => panic!("not decoded: {other:?}"),
        }
    }
    (client, login.unwrap(), difficulty.unwrap())
}

/// Leaves, once the server has saved the player.
fn leave(server: &mut Server, mut client: Client) {
    client.stream.shutdown(Shutdown::Write).unwrap();
    read_to_close(&mut client.stream);
    server
        .read_until(|line| line.contains(&english_message("multiplayer.player.left", &["Notch"])));
}

/// The server of `first`, stopped, started again on its directory with other `settings`.
fn restart(first: &mut Server, settings: &str) -> Server {
    first.stop();
    let settings = format!(
        "server-ip=127.0.0.1\nserver-port=0\nlevel-type=flat\nwhite-list=false\n\
         {SETTINGS}\n{settings}"
    );
    std::fs::write(first.dir.join("server.properties"), settings).unwrap();
    let command = common::blazerod();
    Server::spawn(command, first.dir.clone())
}

fn status_json(server: &Server) -> String {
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
        assert!(length > 0, "closed");
        decoder.push(&buffer[..length]);
    };
    let Ok(status::Clientbound::StatusResponse(response)) = status::Clientbound::decode(&body)
    else {
        panic!("not a status response");
    };
    response.json.0.into_owned()
}

#[test]
fn gamemode_applies_to_newcomers_and_force_gamemode_to_everyone() {
    let settings = format!("{SETTINGS}\ngamemode=creative");
    let mut first = Server::start("gamemode", &settings);
    let (client, login, _) = enter(&first);
    assert_eq!(login.spawn.game_type, GameType::Creative);
    leave(&mut first, client);

    // The saved mode wins over the one of the server, unless it is forced.
    let mut second = restart(&mut first, "gamemode=adventure");
    let (client, login, _) = enter(&second);
    assert_eq!(login.spawn.game_type, GameType::Creative);
    leave(&mut second, client);
    let mut third = restart(&mut second, "gamemode=adventure\nforce-gamemode=true");
    let (client, login, _) = enter(&third);
    assert_eq!(login.spawn.game_type, GameType::Adventure);
    leave(&mut third, client);
    third.stop();
}

#[test]
fn difficulty_is_that_of_the_settings_and_hardcore_that_of_the_world() {
    let settings = format!("{SETTINGS}\ndifficulty=peaceful");
    let mut first = Server::start("difficulty", &settings);
    let (client, login, difficulty) = enter(&first);
    assert!(!login.hardcore);
    assert_eq!(difficulty.difficulty, Difficulty::Peaceful);
    assert!(!difficulty.locked);
    leave(&mut first, client);

    // `hardcore` only makes new worlds: this one stays what it is.
    let mut second = restart(&mut first, "difficulty=normal\nhardcore=true");
    let (client, login, difficulty) = enter(&second);
    assert!(!login.hardcore);
    assert_eq!(difficulty.difficulty, Difficulty::Normal);
    leave(&mut second, client);
    second.stop();

    let settings = format!("{SETTINGS}\nhardcore=true\ndifficulty=peaceful");
    let mut hard = Server::start("hardcore", &settings);
    let (client, login, difficulty) = enter(&hard);
    assert!(login.hardcore);
    assert_eq!(difficulty.difficulty, Difficulty::Hard);
    leave(&mut hard, client);
    let mut later = restart(&mut hard, "difficulty=easy");
    let (client, login, difficulty) = enter(&later);
    assert!(login.hardcore);
    assert_eq!(difficulty.difficulty, Difficulty::Hard);
    leave(&mut later, client);
    later.stop();
}

#[test]
fn level_name_and_max_players_reach_the_world_and_the_client() {
    let settings = format!("{SETTINGS}\nlevel-name=named\nmax-players=7\nsimulation-distance=3");
    let mut server = Server::start("level-name", &settings);
    assert!(status_json(&server).contains(r#""max":7"#));
    let (client, login, _) = enter(&server);
    assert_eq!(login.max_players.0, 7);
    assert_eq!(login.chunk_radius.0, 2);
    assert_eq!(login.simulation_distance.0, 3);
    leave(&mut server, client);
    server.stop();
    assert!(!server.dir.join("world").exists());
    let world = WorldDir::open(server.dir.join("named")).unwrap();
    let level: save::LevelData = world.load_level().unwrap().unwrap().value;
    assert_eq!(level.name, "named");
}

#[test]
fn hide_online_players_keeps_the_count_and_drops_the_names() {
    for hidden in [false, true] {
        let settings = format!("{SETTINGS}\nhide-online-players={hidden}");
        let server = Server::start(&format!("hidden-{hidden}"), &settings);
        let (_client, ..) = enter(&server);
        let deadline = std::time::Instant::now() + common::PATIENCE;
        let json = loop {
            let json = status_json(&server);
            if json.contains(r#""online":1"#) {
                break json;
            }
            assert!(std::time::Instant::now() < deadline, "{json}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(json.contains(r#""name":"Notch""#), !hidden, "{json}");
    }
}

/// Runs to its end in a new directory, without any file.
fn run_once(name: &str, args: &[&str]) -> (common::Scratch, std::process::Output) {
    let dir = common::temp_dir(name);
    let output = common::blazerod()
        .args(args)
        .current_dir(&dir)
        .output()
        .unwrap();
    (dir, output)
}

#[test]
fn help_prints_the_options_and_does_nothing_else() {
    let (dir, output) = run_once("help", &["--help", "--pidFile", "pid"]);
    assert_eq!(output.status.code(), Some(0));
    let help = String::from_utf8_lossy(&output.stderr);
    for option in [
        "--nogui",
        "--port",
        "--universe",
        "--world",
        "--serverId",
        "--pidFile",
    ] {
        assert!(help.contains(option), "{option}: {help}");
    }
    assert!(!dir.join("pid").exists() && !dir.join("server.properties").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pid_file_holds_the_process_id_even_without_the_eula() {
    let server = Server::start_with("pid", "", &["--pidFile", "server.pid"], |_| {});
    let written = std::fs::read_to_string(server.dir.join("server.pid")).unwrap();
    assert_eq!(written, server.child.id().to_string());

    let (dir, output) = run_once("pid-refused", &["--pidFile=server.pid"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(dir.join("server.pid").exists() && !dir.join("world").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nogui_and_server_id_are_taken_without_a_warning() {
    let args = ["--nogui", "nogui", "--serverId", "lobby-1"];
    let mut server = Server::start_with("nogui", "", &args, |_| {});
    assert!(server.port != 0, "{}", server.startup);
    assert!(
        !server.startup.contains("not supported"),
        "{}",
        server.startup
    );
    server.stop();
}

/// A loaded bot, then lifted ten blocks where it stays, at most `ticks` ticks.
fn hover(server: &Server, ticks: u32) -> Result<(), String> {
    let address = SocketAddr::from(([127, 0, 0, 1], server.port));
    let mut bot = Bot::join(Local::new(address).unwrap(), "Alice", false)?;
    let tick = |bot: &mut Bot| {
        bot.pump(Instant::now() + Duration::from_millis(50))?;
        bot.play(Serverbound::ClientTickEnd(ClientTickEnd {}))
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    while !bot.loaded {
        assert!(Instant::now() < deadline, "never loaded");
        bot.pump(Instant::now() + Duration::from_millis(50))?;
    }
    for _ in 0..20 {
        tick(&mut bot)?;
    }
    let ground = bot.position.expect("placed");
    let position = Vec3 {
        y: ground.y + 9.0,
        ..ground
    };
    for _ in 0..ticks {
        let flags = MovementFlags {
            on_ground: false,
            horizontal_collision: false,
        };
        bot.play(Serverbound::MovePlayerPos(MovePlayerPos {
            position,
            flags,
        }))?;
        tick(&mut bot)?;
    }
    bot.leave()
}

#[test]
fn a_bot_that_hovers_is_put_out_unless_allow_flight() {
    let settings = format!("{SETTINGS}\ngamemode=survival");
    let mut server = Server::start("allow-flight", &settings);
    let error = hover(&server, 300).expect_err("never put out");
    assert!(error.contains("multiplayer.disconnect.flying"), "{error}");
    server.read_until(|line| line.contains("Alice was kicked for floating too long!"));
    server
        .read_until(|line| line.contains(&english_message("multiplayer.player.left", &["Alice"])));
    let mut server = restart(&mut server, "gamemode=survival\nallow-flight=true");
    hover(&server, 120).unwrap();
    server.stop();
}

#[test]
fn a_setting_without_effect_is_said_once_at_the_start() {
    let settings = format!(
        "{SETTINGS}\nspawn-protection=5\nfunction-permission-level=4\nmanagement-server-enabled=true"
    );
    let mut server = Server::start("no-effect", &settings);
    let output = &server.startup;
    let said = |key: &str| {
        output
            .matches(&format!("server.properties: `{key}`"))
            .count()
    };
    assert_eq!(
        (
            said("function-permission-level"),
            said("management-server-enabled")
        ),
        (1, 1)
    );
    assert_eq!(
        output.matches("server.properties: `").count(),
        2,
        "{output}"
    );
    server.stop();
}

/// `stop` typed in the console, with an operator in the world: what they are told.
fn told_of_a_console_stop(inform: bool) -> String {
    let settings = format!("{SETTINGS}\nbroadcast-console-to-ops={inform}");
    let dir = Server::directory(&format!("inform-{inform}"), &settings);
    let ops = r#"[{"uuid":"b50ad385-829d-3141-a216-7e7d7539ba7f","name":"Notch","level":4}]"#;
    std::fs::write(dir.join("ops.json"), ops).unwrap();
    let mut server = Server::spawn(common::blazerod(), dir);
    let (mut client, _, _) = enter(&server);
    server.read_until(|line| {
        line.contains(&english_message("multiplayer.player.joined", &["Notch"]))
    });
    server
        .child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"stop\n")
        .unwrap();
    let mut told = String::new();
    loop {
        let body = client.packet();
        let id = i32::from(body[0]);
        if id == ids::SYSTEM_CHAT || id == ids::DISCONNECT {
            told += &String::from_utf8_lossy(&body);
        }
        if id == ids::DISCONNECT {
            break;
        }
    }
    assert_eq!(server.wait(), Some(0));
    told
}

#[test]
fn a_console_command_reaches_the_operators_unless_they_are_not_to_be_told() {
    let told = told_of_a_console_stop(true);
    let admin = told.find("chat.type.admin").expect(&told);
    assert!(
        told.find("multiplayer.disconnect.server_shutdown") > Some(admin),
        "{told}"
    );
    let quiet = told_of_a_console_stop(false);
    assert!(!quiet.contains("chat.type.admin"), "{quiet}");
    assert!(
        quiet.contains("multiplayer.disconnect.server_shutdown"),
        "{quiet}"
    );
}
