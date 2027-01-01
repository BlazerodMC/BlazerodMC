//! A player goes to the Nether by command, builds there, the server stops and starts again,
//! they log in there, go back, and what they built and carry is where it was.

use std::collections::VecDeque;
use std::io::Write;
use std::sync::PoisonError;
use std::time::{Duration, Instant};

use blazerod_protocol::common::KeepAlive;
use blazerod_protocol::configuration;
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::play::serverbound::{ChatCommand, ChunkBatchReceived};
use blazerod_protocol::play::{Clientbound, Serverbound};
use blazerod_protocol::{Decode, McString, Reader, VarInt};
use blazerod_text::english_message;

use super::common::client::{
    Client, assert_finish, assert_start, assert_synchronized, client_information, known, packs,
};
use super::common::{self, Server, Tail};

const SETTINGS: &str = "server-ip=127.0.0.1\nserver-port=0\nonline-mode=false\nwhite-list=false\n\
     level-type=normal\nlevel-seed=1\nexperimental-noise-terrain=true\ngamemode=spectator\n\
     difficulty=peaceful\nview-distance=2\nsimulation-distance=2";

/// Into the game, and where the login says the player is.
fn enter(server: &Server) -> (Client, String) {
    let mut client = Client::join_as(server, "Notch", Some(256), ClientIntent::Login);
    let patience = Some(Duration::from_secs(60));
    client.stream.set_read_timeout(patience).unwrap();
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_synchronized(&mut client, true);
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        assert!(Instant::now() < deadline, "the spawn is never prepared");
        let body = client.packet();
        let Ok(configuration::Clientbound::KeepAlive(alive)) =
            configuration::Clientbound::decode(&body)
        else {
            assert_finish(&body);
            break;
        };
        let answer = KeepAlive { id: alive.id };
        client.send(configuration::Serverbound::KeepAlive(answer));
    }
    let finish = super::common::client::finish();
    client.send(finish);
    let login = until(
        &mut client,
        ("the login", &server.tail),
        |packet| match packet {
            Clientbound::Login(login) => Some(login.spawn.dimension.as_str().to_owned()),
            _ => None,
        },
    );
    (client, login)
}

fn play(client: &mut Client, packet: Serverbound) {
    let bytes = client.encode(&packet);
    client.stream.write_all(&bytes).unwrap();
}

/// What a wait which never ends says: what for, the last packets and the server's last lines.
fn gave_up(what: &str, packets: &VecDeque<String>, tail: &Tail) -> ! {
    let tail = tail.lock().unwrap_or_else(PoisonError::into_inner);
    let lines: Vec<&str> = tail.iter().map(String::as_str).collect();
    let packets: Vec<&str> = packets.iter().map(String::as_str).collect();
    panic!(
        "{what} never comes.\nThe last packets:\n{}\nThe server said:\n{}",
        packets.join("\n"),
        lines.join("\n")
    );
}

/// Reads, answering what keeps the connection and its chunks coming, until `found` finds.
fn until<T>(
    client: &mut Client,
    (what, tail): (&str, &Tail),
    mut found: impl FnMut(&Clientbound) -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(180);
    let mut last = VecDeque::new();
    loop {
        if Instant::now() >= deadline {
            gave_up(what, &last, tail);
        }
        let body = client.packet();
        let Ok(packet) = Clientbound::decode(&body) else {
            continue;
        };
        if last.len() == 12 {
            last.pop_front();
        }
        last.push_back(format!("{packet:?}").chars().take(120).collect());
        match &packet {
            Clientbound::KeepAlive(alive) => {
                let answer = KeepAlive { id: alive.id };
                play(client, Serverbound::KeepAlive(answer));
            }
            Clientbound::ChunkBatchFinished(_) => {
                let received = ChunkBatchReceived {
                    desired_chunks_per_tick: 25.0,
                };
                play(client, Serverbound::ChunkBatchReceived(received));
            }
            _ => {}
        }
        if let Some(found) = found(&packet) {
            return found;
        }
    }
}

/// Until the chunk at the origin has been sent.
fn chunk_at_origin(client: &mut Client) {
    let id = blazerod_data::packets::play::clientbound::LEVEL_CHUNK_WITH_LIGHT;
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        assert!(Instant::now() < deadline, "the chunk never comes");
        let body = client.packet();
        let mut reader = Reader::new(&body);
        if VarInt::decode(&mut reader).unwrap().0 == id {
            let x = i32::decode(&mut reader).unwrap();
            let z = i32::decode(&mut reader).unwrap();
            if (x, z) == (0, 0) {
                return;
            }
            continue;
        }
        if let Ok(Clientbound::KeepAlive(alive)) = Clientbound::decode(&body) {
            let answer = KeepAlive { id: alive.id };
            play(client, Serverbound::KeepAlive(answer));
        } else if let Ok(Clientbound::ChunkBatchFinished(_)) = Clientbound::decode(&body) {
            let received = ChunkBatchReceived {
                desired_chunks_per_tick: 25.0,
            };
            play(client, Serverbound::ChunkBatchReceived(received));
        }
    }
}

