use std::collections::VecDeque;
use std::net::{Ipv4Addr, SocketAddr};

use socket2::{Domain, Socket as Socket2, Type};

use super::*;
use crate::network::free_port::free_port;
use crate::properties::Properties;

/// Only guards against a hang: nothing is judged by taking less.
const HANG: Duration = Duration::from_secs(60);
/// A limit of the server which no client reaches before the test gives up.
const UNREACHED: Duration = Duration::from_secs(120);

/// A server which drops no client for being slow.
fn patient(port: u16) -> Rcon {
    let config = config(port.into(), "secret");
    start_with(&config, UNREACHED, UNREACHED).unwrap()
}

/// A client which hands over one packet per `read`. The bytes expected are those vanilla's
/// `RconClient` (26.4.1) sent when a program ran it on the same packets, over a socket of its
/// own.
struct Fake {
    packets: VecDeque<Vec<u8>>,
    sent: Vec<u8>,
    writes: Vec<usize>,
}

impl Read for Fake {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let packet = self.packets.pop_front().unwrap_or_default();
        buffer[..packet.len()].copy_from_slice(&packet);
        Ok(packet.len())
    }
}

impl Write for Fake {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.sent.extend(data);
        self.writes.push(data.len());
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Transport for Fake {
    fn set_authed(&mut self, _: bool) {}
}

fn packet(id: i32, kind: i32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for number in [body.len() as i32 + 10, id, kind] {
        out.extend(number.to_le_bytes());
    }
    out.extend(body);
    out.extend([0, 0]);
    out
}

/// A first packet of `length` bytes, which says so.
fn short(length: usize, kind: i32) -> Vec<u8> {
    let mut out = vec![0; 14];
    out[0..4].copy_from_slice(&(length as i32 - 4).to_le_bytes());
    out[4..8].copy_from_slice(&4i32.to_le_bytes());
    out[8..12].copy_from_slice(&kind.to_le_bytes());
    out.truncate(length);
    out
}

fn login() -> Vec<u8> {
    packet(7, AUTH, b"secret")
}

/// Answered whenever the connection is still open.
fn probe() -> Vec<u8> {
    packet(99, 100, b"x")
}

struct Talk {
    sent: Vec<u8>,
    writes: Vec<usize>,
    commands: Vec<String>,
    unread: usize,
}

fn talk(packets: impl IntoIterator<Item = Vec<u8>>, reply: &str) -> Talk {
    let mut fake = Fake {
        packets: packets.into_iter().collect(),
        sent: Vec::new(),
        writes: Vec::new(),
    };
    let mut commands = Vec::new();
    let gate = Gate::new("secret".to_owned());
    converse(
        &mut fake,
        &gate,
        Ipv4Addr::LOCALHOST.into(),
        false,
        |line| {
            commands.push(line);
            Some(reply.to_owned())
        },
    )
    .unwrap();
    Talk {
        sent: fake.sent,
        writes: fake.writes,
        commands,
        unread: fake.packets.len(),
    }
}

fn hex(text: &str) -> Vec<u8> {
    let byte = |i| u8::from_str_radix(&text[i..i + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(byte).collect()
}

const IN: &str = "0a000000070000000200000000 00";
const DENIED: &str = "0a000000ffffffff02000000 0000";
const PROBED: &str = "1c0000006300000000000000 556e6b6e6f776e2072657175657374203634 0000";
const OK: &str = "0c00000009000000000000 006f6b0000";

fn bytes(parts: &[&str]) -> Vec<u8> {
    hex(&parts.concat().replace(' ', ""))
}

/// A name, the packets, the commands run and the bytes sent back.
type Case = (&'static str, Vec<Vec<u8>>, &'static [&'static str], Vec<u8>);

#[test]
fn the_packets_are_answered_as_vanilla_does() {
    let say = |id, line: &str| packet(id, EXEC, line.as_bytes());
    let cases: [Case; 9] = [
        ("auth", vec![login(), probe()], &[], bytes(&[IN, PROBED])),
        (
            "wrong then right",
            vec![
                packet(1, AUTH, b"nope"),
                packet(2, AUTH, b"secret"),
                say(3, "list"),
            ],
            &["list"],
            bytes(&[
                DENIED,
                "0a000000020000000200000000 00",
                "0c00000003000000000000 006f6b0000",
            ]),
        ),
        (
            "empty password",
            vec![packet(1, AUTH, b""), probe()],
            &[],
            bytes(&[DENIED, PROBED]),
        ),
        (
            "command before the password",
            vec![say(5, "stop"), probe()],
            &[],
            bytes(&[DENIED, PROBED]),
        ),
        (
            "a wrong password takes the right one back",
            vec![login(), packet(8, AUTH, b"bad"), say(9, "list")],
            &[],
            bytes(&[IN, DENIED, DENIED]),
        ),
        (
            "command",
            vec![login(), say(9, "/list uuids")],
            &["/list uuids"],
            bytes(&[IN, OK]),
        ),
        (
            "a NUL ends the command",
            vec![login(), say(9, "list\0garbage")],
            &["list"],
            bytes(&[IN, OK]),
        ),
        (
            "without a NUL, the last byte is lost",
            vec![login(), hex("0c00000009000000020000006c697374"), probe()],
            &["lis"],
            bytes(&[IN, OK, PROBED]),
        ),
        (
            "unknown type",
            vec![packet(5, -2, b"x"), probe()],
            &[],
            bytes(&[
                "220000000500000000000000 556e6b6e6f776e2072657175657374206666666666666665 0000",
                PROBED,
            ]),
        ),
    ];
    for (name, packets, commands, sent) in cases {
        let talk = talk(packets, "ok");
        assert_eq!(talk.commands, commands, "{name}");
        assert_eq!(talk.sent, sent, "{name}");
    }
}

#[test]
fn a_packet_of_the_wrong_size_closes_as_in_vanilla() {
    let mut longer = login();
    longer[0] += 1;
    let mut shorter = login();
    shorter[0] -= 1;
    for first in [longer, shorter, short(8, AUTH), short(9, EXEC)] {
        let talk = talk([first, probe()], "ok");
        assert_eq!((talk.sent.len(), talk.unread), (0, 1));
    }
    // With a body too short to read, vanilla throws; the other types are answered.
    for length in 10..=12 {
        for (kind, before_login) in [(AUTH, false), (EXEC, true), (100, true)] {
            let unauthed = talk([short(length, kind), probe()], "ok");
            assert_eq!(!unauthed.sent.is_empty(), before_login, "{length} {kind}");
            let authed = talk([login(), short(length, kind), probe()], "ok");
            assert_eq!(authed.unread == 0, kind == 100, "{length} {kind}");
        }
    }
    for length in 13..=14 {
        for kind in [AUTH, EXEC, 100] {
            let talk = talk([login(), short(length, kind), probe()], "ok");
            assert_eq!(talk.unread, 0, "{length} {kind}");
        }
    }
    // The longest packet read, and one byte more.
    let command = |length| packet(9, EXEC, &vec![b'a'; length]);
    let longest = talk([login(), command(1446), probe()], "ok");
    assert_eq!(longest.commands, ["a".repeat(1446)]);
    let beyond = talk([login(), command(1447), probe()], "ok");
    assert!(beyond.commands.is_empty());
    assert_eq!(beyond.unread, 1);
}

#[test]
fn a_long_output_is_cut_every_4096_characters() {
    let writes = |reply: &str| {
        let talk = talk([login(), packet(9, EXEC, b"x")], reply);
        (talk.writes[1..].to_vec(), talk.sent)
    };
    assert_eq!(writes("").0, [14]);
    assert_eq!(writes(&"a".repeat(4096)).0, [4110]);
    assert_eq!(writes(&"a".repeat(4097)).0, [4110, 15]);
    // Characters, not bytes.
    assert_eq!(writes(&"é".repeat(5000)).0, [8206, 1822]);
    // A pair of surrogates cut in two becomes two `?`.
    let split = "a".repeat(4095) + "😀é";
    let (sizes, sent) = writes(&split);
    assert_eq!(sizes, [4110, 17]);
    assert_eq!(&sent[14 + 4107..14 + 4110], b"?\0\0");
    assert_eq!(&sent[14 + 4110 + 12..], b"?\xc3\xa9\0\0");
}

#[test]
fn passwords_are_compared_in_full() {
    assert!(same(b"secret", b"secret"));
    // No password is never right, whatever is given.
    assert!(!same(b"", b""));
    for wrong in ["", "secre", "secrets", "Secret", "tsecre", "secretsecret"] {
        assert!(!same(wrong.as_bytes(), b"secret"), "{wrong}");
    }
}

#[test]
fn five_wrong_passwords_lock_an_address_for_a_minute() {
    let gate = Gate::new("secret".to_owned());
    let now = Instant::now();
    let ip: IpAddr = Ipv4Addr::LOCALHOST.into();
    for _ in 0..4 {
        assert_eq!(gate.check(ip, "no", now), Verdict::Wrong);
    }
    assert!(!gate.locked(ip, now));
    assert_eq!(gate.check(ip, "no", now), Verdict::Last);
    // Even the right one is not looked at, and no other address suffers.
    assert!(gate.locked(ip, now));
    let late = now + Duration::from_secs(59);
    assert_eq!(gate.check(ip, "secret", late), Verdict::Locked);
    let other = Ipv4Addr::new(192, 0, 2, 1).into();
    assert_eq!(gate.check(other, "secret", now), Verdict::Right);
    let after = now + Duration::from_secs(60);
    assert!(!gate.locked(ip, after));
    assert_eq!(gate.check(ip, "secret", after), Verdict::Right);
    // The right password forgets what came before.
    for _ in 0..4 {
        assert_eq!(gate.check(ip, "no", after), Verdict::Wrong);
    }
    assert_eq!(gate.check(ip, "secret", after), Verdict::Right);
    assert_eq!(gate.check(ip, "no", after), Verdict::Wrong);
}

#[test]
fn an_ipv6_network_is_one_source_and_the_sources_are_bounded() {
    let gate = Gate::new("secret".to_owned());
    let now = Instant::now();
    let v6 = |net: u128, host: u128| IpAddr::V6(Ipv6Addr::from_bits(net << 64 | host));
    for host in 0..5 {
        gate.check(v6(1, host), "no", now);
    }
    assert!(gate.locked(v6(1, 99), now));
    assert!(!gate.locked(v6(2, 99), now));
    for i in 0..2 * MAX_SOURCES as u32 {
        gate.check(Ipv4Addr::from(i).into(), "no", now);
        assert!(gate.failures.lock().unwrap().len() <= MAX_SOURCES);
    }
}

#[test]
fn only_so_many_clients_wait_for_the_password() {
    let host = |host: u8| IpAddr::from(Ipv4Addr::new(192, 0, 2, host));
    let dropped_by = |from: u8, waiting: &[u8]| {
        let waiting: Vec<IpAddr> = waiting.iter().map(|&h| host(h)).collect();
        to_drop(&waiting, host(from))
    };
    // A source which has its share gives up its own oldest, and nobody else's.
    assert_eq!(dropped_by(1, &[2, 1, 1]), None);
    assert_eq!(dropped_by(1, &[2, 1, 1, 1]), Some(1));
    assert_eq!(dropped_by(2, &[2, 1, 1, 1]), None);
    // All the places taken: the oldest of the source which has the most.
    assert_eq!(dropped_by(9, &[1, 2, 2, 3, 3, 3, 4, 2]), Some(1));
    assert_eq!(dropped_by(9, &[1, 2, 3, 4, 4, 5, 6, 7]), Some(3));
    assert_eq!(dropped_by(9, &[1, 2, 3, 4, 5, 6, 7, 8]), Some(0));
}

/// Not on macOS, whose loopback has one address only.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_flood_from_another_address_does_not_push_a_client_out() {
    let port = free_port();
    let rcon = patient(port);
    let mut client = connect(port);
    let other = SocketAddr::from((Ipv4Addr::new(127, 0, 0, 2), 0));
    let flood: Vec<TcpStream> = (0..2 * MAX_PENDING)
        .map(|_| {
            let socket = Socket2::new(Domain::IPV4, Type::STREAM, None).unwrap();
            socket.bind(&other.into()).unwrap();
            let to = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
            socket.connect(&to.into()).unwrap();
            let stream = TcpStream::from(socket);
            stream.set_read_timeout(Some(HANG)).unwrap();
            stream
        })
        .collect();
    // Once the one before the last three is closed, the others have been taken in.
    let mut last_dropped = &flood[flood.len() - 1 - MAX_PENDING_OF_SOURCE];
    assert_eq!(last_dropped.read(&mut [0]).unwrap(), 0);
    assert_eq!(ask(&mut client, &login()), Some((7, String::new())));
    drop(rcon);
}

/// Stops the server, or fails when that takes for ever.
fn stop(rcon: Rcon) {
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        drop(rcon);
        done.send(())
    });
    finished
        .recv_timeout(HANG)
        .expect("the server does not stop");
}

/// Asks for an answer of `length` bytes, reads none of it for `silence`, then all that comes.
fn received_after(rcon: &Rcon, port: u16, length: usize, silence: Duration) -> usize {
    let mut client = connect(port);
    ask(&mut client, &login()).unwrap();
    client.write_all(&packet(9, EXEC, b"list")).unwrap();
    let command = loop {
        if let Some(command) = rcon.commands().next() {
            break command;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    command.reply.send("a".repeat(length)).unwrap();
    // Silent from the first bytes on: a loaded machine takes long to prepare the answer.
    client.peek(&mut [0]).unwrap();
    std::thread::sleep(silence);
    let mut buffer = vec![0; 1 << 16];
    let mut received = 0;
    while received < length {
        match client.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => received += read,
        }
    }
    received
}

#[test]
fn a_client_which_takes_nothing_is_dropped() {
    let port = free_port();
    let config = config(port.into(), "secret");
    let rcon = start(&config).unwrap();
    // More than the buffers of the loopback hold (4 MiB and more on Linux).
    let length = 32 << 20;
    // The limit is for each write: Linux may take a little more now and then, which begins
    // another one. Without a limit, no silence is long enough.
    let dropped = [3, 9, 20]
        .into_iter()
        .any(|times| received_after(&rcon, port, length, times * WRITE_TIME) < length);
    assert!(dropped, "all of it was sent, each time");
    stop(rcon);
}

fn config(port: i32, password: &str) -> Config {
    let text = format!("server-ip=127.0.0.1\nrcon.port={port}\nrcon.password={password}");
    let mut properties = Properties::parse(&text).unwrap();
    Config::load(&mut properties).unwrap()
}

fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    stream.set_read_timeout(Some(HANG)).unwrap();
    stream
}

/// Sends one packet and returns the id of the answer and its body, `None` when the server
/// closes.
fn ask(stream: &mut TcpStream, packet: &[u8]) -> Option<(i32, String)> {
    stream.write_all(packet).ok()?;
    answer(stream)
}

fn answer(stream: &mut TcpStream) -> Option<(i32, String)> {
    let mut length = [0; 4];
    stream.read_exact(&mut length).ok()?;
    let mut rest = vec![0; i32::from_le_bytes(length) as usize];
    stream.read_exact(&mut rest).ok()?;
    let id = i32::from_le_bytes(*rest.first_chunk()?);
    let body = String::from_utf8_lossy(&rest[8..rest.len() - 2]).into_owned();
    Some((id, body))
}

#[test]
fn it_does_not_listen_without_a_password_or_a_port() {
    for port in [0, -1, 65536] {
        assert!(start(&config(port, "secret")).is_none(), "{port}");
    }
    let port = free_port();
    assert!(start(&config(port.into(), "")).is_none());
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
    let held = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = held.local_addr().unwrap().port();
    assert!(start(&config(port.into(), "secret")).is_none());
}

#[test]
fn a_client_runs_commands_until_the_server_stops() {
    let port = free_port();
    let rcon = patient(port);
    let mut client = connect(port);
    assert_eq!(ask(&mut client, &login()), Some((7, String::new())));
    client.write_all(&packet(9, EXEC, b"list")).unwrap();
    let command = loop {
        if let Some(command) = rcon.commands().next() {
            break command;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(command.line, "list");
    command.reply.send("nobody".to_owned()).unwrap();
    assert_eq!(answer(&mut client), Some((9, "nobody".to_owned())));

    // A client waiting for an output which will never come, and an idle one.
    let mut waiting = connect(port);
    ask(&mut waiting, &login()).unwrap();
    waiting.write_all(&packet(9, EXEC, b"list")).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let _idle = connect(port);
    stop(rcon);
    assert_eq!(answer(&mut waiting), None);
    assert_eq!(answer(&mut client), None);
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).unwrap();
}

/// As vanilla, a `read` which finds two packets closes: the first must be read as it arrives.
#[test]
fn a_packet_sent_just_after_another_does_not_close() {
    let port = free_port();
    let rcon = patient(port);
    let login = || {
        let mut client = connect(port);
        client.set_nodelay(true).unwrap();
        ask(&mut client, &login()).unwrap();
        client
    };
    // Until the client's thread waits for a packet, however long it takes to get there.
    let waiting = || {
        let started = Instant::now();
        while rcon.shared.reading.load(Ordering::SeqCst) != 1 {
            assert!(started.elapsed() < HANG, "the thread does not read");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let mut client = login();
    let mut closed_of_ten = || {
        let mut closed = 0;
        for _ in 0..10 {
            waiting();
            client.write_all(&probe()).unwrap();
            // What a thread which does not wait in `read` is allowed: it finds both.
            std::thread::sleep(Duration::from_millis(2));
            let _ = client.write_all(&probe());
            if answer(&mut client).is_none() || answer(&mut client).is_none() {
                closed += 1;
                client = login();
            }
        }
        closed
    };
    // A loaded machine delays the thread now and then, hence several tries. One which polls every
    // 10 ms closes about 8 of 10 each time.
    let rounds: Vec<u32> = (0..10)
        .map(|_| closed_of_ten())
        .take_while(|&c| c > 2)
        .collect();
    assert!(rounds.len() < 10, "{rounds:?} closed");
    stop(rcon);
}

#[test]
fn a_long_answer_is_received_in_full_by_a_late_reader() {
    let port = free_port();
    // Not `WRITE_TIME`, which a reader held up on a slow machine would pass.
    let rcon = patient(port);
    let mut client = connect(port);
    ask(&mut client, &login()).unwrap();
    client.write_all(&packet(9, EXEC, b"list")).unwrap();
    let command = loop {
        if let Some(command) = rcon.commands().next() {
            break command;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let chunks = 4096;
    command.reply.send("a".repeat(chunks * CHUNK)).unwrap();
    client.peek(&mut [0]).unwrap();
    std::thread::sleep(WRITE_TIME / 4);
    for i in 0..chunks {
        let (id, body) = answer(&mut client).unwrap_or_else(|| panic!("cut after {i}"));
        assert_eq!((id, body.len()), (9, CHUNK));
    }
    stop(rcon);
}

#[test]
fn the_answer_under_way_is_sent_before_the_stop() {
    let port = free_port();
    let rcon = patient(port);
    let mut client = connect(port);
    ask(&mut client, &login()).unwrap();
    client.write_all(&packet(9, EXEC, b"stop")).unwrap();
    let command = loop {
        if let Some(command) = rcon.commands().next() {
            break command;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let length = 8 << 20;
    command.reply.send("a".repeat(length)).unwrap();
    let reader = std::thread::spawn(move || {
        let mut received = 0;
        while let Some((_, body)) = answer(&mut client) {
            received += body.len();
        }
        received
    });
    stop(rcon);
    assert_eq!(reader.join().unwrap(), length);
}

#[test]
fn guessing_is_cut_off_over_the_socket() {
    let port = free_port();
    let rcon = patient(port);
    let mut client = connect(port);
    for _ in 0..5 {
        let denied = ask(&mut client, &packet(1, AUTH, b"guess"));
        assert_eq!(denied, Some((-1, String::new())));
    }
    assert_eq!(answer(&mut client), None);
    // A new connection is closed before it says anything, and not for having said nothing.
    let closed = connect(port).read(&mut [0]);
    assert_eq!(closed.expect("a locked address is left waiting"), 0);
    drop(rcon);
}

#[test]
fn a_client_which_gives_no_password_in_time_is_dropped() {
    let port = free_port();
    let config = config(port.into(), "secret");
    let rcon = start(&config).unwrap();
    // One which says nothing, and one which keeps asking without the password.
    let started = Instant::now();
    let mut silent = connect(port);
    let mut chatty = connect(port);
    while ask(&mut chatty, &probe()).is_some() {
        assert!(started.elapsed() < HANG, "never dropped");
        std::thread::sleep(Duration::from_millis(100));
    }
    // The end of the stream, and not the read timeout of the client.
    assert_eq!(silent.read(&mut [0]).unwrap(), 0);
    assert!(started.elapsed() >= AUTH_TIME);
    stop(rcon);
}

#[test]
fn a_client_which_loses_the_password_gets_the_time_again() {
    let port = free_port();
    let config = config(port.into(), "secret");
    let rcon = start(&config).unwrap();
    let mut client = connect(port);
    ask(&mut client, &login()).unwrap();
    // One which gave it waits as long as it likes.
    std::thread::sleep(AUTH_TIME + Duration::from_millis(500));
    assert!(ask(&mut client, &probe()).is_some());
    let wrong = Instant::now();
    assert_eq!(ask(&mut client, &packet(1, AUTH, b"no")).unwrap().0, -1);
    // Once: to keep asking does not push the end back.
    while ask(&mut client, &probe()).is_some() {
        assert!(wrong.elapsed() < HANG, "never dropped");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(wrong.elapsed() >= AUTH_TIME);
    stop(rcon);
}

#[test]
fn random_packets_neither_panic_nor_run_anything_without_the_password() {
    // xorshift: the same packets every time.
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move |bound: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % bound
    };
    for _ in 0..20_000 {
        let length = next(64) as usize;
        let mut first: Vec<u8> = (0..length).map(|_| next(256) as u8).collect();
        // Most are of the size they say and of a known type, to get past the first checks.
        if length >= 12 && next(4) != 0 {
            first[0..4].copy_from_slice(&(length as i32 - 4).to_le_bytes());
            first[8..12].copy_from_slice(&(next(4) as i32).to_le_bytes());
        }
        assert!(talk([first, probe()], "ok").commands.is_empty());
    }
}
