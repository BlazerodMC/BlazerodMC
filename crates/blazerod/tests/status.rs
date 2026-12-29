//! The server list, end to end: the binary on a free port, and a client that speaks
//! the packets of `blazerod-protocol`.

use crate::common;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread::sleep;
use std::time::Duration;

use blazerod_protocol::FrameDecoder;
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::ping::{PingRequest, PongResponse};
use blazerod_protocol::status::{Clientbound, Serverbound, StatusRequest};
use socket2::SockRef;

use crate::common::{Server, frame, read_to_close};

/// Any protocol may ask for the status.
fn status_intention(intent: ClientIntent, host: &str) -> Vec<u8> {
    common::intention(-1, intent, host)
}

pub(crate) fn handshake(intent: ClientIntent) -> Vec<u8> {
    status_intention(intent, "localhost")
}

pub(crate) fn request() -> Vec<u8> {
    frame(&Serverbound::StatusRequest(StatusRequest {}))
}

pub(crate) fn ping(time: i64) -> Vec<u8> {
    frame(&Serverbound::PingRequest(PingRequest { time }))
}

/// Checks a status response followed by the pong of `time`, and returns the JSON.
pub(crate) fn parse_status(received: &[u8], time: i64) -> String {
    let mut decoder = FrameDecoder::default();
    decoder.push(received);
    let body = decoder.next_packet(None).unwrap().expect("no response");
    let Ok(Clientbound::StatusResponse(response)) = Clientbound::decode(&body) else {
        panic!("not a status response");
    };
    let json = response.json.0.into_owned();
    let body = decoder.next_packet(None).unwrap().expect("no pong");
    assert_eq!(
        Clientbound::decode(&body),
        Ok(Clientbound::PongResponse(PongResponse { time }))
    );
    assert_eq!(decoder.buffered(), 0);
    json
}

/// The header of a PNG of this size, which is all that vanilla checks.
fn png(size: u32) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend([size.to_be_bytes(), size.to_be_bytes()].concat());
    png.extend([8, 6, 0, 0, 0]);
    png
}

/// The JSON answered to a status request, after checking that the ping is echoed and
/// then the connection closed.
fn status_of(server: &Server) -> String {
    let mut bytes = handshake(ClientIntent::Status);
    bytes.extend(request());
    bytes.extend(ping(-42));
    parse_status(&server.exchange(&bytes), -42)
}

pub(crate) const DEFAULT_JSON: &str = r#"{"description":"A Minecraft Server","players":{"max":20,"online":0},"version":{"name":"26.4.1","protocol":779}}"#;

#[test]
fn status_and_ping() {
    let mut server = Server::start("status", "");
    assert_eq!(status_of(&server), DEFAULT_JSON);

    // One byte at a time, and a ping may come without a request.
    let mut stream = server.connect();
    stream.set_nodelay(true).unwrap();
    let mut bytes = handshake(ClientIntent::Status);
    bytes.extend(request());
    bytes.extend(ping(i64::MAX));
    for byte in bytes {
        stream.write_all(&[byte]).unwrap();
        sleep(Duration::from_millis(2));
    }
    assert_eq!(
        parse_status(&read_to_close(&mut stream), i64::MAX),
        DEFAULT_JSON
    );
    let mut bytes = handshake(ClientIntent::Status);
    bytes.extend(ping(7));
    let pong = Clientbound::PongResponse(PongResponse { time: 7 });
    assert_eq!(server.exchange(&bytes), frame(&pong));

    // A second request closes without a second answer.
    let mut bytes = handshake(ClientIntent::Status);
    bytes.extend([request(), request(), ping(1)].concat());
    let received = server.exchange(&bytes);
    let mut decoder = FrameDecoder::default();
    decoder.push(&received);
    assert!(decoder.next_packet(None).unwrap().is_some());
    assert_eq!(decoder.next_packet(None).unwrap(), None);
    assert_eq!(decoder.buffered(), 0);
    server.stop();
}

