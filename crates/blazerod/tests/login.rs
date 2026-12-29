//! The login state, end to end, with the packets of `blazerod-protocol`.

use blazerod_text::english_message;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::thread::{scope, sleep};
use std::time::{Duration, Instant};

use blazerod_protocol::configuration;
use blazerod_protocol::cookie::CookieResponse;
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::login::serverbound::{
    CustomQueryAnswer, Hello, Key, LoginAcknowledged, OptionsApplied,
};
use blazerod_protocol::login::{Clientbound, Serverbound};
use blazerod_protocol::status;
use blazerod_protocol::{
    ByteArray, FrameDecoder, Identifier, McString, PROTOCOL_VERSION, Rest, Uuid, VarInt,
};

use crate::common::{Server, frame, intention, read_to_close};
use crate::status as server_list;

const OFFLINE: &str = "online-mode=false";
/// `UUIDUtil.createOfflinePlayerUUID("Notch")` of the 26.4.1 server jar.
const NOTCH: Uuid = Uuid(0xb50ad385_829d_3141_a216_7e7d7539ba7f);

fn login() -> Vec<u8> {
    intention(PROTOCOL_VERSION, ClientIntent::Login, "localhost")
}

fn hello(name: &str) -> Vec<u8> {
    let name = McString(name.into());
    frame(&Serverbound::Hello(Hello {
        name,
        profile_id: Uuid(7),
    }))
}

fn acknowledged() -> Vec<u8> {
    frame(&Serverbound::LoginAcknowledged(LoginAcknowledged {}))
}

/// The bodies of the packets received, in the format of `compression`.
fn packets(received: &[u8], compression: Option<usize>) -> Vec<Vec<u8>> {
    let mut decoder = FrameDecoder::default();
    decoder.push(received);
    let mut bodies = Vec::new();
    while let Some(body) = decoder.next_packet(compression).unwrap() {
        bodies.push(body.into_owned());
    }
    assert_eq!(decoder.buffered(), 0);
    bodies
}

/// The number of login packets in `received`, and the bytes after them, which are in the
/// format of `compression`.
fn split(received: &[u8], compression: Option<usize>) -> (usize, Vec<u8>) {
    let mut decoder = FrameDecoder::default();
    decoder.push(received);
    let mut count = 0;
    loop {
        let body = decoder
            .next_packet(None)
            .unwrap()
            .expect("no login_finished");
        count += 1;
        let finished = matches!(
            Clientbound::decode(&body),
            Ok(Clientbound::LoginFinished(_))
        );
        if finished {
            break;
        }
    }
    let rest = received[received.len() - decoder.buffered()..].to_vec();
    packets(&rest, compression);
    (count, rest)
}

fn reason(body: &[u8]) -> String {
    let Ok(Clientbound::LoginDisconnect(packet)) = Clientbound::decode(body) else {
        panic!("not a disconnect: {body:?}");
    };
    packet.reason.0.into_owned()
}

/// The reason of the only packet answered to `bytes` before the server closes.
fn refused(server: &Server, bytes: &[u8]) -> String {
    let received = packets(&server.exchange(bytes), None);
    assert_eq!(received.len(), 1, "{received:?}");
    reason(&received[0])
}