fn command(client: &mut Client, line: &str) {
    let command = ChatCommand {
        command: McString(line.into()),
    };
    play(client, Serverbound::ChatCommand(command));
}

/// Goes to `(8, y, 8)` of the dimension, and waits for the chunk there.
fn go(server: &Server, client: &mut Client, dimension: &str, y: i32) {
    command(
        client,
        &format!("execute in {dimension} run tp @s 8.5 {y} 8.5"),
    );
    let what = format!("the respawn in {dimension}");
    until(client, (&what, &server.tail), |packet| {
        matches!(packet, Clientbound::Respawn(_)).then_some(())
    });
    chunk_at_origin(client);
}

/// What `clear` counts of the diamonds, and that no block of gold is said wrongly.
fn diamonds(server: &mut Server, client: &mut Client) {
    command(client, "clear @s minecraft:diamond 0");
    let counted = english_message("commands.clear.test.single", &["5", "Notch"]);
    server.read_until(|line| line.contains(&counted));
}

/// Says `word` if the block of gold is there, then that it has looked: the lines said.
fn gold(server: &mut Server, client: &mut Client, word: &str) -> String {
    command(
        client,
        &format!("execute if block 8 99 8 minecraft:gold_block run say {word}"),
    );
    command(client, "say looked");
    server.read_until(|line| line.contains("[Notch] looked"))
}

fn start(dir: common::Scratch) -> Server {
    let mut command = common::blazerod();
    // The Nether is not open to players yet.
    command.env("BLAZEROD_TEST_NETHER", "1");
    Server::spawn(command, dir)
}

#[test]
fn what_a_player_builds_and_carries_in_the_nether_is_kept_and_they_come_back() {
    let _alone = common::alone();
    let dir = Server::directory("nether-there-and-back", SETTINGS);
    std::fs::write(dir.join("server.properties"), SETTINGS).unwrap();
    let ops = r#"[{"uuid":"b50ad385-829d-3141-a216-7e7d7539ba7f","name":"Notch","level":4}]"#;
    std::fs::write(dir.join("ops.json"), ops).unwrap();

    let mut first = start(dir);
    let (mut client, at) = enter(&first);
    assert_eq!(at, "minecraft:overworld");
    // Whose spawn may be anywhere: where they are sent is not waited for.
    command(&mut client, "give @s minecraft:diamond 5");
    go(&first, &mut client, "minecraft:the_nether", 100);
    command(&mut client, "setblock 8 99 8 minecraft:gold_block");
    let placed = english_message("commands.setblock.success", &["8", "99", "8"]);
    first.read_until(|line| line.contains(&placed));
    first.stop();

    let mut second = start(first.dir.clone());
    let (mut client, at) = enter(&second);
    assert_eq!(at, "minecraft:the_nether");
    chunk_at_origin(&mut client);
    let said = gold(&mut second, &mut client, "kept");
    assert!(said.contains("[Notch] kept"), "{said}");
    diamonds(&mut second, &mut client);
    go(&second, &mut client, "minecraft:overworld", 100);
    let said = gold(&mut second, &mut client, "astray");
    assert!(!said.contains("[Notch] astray"), "{said}");
    diamonds(&mut second, &mut client);
    second.stop();

    let nether = second.dir.join("world/dimensions/minecraft/the_nether");
    assert!(nether.join("region/r.0.0.mca").exists());
}

/// The position told to the player by the next `player_position`.
fn position(server: &Server, client: &mut Client) -> [f64; 3] {
    until(
        client,
        ("a position", &server.tail),
        |packet| match packet {
            Clientbound::PlayerPosition(moved) => {
                Some([moved.position.x, moved.position.y, moved.position.z])
            }
            _ => None,
        },
    )
}

/// Reads for `seconds`, for the server to get on.
fn pass(server: &Server, client: &mut Client, seconds: u64) {
    let started = Instant::now();
    until(client, ("the next packet", &server.tail), |_| {
        (started.elapsed() >= Duration::from_secs(seconds)).then_some(())
    });
}

fn tp(server: &Server, client: &mut Client, [x, y, z]: [f64; 3]) -> [f64; 3] {
    command(client, &format!("tp @s {x} {y} {z}"));
    position(server, client)
}