#[test]
fn settings_and_icon_shape_the_status() {
    let settings = "motd=\u{e9} \"x\"\nmax-players=-1\nstatus-contact-details=a@b.c\n\
                    hide-online-players=true";
    let server = Server::start_with("icon", settings, &[], |dir| {
        std::fs::write(dir.join("server-icon.png"), png(64)).unwrap();
    });
    let json = status_of(&server);
    assert!(
        json.starts_with(r#"{"description":"é \"x\"","players":{"max":-1,"online":0},"#),
        "{json}"
    );
    assert!(
        json.ends_with(r#""favicon":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAYAAAA=","contact":"a@b.c"}"#),
        "{json}"
    );

    // Without `server-icon.png`, the icon of the world. A bad one is left out.
    for (size, has_icon) in [(64, true), (32, false)] {
        let server = Server::start_with(&format!("world-icon-{size}"), "", &[], |dir| {
            std::fs::create_dir(dir.join("world")).unwrap();
            std::fs::write(dir.join("world/icon.png"), png(size)).unwrap();
        });
        let json = status_of(&server);
        assert_eq!(json.contains("favicon"), has_icon, "{size}");
        // An empty `status-contact-details`, as here, is not sent.
        assert!(!json.contains("contact"), "{json}");
    }

    // The world is the one `--world` opens, not the one `level-name` names.
    for (opened, has_icon) in [("other", true), ("plain", false)] {
        let server = Server::start_with(
            &format!("opened-icon-{opened}"),
            "level-name=world",
            &["--world", opened],
            |dir| {
                for world in ["world", "other"] {
                    std::fs::create_dir(dir.join(world)).unwrap();
                }
                let icon = if opened == "other" { "other" } else { "world" };
                std::fs::write(dir.join(icon).join("icon.png"), png(64)).unwrap();
            },
        );
        assert_eq!(status_of(&server).contains("favicon"), has_icon, "{opened}");
    }

    // Too long to be sent: the connection is closed instead.
    let server = Server::start_with("huge-icon", "", &[], |dir| {
        let mut icon = png(64);
        icon.resize(30_000, 0);
        std::fs::write(dir.join("server-icon.png"), icon).unwrap();
    });
    let mut bytes = handshake(ClientIntent::Status);
    bytes.extend(request());
    assert_eq!(server.exchange(&bytes), [0u8; 0]);
}

#[test]
fn server_icon_wins_over_the_icon_of_the_world() {
    let server = Server::start_with("both-icons", "", &[], |dir| {
        std::fs::create_dir(dir.join("world")).unwrap();
        // A longer image for the world, to tell which one is sent.
        let mut other = png(64);
        other.extend([1; 3]);
        std::fs::write(dir.join("world/icon.png"), other).unwrap();
        std::fs::write(dir.join("server-icon.png"), png(64)).unwrap();
    });
    let json = status_of(&server);
    let expected = r#""data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAYAAAA=""#;
    assert!(json.contains(expected), "{json}");
}

#[test]
fn closes_without_a_word() {
    let mut server = Server::start("closes", "");
    let mut unknown_intent = handshake(ClientIntent::Status);
    *unknown_intent.last_mut().unwrap() = 4;
    let mut trailing = handshake(ClientIntent::Status);
    trailing[0] += 1;
    trailing.push(0);
    for bytes in [
        &unknown_intent[..],
        &trailing,
        // An empty frame, a length on four bytes, an unknown packet.
        &[0],
        &[0x80, 0x80, 0x80, 0x01],
        &[1, 9],
        // A frame announced longer than any packet of these states, and half sent.
        &[[0xff, 0xff, 0x7f].as_slice(), &[0; 5000]].concat(),
    ] {
        assert_eq!(
            server.exchange(bytes),
            [0u8; 0],
            "{:?}",
            &bytes[..2.min(bytes.len())]
        );
    }
    // The longest host name a client may send still goes through.
    let mut bytes = status_intention(ClientIntent::Status, &"\u{20ac}".repeat(1024));
    bytes.extend([request(), ping(3)].concat());
    assert_eq!(parse_status(&server.exchange(&bytes), 3), DEFAULT_JSON);
    server.stop();

    let server = Server::start("disabled", "enable-status=false");
    let mut bytes = handshake(ClientIntent::Status);
    bytes.extend(request());
    assert_eq!(server.exchange(&bytes), [0u8; 0]);
    // Nor is there a legacy answer: `FE` is only the start of a frame.
    let mut stream = server.connect();
    stream.write_all(&[0xfe]).unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(read_to_close(&mut stream), [0u8; 0]);
}

/// The text of a legacy kick packet.
fn legacy_text(response: &[u8]) -> String {
    let [0xff, high, low, text @ ..] = response else {
        panic!("not a kick packet: {response:?}");
    };
    let units: Vec<u16> = text
        .chunks(2)
        .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
        .collect();
    assert_eq!(usize::from(u16::from_be_bytes([*high, *low])), units.len());
    String::from_utf16(&units).unwrap()
}

/// What a 1.6 client sends: `FE 01 FA`, `MC|PingHost`, then the version, host and port.
fn legacy_1_6() -> Vec<u8> {
    let string = |text: &str| {
        let mut bytes = (text.len() as u16).to_be_bytes().to_vec();
        bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
        bytes
    };
    let mut payload = vec![78];
    payload.extend(string("localhost"));
    payload.extend(25565i32.to_be_bytes());
    let mut bytes = vec![0xfe, 1, 0xfa];
    bytes.extend(string("MC|PingHost"));
    bytes.extend((payload.len() as u16).to_be_bytes());
    bytes.extend(payload);
    bytes
}

#[test]
fn legacy_ping() {
    let server = Server::start("legacy", "motd=Hi\nhide-online-players=true");
    let new = "§1\u{0}127\u{0}26.4.1\u{0}Hi\u{0}0\u{0}20";
    assert_eq!(legacy_text(&server.exchange(&[0xfe])), "Hi§0§20");
    assert_eq!(legacy_text(&server.exchange(&[0xfe, 1])), new);
    assert_eq!(legacy_text(&server.exchange(&legacy_1_6())), new);

    // As in vanilla, a fragmented 1.6 ping is taken for a frame of 254 bytes: no answer.
    let mut stream = server.connect();
    stream.write_all(&legacy_1_6()[..10]).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_millis(500)))
        .unwrap();
    let error = stream.read(&mut [0; 1]).unwrap_err();
    assert!(matches!(
        error.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut
    ));

    // A handshake of 254 bytes starts with `FE 01` too: not a byte of it is consumed.
    let mut bytes = status_intention(ClientIntent::Status, &"a".repeat(243));
    assert_eq!(bytes[..3], [0xfe, 1, 0]);
    bytes.extend([request(), ping(5)].concat());
    assert!(parse_status(&server.exchange(&bytes), 5).contains("Hi"));

    let server = Server::start("no-legacy", "enable-legacy-status=false");
    let mut stream = server.connect();
    stream.write_all(&[0xfe, 1]).unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(read_to_close(&mut stream), [0u8; 0]);
}