fn translated(key: &str) -> String {
    format!(r#"{{"translate":"{key}"}}"#)
}

fn internal(error: &str) -> String {
    format!(r#"{{"translate":"disconnect.genericReason","with":["Internal Exception: {error}"]}}"#)
}

fn illegal(what: &str) -> String {
    internal(&format!("java.lang.IllegalStateException: {what}"))
}

/// Logs `name` in and returns the id, after checking everything answered.
fn join(server: &Server, name: &str, threshold: Option<usize>) -> (Uuid, Uuid) {
    let mut stream = server.connect();
    stream.write_all(&[login(), hello(name)].concat()).unwrap();
    let mut decoder = FrameDecoder::default();
    let mut next = |stream: &mut TcpStream| loop {
        // Nothing before `login_acknowledged` is in the compressed format.
        if let Some(body) = decoder.next_packet(None).unwrap() {
            return body.into_owned();
        }
        let mut buffer = [0; 256];
        let length = stream.read(&mut buffer).unwrap();
        assert!(length > 0, "closed early");
        decoder.push(&buffer[..length]);
    };
    if let Some(threshold) = threshold {
        let body = next(&mut stream);
        let Ok(Clientbound::SetupCompression(setup)) = Clientbound::decode(&body) else {
            panic!("not setup_compression: {body:?}");
        };
        assert_eq!(setup.threshold, VarInt(threshold as i32));
    }
    let body = next(&mut stream);
    let Ok(Clientbound::LoginFinished(finished)) = Clientbound::decode(&body) else {
        panic!("not login_finished: {body:?}");
    };
    assert_eq!(finished.profile.name.0, name);
    assert!(finished.profile.properties.0.is_empty());
    assert_eq!(finished.options, if threshold.is_some() { 2 } else { 0 });
    let ids = (finished.profile.id, finished.session_id);
    stream.write_all(&acknowledged()).unwrap();
    // The configuration has started: its first packet is in the new format.
    stream.shutdown(Shutdown::Write).unwrap();
    assert_configuring(&packets(&read_to_close(&mut stream), threshold)[0]);
    ids
}

/// The first packet of the configuration state.
fn assert_configuring(body: &[u8]) {
    let packet = configuration::Clientbound::decode(body);
    assert!(
        matches!(packet, Ok(configuration::Clientbound::CustomPayload(_))),
        "{packet:?}"
    );
}

/// Sends `bytes`, then nothing more once something has answered, since the login is
/// finished at a tick, and returns everything received until the server closes.
fn exchange(server: &Server, bytes: &[u8]) -> Vec<u8> {
    let mut stream = server.connect();
    stream.write_all(bytes).unwrap();
    let mut received = [0; 1];
    stream.read_exact(&mut received).unwrap();
    sleep(Duration::from_millis(100));
    stream.shutdown(Shutdown::Write).unwrap();
    [received.to_vec(), read_to_close(&mut stream)].concat()
}

#[test]
fn offline_login_and_compression() {
    for (setting, threshold) in [
        ("256", Some(256)),
        ("0", Some(0)),
        ("-1", None),
        ("-9", None),
    ] {
        let settings = format!("{OFFLINE}\nnetwork-compression-threshold={setting}");
        let mut server = Server::start(&format!("login-{setting}"), &settings);
        assert_eq!(join(&server, "Notch", threshold).0, NOTCH);
        server.read_until(|line| {
            line.contains("Notch (b50ad385-829d-3141-a216-7e7d7539ba7f) lost connection")
        });

        // Vanilla turns compression on before it looks at the state of an acknowledgement.
        let received = server.exchange(&[login(), acknowledged()].concat());
        assert_eq!(
            reason(&packets(&received, threshold)[0]),
            illegal("Unexpected login acknowledgement packet"),
            "{setting}"
        );

        // As vanilla, which finishes a login at its next tick, an acknowledgement that
        // comes with `hello` is too early.
        let all = [login(), hello("Notch"), acknowledged()].concat();
        let received = packets(&server.exchange(&all), threshold);
        assert_eq!(received.len(), 1, "{setting}");
        assert_eq!(
            reason(&received[0]),
            illegal("Unexpected login acknowledgement packet")
        );
        server.stop();
    }
}

#[test]
fn the_session_id_lasts_as_long_as_the_connections() {
    let server = Server::start("session", OFFLINE);
    let first = join(&server, "a", Some(256));
    sleep(Duration::from_millis(200));
    let held = server.connect();
    let second = join(&server, "a", Some(256));
    assert_ne!(first.1, second.1);
    assert_eq!(first.0, second.0);
    assert_eq!(join(&server, "b", Some(256)).1, second.1);
    drop(held);
    // A version 4 UUID.
    assert_eq!((second.1.0 >> 76) & 0xf, 4);
    assert_eq!((second.1.0 >> 62) & 3, 2);
}

#[test]
fn handshake_refusals() {
    let server = Server::start("refusals", OFFLINE);
    let version =
        |key: &str| format!(r#"{{"translate":"multiplayer.disconnect.{key}","with":["26.4.1"]}}"#);
    for (protocol, key) in [
        (-1, "outdated_client"),
        (47, "outdated_client"),
        (753, "outdated_client"),
        (754, "incompatible"),
        (PROTOCOL_VERSION - 1, "incompatible"),
        (PROTOCOL_VERSION + 1, "incompatible"),
    ] {
        let bytes = intention(protocol, ClientIntent::Login, "h");
        assert_eq!(refused(&server, &bytes), version(key), "{protocol}");
    }
    // Refused before the version is looked at.
    for protocol in [PROTOCOL_VERSION, 1] {
        let bytes = intention(protocol, ClientIntent::Transfer, "h");
        assert_eq!(
            refused(&server, &bytes),
            translated("multiplayer.disconnect.transfers_disabled")
        );
    }

    let mut server = Server::start("transfers", "online-mode=false\naccepts-transfers=true");
    let bytes = [
        intention(PROTOCOL_VERSION, ClientIntent::Transfer, "h"),
        hello("Notch"),
    ]
    .concat();
    assert_eq!(split(&exchange(&server, &bytes), Some(256)).0, 2);
    server.read_until(|line| line.contains("lost connection: End of stream"));
    let bytes = intention(1, ClientIntent::Transfer, "h");
    assert_eq!(refused(&server, &bytes), version("outdated_client"));
}

#[test]
fn packets_out_of_sequence_and_invalid_names() {
    let mut server = Server::start(
        "sequence",
        "online-mode=false\nnetwork-compression-threshold=-1",
    );
    for name in ["a b", "x\ny", "x\u{1b}[31m", "é", "\0"] {
        let bytes = [login(), hello(name)].concat();
        assert_eq!(
            refused(&server, &bytes),
            illegal("Invalid characters in username")
        );
        // Only the address is logged.
        let output = server.read_until(|line| line.contains("lost connection"));
        assert!(
            output.contains("]: /127.0.0.1:") && !output.contains("x\ny"),
            "{output}"
        );
        assert!(!output.contains(name), "{output:?}");
    }
    // A well formed key, which alone gets as far as the state.
    let mut public_key = [1; 44];
    public_key[..12].copy_from_slice(b"\x30\x2a\x30\x05\x06\x03\x2b\x65\x6e\x03\x21\x00");
    let key = frame(&Serverbound::Key(Key {
        public_key: ByteArray(&public_key),
        signature: [2; 32],
    }));
    assert_eq!(
        refused(&server, &[login(), key].concat()),
        illegal("Unexpected key packet")
    );
    let applied = frame(&Serverbound::OptionsApplied(OptionsApplied {}));
    assert_eq!(
        refused(&server, &[login(), applied].concat()),
        illegal("Unexpected acknowledgement packet")
    );
    let query = frame(&Serverbound::CustomQueryAnswer(CustomQueryAnswer {
        transaction_id: VarInt(i32::MAX),
        payload: Rest(&[1; 100]),
    }));
    // The largest cookie, above the limit of the states before.
    let cookie = frame(&Serverbound::CookieResponse(CookieResponse {
        key: Identifier::parse("a:b").unwrap(),
        payload: Some(ByteArray(&[3; 5120])),
    }));
    for answer in [query, cookie] {
        let bytes = [login(), answer].concat();
        assert_eq!(
            refused(&server, &bytes),
            translated("multiplayer.disconnect.unexpected_query_response")
        );
        server.read_until(|line| {
            line.contains("Disconnecting /127.0.0.1:") && line.contains("Unexpected custom data")
        });
    }
}

/// The client has left the login state: nothing more is sent to it, not even why.
#[test]
fn no_disconnect_follows_login_finished() {
    let server = Server::start("finished", OFFLINE);
    let key = frame(&Serverbound::Key(Key {
        public_key: ByteArray(&[1; 44]),
        signature: [2; 32],
    }));
    let query = frame(&Serverbound::CustomQueryAnswer(CustomQueryAnswer {
        transaction_id: VarInt(1),
        payload: Rest(&[0]),
    }));
    let cookie = frame(&Serverbound::CookieResponse(CookieResponse {
        key: Identifier::parse("a:b").unwrap(),
        payload: None,
    }));
    for (name, bytes) in [
        ("hello", hello("a")),
        ("key", key),
        ("query", query),
        ("cookie", cookie),
        ("trailing", vec![2, 3, 0]),
        ("unknown", vec![1, 0x63]),
        ("empty", vec![0]),
    ] {
        // In the same write, the login is not finished yet: the client is told why.
        let all = [login(), hello("a"), bytes.clone()].concat();
        let received = packets(&server.exchange(&all), None);
        assert_eq!(received.len(), 1, "{name}");
        reason(&received[0]);
        // Once `login_finished` is received.
        let mut stream = server.connect();
        stream.write_all(&[login(), hello("a")].concat()).unwrap();
        let mut start = [0; 1];
        stream.read_exact(&mut start).unwrap();
        sleep(Duration::from_millis(100));
        stream.write_all(&bytes).unwrap();
        let received = [start.to_vec(), read_to_close(&mut stream)].concat();
        let (count, rest) = split(&received, None);
        assert_eq!((count, rest.len()), (2, 0), "{name}");
    }
}

#[test]
fn hostile_bytes() {
    let mut server = Server::start("hostile", OFFLINE);
    let decoder = "io.netty.handler.codec.DecoderException";
    let corrupted = "io.netty.handler.codec.CorruptedFrameException";
    // A name announced as 17 characters.
    let mut long_name = hello(&"a".repeat(16));
    long_name[2] = 17;
    for (bytes, error) in [
        (vec![0], format!("{corrupted}: Frame length cannot be zero")),
        (
            vec![0x80, 0x80, 0x80, 1],
            format!("{corrupted}: length wider than 21-bit"),
        ),
        (
            vec![1, 0x63],
            format!("{decoder}: Received unknown packet id 99"),
        ),
        (
            long_name,
            format!("{decoder}: Failed to decode packet 'serverbound/minecraft:hello'"),
        ),
        (
            vec![2, 3, 0],
            format!(
                "{decoder}: java.io.IOException: Packet login/serverbound/\
                 minecraft:login_acknowledged (ServerboundLoginAcknowledgedPacket) was larger \
                 than I expected, found 1 bytes extra whilst reading packet serverbound/minecraft:login_acknowledged"
            ),
        ),
    ] {
        assert_eq!(
            refused(&server, &[login(), bytes].concat()),
            internal(&error)
        );
    }
    // A frame announced at 2 MiB is not waited for.
    let huge = [login(), vec![0xff, 0xff, 0x7f], vec![0; 9000]].concat();
    let mut stream = server.connect();
    // The server may close while this is being written.
    let _ = stream.write_all(&huge);
    read_to_close(&mut stream);
    server.read_until(|line| line.contains("TooLongFrameException"));

    // Cut at every byte of the exchange.
    let exchange = [login(), hello("Notch"), acknowledged()].concat();
    for end in 0..exchange.len() {
        let mut stream = server.connect();
        stream.write_all(&exchange[..end]).unwrap();
        stream.shutdown(Shutdown::Write).unwrap();
        read_to_close(&mut stream);
    }
    server.read_until(|line| {
        line.contains("Notch (/127.0.0.1:")
            && line.contains(&english_message("disconnect.endOfStream", &[]))
    });
    assert_eq!(join(&server, "Notch", Some(256)).0, NOTCH);
    server.stop();
}

#[test]
fn allowed_connection_ids_and_hidden_addresses() {
    let settings = "online-mode=false\nallowed-connection-ids=one,two words\nlog-ips=false";
    let mut server = Server::start("ids", settings);
    let good = "localhost?_id=two+words";
    for host in ["localhost", "localhost?_id=three", "localhost?_id=%"] {
        for intent in [
            ClientIntent::Status,
            ClientIntent::Login,
            ClientIntent::Transfer,
        ] {
            let bytes = intention(PROTOCOL_VERSION, intent, host);
            assert_eq!(server.exchange(&bytes), [0u8; 0], "{host} {intent:?}");
        }
    }
    let request = frame(&status::Serverbound::StatusRequest(
        status::StatusRequest {},
    ));
    let mut stream = server.connect();
    let bytes = [intention(-1, ClientIntent::Status, good), request].concat();
    stream.write_all(&bytes).unwrap();
    assert!(stream.read(&mut [0; 64]).unwrap() > 0);
    let bytes = [
        intention(PROTOCOL_VERSION, ClientIntent::Login, good),
        hello("Notch"),
    ]
    .concat();
    assert_eq!(split(&exchange(&server, &bytes), Some(256)).0, 2);
    let output = server.read_until(|line| line.contains("Notch (IP hidden) lost connection"));
    assert!(!output.contains("127.0.0.1:"), "{output}");

    // The legacy pings carry no id before 1.6.
    for bytes in [&[0xfe][..], &[0xfe, 1]] {
        assert_eq!(server.exchange(bytes), [0u8; 0]);
    }
    let legacy_1_6 = |host: &str| {
        let string = |text: &str| {
            let mut bytes = (text.len() as u16).to_be_bytes().to_vec();
            bytes.extend(text.encode_utf16().flat_map(u16::to_be_bytes));
            bytes
        };
        let payload = [vec![78], string(host), 25565i32.to_be_bytes().to_vec()].concat();
        let length = (payload.len() as u16).to_be_bytes().to_vec();
        [vec![0xfe, 1, 0xfa], string("MC|PingHost"), length, payload].concat()
    };
    assert_eq!(server.exchange(&legacy_1_6(good))[0], 0xff);
    assert_eq!(
        server.exchange(&legacy_1_6("localhost?_id=three")),
        [0u8; 0]
    );
}

/// `ReadTimeoutHandler(30)`: silence closes, a byte now and then does not, but a login
/// has 600 ticks. One server and one wait of 30 seconds for the four connections. The
/// server is paused meanwhile, and still counts its ticks.
#[test]
fn silent_and_slow_connections_are_closed() {
    let settings = "online-mode=false\npause-when-empty-seconds=1";
    let mut server = Server::start("slow", settings);
    let started = Instant::now();
    let connect = || {
        let stream = server.connect();
        let patience = Some(Duration::from_secs(40));
        stream.set_read_timeout(patience).unwrap();
        stream
    };
    let [mute_status, mut slow_status] = [connect(), connect()];
    let [mut mute_login, mut slow_login] = [connect(), connect()];

    let mut status = server_list::handshake(ClientIntent::Status);
    status.extend([server_list::request(), server_list::ping(9)].concat());
    slow_status.write_all(&status[..1]).unwrap();
    for stream in [&mut mute_login, &mut slow_login] {
        stream.write_all(&login()).unwrap();
    }
    // An unfinished frame.
    slow_login.write_all(&[100]).unwrap();

    // Each close is timed as it comes: read one after the other, an early one would pass.
    let closed = |mut stream: TcpStream| {
        let received = read_to_close(&mut stream);
        (received, started.elapsed())
    };
    let ((mute_received, mute_after), (slow_received, slow_after)) = scope(|threads| {
        let reader = slow_login.try_clone().unwrap();
        let mute = threads.spawn(|| closed(mute_status));
        let slow = threads.spawn(|| closed(reader));
        // The login sends a byte every 5 seconds, the status one after 16.
        for second in [5, 10, 15, 16, 20, 25] {
            sleep(Duration::from_secs(second).saturating_sub(started.elapsed()));
            if second == 16 {
                slow_status.write_all(&status[1..2]).unwrap();
            } else {
                slow_login.write_all(&[0]).unwrap();
            }
        }
        (mute.join().unwrap(), slow.join().unwrap())
    });

    assert_eq!(mute_received, [0u8; 0], "a mute status connection");
    assert!(
        (29..36).contains(&mute_after.as_secs()),
        "a mute status connection closed after {mute_after:?}"
    );
    assert!(
        (29..36).contains(&slow_after.as_secs()),
        "a slow login closed after {slow_after:?}"
    );
    let received = packets(&slow_received, None);
    assert_eq!(
        reason(&received[0]),
        translated("multiplayer.disconnect.slow_login")
    );
    assert_eq!(read_to_close(&mut mute_login), [0u8; 0], "a mute login");
    server.read_until(|line| line.contains("lost connection: Timed out"));
    // Open for more than 30 seconds, yet never silent for that long.
    sleep(Duration::from_secs(2));
    slow_status.write_all(&status[2..]).unwrap();
    let answer = read_to_close(&mut slow_status);
    assert!(!answer.is_empty(), "a slow status connection is closed");
    let answer = server_list::parse_status(&answer, 9);
    assert_eq!(
        answer,
        server_list::DEFAULT_JSON,
        "a slow status connection"
    );
}