/// Where the player is put once the portal they stand in has taken them to `dimension`.
fn through(server: &Server, client: &mut Client, dimension: &str) -> [f64; 3] {
    let what = format!("the portal to {dimension}");
    until(client, (&what, &server.tail), |packet| match packet {
        Clientbound::Respawn(respawn) => {
            (respawn.spawn.dimension.as_str() == dimension).then_some(())
        }
        _ => None,
    });
    position(server, client)
}

/// Steps into the portal at `at` from beside it, and goes where it leads.
fn step_in(server: &Server, client: &mut Client, at: [f64; 3], dimension: &str) -> [f64; 3] {
    tp(server, client, [at[0], at[1], at[2] + 3.0]);
    // Longer than the cooldown.
    pass(server, client, 2);
    command(client, &format!("tp @s {} {} {}", at[0], at[1], at[2]));
    through(server, client, dimension)
}

fn near(found: [f64; 3], wanted: [f64; 3]) -> bool {
    found.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1.5)
}

/// A player lights a portal and goes through; from the other side they come back to it, once
/// after going far enough for its chunks to be unloaded and once after a restart, and are
/// never given a second portal.
#[test]
fn through_a_portal_and_back_a_player_arrives_where_they_left() {
    let _alone = common::alone();
    let settings = SETTINGS.replace("gamemode=spectator", "gamemode=creative");
    let dir = Server::directory("nether-portals", &settings);
    std::fs::write(dir.join("server.properties"), &settings).unwrap();
    let ops = r#"[{"uuid":"b50ad385-829d-3141-a216-7e7d7539ba7f","name":"Notch","level":4}]"#;
    std::fs::write(dir.join("ops.json"), ops).unwrap();

    let mut first = start(dir);
    let (mut client, _) = enter(&first);
    // In the air, far from the spawn: a second portal would be elsewhere, on the ground.
    tp(&first, &mut client, [1000.5, 150.0, 1004.5]);
    pass(&first, &mut client, 20);
    command(&mut client, "fill 999 149 1000 1002 153 1000 obsidian");
    command(&mut client, "fill 1000 150 1000 1001 152 1000 air");
    command(&mut client, "setblock 1000 150 1000 fire");
    let placed = english_message("commands.setblock.success", &["1000", "150", "1000"]);
    first.read_until(|line| line.contains(&placed));
    let overworld = [1001.0, 150.0, 1000.5];
    command(&mut client, "tp @s 1001 150 1000.5");
    let nether = through(&first, &mut client, "minecraft:the_nether");

    // Far from it, until the ticket of the crossing has run out.
    tp(
        &first,
        &mut client,
        [nether[0] + 200.0, nether[1], nether[2]],
    );
    pass(&first, &mut client, 25);
    let back = step_in(&first, &mut client, nether, "minecraft:overworld");
    assert!(near(back, overworld), "{back:?}");

    let again = step_in(&first, &mut client, overworld, "minecraft:the_nether");
    assert!(near(again, nether), "{again:?}, not {nether:?}");
    first.stop();
    // As in a world made elsewhere: the Overworld's chunks with no record of their points.
    let pois = first.dir.join("world/dimensions/minecraft/overworld/poi");
    std::fs::remove_dir_all(pois).unwrap();

    let mut second = start(first.dir.clone());
    let (mut client, at) = enter(&second);
    assert_eq!(at, "minecraft:the_nether");
    position(&second, &mut client);
    pass(&second, &mut client, 10);
    let back = step_in(&second, &mut client, nether, "minecraft:overworld");
    assert!(near(back, overworld), "{back:?}");
    second.stop();
}

/// The End, which a debug build may be told to open before it is whole: its land is sent, and
/// who was saved there logs in there again.
#[test]
fn a_player_goes_to_the_end_and_is_kept_there() {
    let _alone = common::alone();
    let dir = Server::directory("end-there-and-back", SETTINGS);
    std::fs::write(dir.join("server.properties"), SETTINGS).unwrap();
    let ops = r#"[{"uuid":"b50ad385-829d-3141-a216-7e7d7539ba7f","name":"Notch","level":4}]"#;
    std::fs::write(dir.join("ops.json"), ops).unwrap();
    let open = |dir| {
        let mut command = common::blazerod();
        command.env("BLAZEROD_TEST_END", "1");
        Server::spawn(command, dir)
    };

    let mut first = open(dir);
    let (mut client, _) = enter(&first);
    go(&first, &mut client, "minecraft:the_end", 100);
    first.stop();

    let mut second = open(first.dir.clone());
    let (mut client, at) = enter(&second);
    assert_eq!(at, "minecraft:the_end");
    chunk_at_origin(&mut client);
    second.stop();
    let end = second.dir.join("world/dimensions/minecraft/the_end");
    assert!(end.join("region/r.0.0.mca").exists());
}
