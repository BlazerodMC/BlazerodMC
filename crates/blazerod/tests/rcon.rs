//! The remote console, end to end: the binary and a client of our own.

use blazerod_text::english_message;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};

use crate::common::free_port::free_port;
use crate::common::{PATIENCE, Server};

/// Sends a packet and returns the id and body of the answer.
fn ask(stream: &mut TcpStream, id: i32, kind: i32, body: &str) -> (i32, String) {
    let mut packet = Vec::new();
    for number in [body.len() as i32 + 10, id, kind] {
        packet.extend(number.to_le_bytes());
    }
    packet.extend(body.as_bytes());
    packet.extend([0, 0]);
    stream.write_all(&packet).unwrap();
    let mut length = [0; 4];
    stream.read_exact(&mut length).unwrap();
    let mut rest = vec![0; i32::from_le_bytes(length) as usize];
    stream.read_exact(&mut rest).unwrap();
    let id = i32::from_le_bytes(*rest.first_chunk().unwrap());
    (
        id,
        String::from_utf8(rest[8..rest.len() - 2].to_vec()).unwrap(),
    )
}

#[test]
fn a_password_opens_the_console_and_never_reaches_the_log() {
    let port = free_port();
    let password = "correct-horse-battery";
    // Not the console's setting: RCON has its own.
    let settings = format!(
        "enable-rcon=true\nrcon.port={port}\nrcon.password={password}\nbroadcast-console-to-ops=false\nonline-mode=false"
    );
    let mut server = Server::start("rcon", &settings);
    for line in [
        "Starting remote control listener",
        "Thread RCON Listener started",
        &format!("RCON running on 127.0.0.1:{port}"),
    ] {
        assert!(server.startup.contains(line), "{}", server.startup);
    }
    let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    client.set_read_timeout(Some(PATIENCE)).unwrap();
    assert_eq!(ask(&mut client, 1, 3, "not-the-password").0, -1);
    assert_eq!(ask(&mut client, 2, 3, password), (2, String::new()));
    let list = english_message("commands.list.players", &["0", "20", ""]);
    assert_eq!(ask(&mut client, 3, 2, "/list"), (3, list.to_owned()));
    // What the console and RCON need no operator for: one is made here.
    for (command, told) in [
        (
            "whitelist add Notch",
            english_message("commands.whitelist.add.success", &["Notch"]),
        ),
        (
            "/whitelist on",
            english_message("commands.whitelist.enabled", &[]),
        ),
        (
            "op Notch",
            english_message("commands.op.success", &["Notch"]),
        ),
        (
            "whitelist list",
            english_message("commands.whitelist.list", &["1", "Notch"]),
        ),
        (
            "ban Alex",
            english_message(
                "commands.ban.success",
                &[
                    "Alex",
                    &english_message("multiplayer.disconnect.banned.reason.default", &[]),
                ],
            ),
        ),
        (
            "save-all flush",
            format!(
                "{}{}",
                english_message("commands.save.saving", &[]),
                english_message("commands.save.success", &[])
            ),
        ),
    ] {
        assert_eq!(ask(&mut client, 6, 2, command), (6, told.to_owned()));
    }
    assert_eq!(ask(&mut client, 4, 2, "say hello"), (4, String::new()));
    let mut output = server.read_until(|line| line.contains("[Not Secure] [Rcon] hello"));
    // The answer is sent before the server goes.
    assert_eq!(
        ask(&mut client, 5, 2, "stop"),
        (5, english_message("commands.stop.stopping", &[]).to_owned())
    );
    output += &server.read_until(|line| line.contains("Thread RCON Listener stopped"));
    assert_eq!(server.wait(), Some(0));
    let written = |file: &str| std::fs::read_to_string(server.dir.join(file)).unwrap();
    for list in ["ops.json", "whitelist.json"] {
        assert!(
            written(list).contains("\"name\": \"Notch\""),
            "{}",
            written(list)
        );
    }
    assert!(written("banned-players.json").contains("\"name\": \"Alex\""));
    assert!(written("server.properties").contains("white-list=true"));
    output += &server.startup;
    output += &std::fs::read_to_string(server.dir.join("logs/latest.log")).unwrap();
    assert!(
        output.contains(&format!(
            "System chat: [Rcon: {}]",
            english_message("commands.stop.stopping", &[])
        )),
        "{output}"
    );
    for secret in [password, "not-the-password"] {
        assert!(!output.contains(secret), "{output}");
    }
}

#[test]
fn rcon_is_off_by_default_and_without_a_password() {
    for (name, settings, told) in [
        ("rcon-off", "rcon.password=secret", None),
        (
            "rcon-no-password",
            "enable-rcon=true",
            Some("No rcon password set in server.properties, rcon disabled!"),
        ),
    ] {
        let port = free_port();
        let mut server = Server::start(name, &format!("rcon.port={port}\n{settings}"));
        match told {
            Some(line) => assert!(server.startup.contains(line), "{}", server.startup),
            None => assert!(
                !server.startup.contains("remote control"),
                "{}",
                server.startup
            ),
        }
        TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
        server.stop();
    }
}

#[test]
fn operators_do_not_hear_of_rcon_when_it_is_not_broadcast() {
    let port = free_port();
    let settings = format!(
        "enable-rcon=true\nrcon.port={port}\nrcon.password=secret\nbroadcast-rcon-to-ops=false"
    );
    let mut server = Server::start("rcon-quiet", &settings);
    let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    client.set_read_timeout(Some(PATIENCE)).unwrap();
    assert_eq!(ask(&mut client, 1, 3, "secret").0, 1);
    assert_eq!(
        ask(&mut client, 2, 2, "stop").1,
        english_message("commands.stop.stopping", &[])
    );
    let output = server.read_until(|line| line.contains("Thread RCON Listener stopped"));
    assert_eq!(server.wait(), Some(0));
    assert!(!output.contains("[Rcon: "), "{output}");
}