#[test]
fn thousands_of_connections_then_stop() {
    let mut server = Server::start("churn", "");
    for i in 0..3000 {
        let mut stream = server.connect();
        match i % 3 {
            0 => {}
            1 => stream.write_all(&[0x10, 0]).unwrap(),
            _ => stream.write_all(&handshake(ClientIntent::Status)).unwrap(),
        }
        // Most are reset, which frees their port at once instead of leaving it in
        // TIME_WAIT: Windows has 16,384 of them. The server also gets 300 ordinary ends.
        if i % 10 != 0 {
            let socket = SockRef::from(&stream);
            socket.set_linger(Some(Duration::ZERO)).unwrap();
        }
    }
    assert_eq!(status_of(&server), DEFAULT_JSON);

    // Open connections do not delay the stop, and the port is free afterwards.
    let mut open: Vec<TcpStream> = (0..100).map(|_| server.connect()).collect();
    open[0].write_all(&handshake(ClientIntent::Status)).unwrap();
    server.stop();
    for stream in &mut open {
        assert_eq!(read_to_close(stream), [0u8; 0]);
    }
    let refused = TcpStream::connect(("127.0.0.1", server.port));
    assert!(refused.is_err());
    TcpListener::bind(("127.0.0.1", server.port)).unwrap();
}

#[test]
fn an_occupied_port_fails_cleanly_and_the_option_overrides_it() {
    let occupied = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = occupied.local_addr().unwrap().port();
    let settings = format!("server-port={port}");
    // `start` returns at "Stopping server" when the server never listens.
    let mut server = Server::start("occupied", &settings);
    assert_eq!(server.wait(), Some(0));
    assert_eq!(server.port, 0);

    // Nor does listening on every address take a port someone holds on one.
    let mut server = Server::start("occupied-any", &format!("server-ip=\n{settings}"));
    assert_eq!(server.wait(), Some(0));
    assert_eq!(server.port, 0);

    let server = Server::start_with("port-option", &settings, &["--port", "0"], |_| {});
    assert_eq!(status_of(&server), DEFAULT_JSON);
}

/// Running out of file descriptors must neither stop the listener nor make it spin.
#[cfg(target_os = "linux")]
#[test]
fn a_failing_accept_is_retried_later() {
    let dir = common::temp_dir("accept");
    std::fs::write(dir.join("eula.txt"), "eula=true").unwrap();
    std::fs::write(
        dir.join("server.properties"),
        "server-ip=127.0.0.1\nserver-port=0",
    )
    .unwrap();
    let mut shell = common::command("sh");
    shell.args(["-c", r#"ulimit -n 40; exec "$0""#, common::BINARY]);
    let mut server = Server::spawn(shell, dir);

    let held: Vec<TcpStream> = (0..80).map(|_| server.connect()).collect();
    server.read_until(|line| line.contains("/WARN]: Failed to accept a connection"));
    sleep(Duration::from_secs(3));
    let more = std::iter::from_fn(|| server.lines.try_recv().ok()).count();
    assert!(more <= 4, "{more} lines in 3 seconds");
    drop(held);
    assert_eq!(status_of(&server), DEFAULT_JSON);
    server.stop();
}

/// Only the first read may hold a legacy ping.
#[test]
fn a_legacy_ping_is_only_looked_for_at_the_start() {
    let server = Server::start("legacy-late", "");
    let mut stream = server.connect();
    stream.write_all(&handshake(ClientIntent::Status)).unwrap();
    sleep(Duration::from_millis(300));
    // Now the start of a frame of 254 bytes.
    stream.write_all(&[0xfe, 1]).unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(read_to_close(&mut stream), [0u8; 0]);
}
