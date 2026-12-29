//! The query protocol, end to end: the binary, a player and a monitoring tool.

use blazerod_text::english_message;
use std::io::Write;
use std::net::{Ipv4Addr, UdpSocket};
use std::thread::sleep;
use std::time::Duration;

use blazerod_protocol::handshake::ClientIntent;

use crate::common::client::{Client, assert_registries, assert_start, client_information, finish};
use crate::common::client::{known, packs};
use crate::common::free_port::free_port;
use crate::common::{PATIENCE, Server};

/// The handshake, then the full or basic response.
fn query(port: u16, full: bool) -> Vec<u8> {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    socket.connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    socket.set_read_timeout(Some(PATIENCE)).unwrap();
    let mut buffer = [0; 4096];
    socket.send(b"\xFE\xFD\x09\x01\x02\x03\x04").unwrap();
    let length = socket.recv(&mut buffer).unwrap();
    let number = std::str::from_utf8(&buffer[5..length - 1]).unwrap();
    let number: u32 = number.parse().unwrap();
    let mut request = b"\xFE\xFD\x00\x01\x02\x03\x04".to_vec();
    request.extend(number.to_be_bytes());
    request.resize(if full { 15 } else { 11 }, 0);
    socket.send(&request).unwrap();
    let length = socket.recv(&mut buffer).unwrap();
    buffer[..length].to_vec()
}

#[test]
fn a_monitoring_tool_sees_the_player_until_the_server_stops() {
    let port = free_port();
    let settings =
        format!("online-mode=false\nenable-query=true\nquery.port={port}\nlevel-name=nested/world");
    let game = free_port();
    let args = ["--port", &game.to_string()];
    let mut server = Server::start_with("query", &settings, &args, |_| {});
    for line in [
        "Starting GS4 status listener",
        "Thread Query Listener started",
    ] {
        assert!(server.startup.contains(line), "{}", server.startup);
    }

    server.port = game;
    let mut client = Client::join_as(&server, "Notch", Some(256), ClientIntent::Login);
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client.send(finish());
    server.read_until(|line| {
        line.contains(&english_message("multiplayer.player.joined", &["Notch"]))
    });
    // The basic response is not cached: it says when the tick has told of the player.
    let joined = (0..20).any(|_| {
        let answer = query(port, false);
        let seen = answer.windows(8).any(|w| w == b"world\x001\x00");
        if !seen {
            sleep(Duration::from_millis(50));
        }
        seen
    });
    assert!(joined);
    // The level as named, and the port of `--port` rather than of `server-port`.
    let basic = query(port, false);
    let mut expected = b"\0SMP\0nested/world\x001\x0020\0".to_vec();
    expected.extend(game.to_le_bytes());
    assert!(basic.windows(expected.len()).any(|w| w == expected));
    let full = query(port, true);
    assert!(
        full.ends_with(b"\x01player_\0\0Notch\0\0"),
        "{}",
        String::from_utf8_lossy(&full)
    );

    let stdin = server.child.stdin.as_mut().unwrap();
    stdin.write_all(b"stop\n").unwrap();
    server.read_until(|line| line.contains("Thread Query Listener stopped"));
    assert_eq!(server.wait(), Some(0));
    UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
}

#[test]
fn the_query_is_off_by_default() {
    let port = free_port();
    let mut server = Server::start("query-off", &format!("query.port={port}"));
    assert!(!server.startup.contains("GS4"), "{}", server.startup);
    UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
    server.stop();
}
