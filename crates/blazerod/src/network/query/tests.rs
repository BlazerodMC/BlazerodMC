use super::*;
use crate::network::free_port::free_port;
use crate::properties::Properties;

/// The bytes are those of vanilla's `QueryThreadGs4`, run on its own classes (26.4.1) by a
/// program which gave it these settings and players and caught what it sent.
const MOTD: &str = "Zoë's server §a😀";

fn info() -> Info {
    Info {
        motd: MOTD.to_owned(),
        world: "world".to_owned(),
        max_players: 20,
        server_port: 25570,
        host_ip: "127.0.0.1".to_owned(),
    }
}

fn hex(text: &str) -> Vec<u8> {
    let byte = |i| u8::from_str_radix(&text[i..i + 2], 16).unwrap();
    (0..text.len()).step_by(2).map(byte).collect()
}

fn peer(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

fn responder(now: Instant) -> Responder {
    Responder::new(info(), Names::default(), now)
}

fn request(kind: u8, ident: [u8; 4], number: Option<u32>, padding: usize) -> Vec<u8> {
    let mut out = vec![0xFE, 0xFD, kind];
    out.extend(ident);
    out.extend(number.iter().flat_map(|n| n.to_be_bytes()));
    out.resize(out.len() + padding, 0);
    out
}

/// The number an honest client reads from the answer to its handshake.
fn number_of(answer: &[u8]) -> u32 {
    let digits = answer[..answer.len() - 1]
        .iter()
        .rev()
        .take_while(|b| b.is_ascii_digit())
        .count();
    let text = &answer[answer.len() - 1 - digits..answer.len() - 1];
    std::str::from_utf8(text).unwrap().parse().unwrap()
}

fn handshake(r: &mut Responder, port: u16, ident: [u8; 4], now: Instant) -> u32 {
    number_of(
        &r.answer(peer(port), &request(9, ident, None, 0), now)
            .unwrap(),
    )
}

const IDENT: [u8; 4] = [0x8a, 2, 3, 4];

const BASIC_EMPTY: &str = "008a0203045a6fc3ab27732073657276657220c2a761f09f988000534d5000776f726c64003000323000e263\
    3132372e302e302e3100";
const BASIC_TWO: &str = "008a0203045a6fc3ab27732073657276657220c2a761f09f988000534d5000776f726c64003200323000e263\
    3132372e302e302e3100";
const FULL_EMPTY: &str = "008a02030473706c69746e756d008000686f73746e616d65005a6fc3ab27732073657276657220c2a761f09f\
    98800067616d657479706500534d500067616d655f6964004d494e4543524146540076657273696f6e003236\
    2e342e3100706c7567696e7300006d617000776f726c64006e756d706c61796572730030006d6178706c6179\
    65727300323000686f7374706f727400323535373000686f73746970003132372e302e302e31000001706c61\
    7965725f000000";
const FULL_TWO: &str = "000908070673706c69746e756d008000686f73746e616d65005a6fc3ab27732073657276657220c2a761f09f\
    98800067616d657479706500534d500067616d655f6964004d494e4543524146540076657273696f6e003236\
    2e342e3100706c7567696e7300006d617000776f726c64006e756d706c61796572730032006d6178706c6179\
    65727300323000686f7374706f727400323535373000686f73746970003132372e302e302e31000001706c61\
    7965725f0000416c65780053746576655f320000";

#[test]
fn the_challenge_echoes_the_session_id_as_java_does() {
    let now = Instant::now();
    let mut r = responder(now);
    for (ident, echoed) in [
        ("01020304", "01020304"),
        ("61626364", "61626364"),
        ("00000000", "00000000"),
        ("ffffffff", "efbfbdefbfbdefbfbdefbfbd"),
        ("e2826162", "efbfbd6162"),
        ("eda0807a", "efbfbd7a"),
        ("c2a9e282", "c2a9efbfbd"),
        ("f09f9880", "f09f9880"),
        ("eda04142", "efbfbd4142"),
        ("4142eda0", "4142efbfbd"),
        ("41eda080", "41efbfbd"),
        ("edbfbfed", "efbfbdefbfbd"),
        ("e09f8041", "efbfbdefbfbdefbfbd41"),
        ("41f09f98", "41efbfbd"),
        ("10007f80", "10007fefbfbd"),
        ("c0afe080", "efbfbdefbfbdefbfbdefbfbd"),
        ("f4908080", "efbfbdefbfbdefbfbdefbfbd"),
    ] {
        let ident: [u8; 4] = hex(ident).try_into().unwrap();
        let answer = r.answer(peer(1), &request(9, ident, None, 0), now).unwrap();
        let number = number_of(&answer);
        assert!(number < 1 << 24);
        let mut expected = vec![9];
        expected.extend(hex(echoed));
        string(&mut expected, &number.to_string());
        assert_eq!(answer, expected, "{ident:?}");
    }
}

#[test]
fn the_basic_and_full_responses_are_vanilla_s() {
    let now = Instant::now();
    let names = Names::default();
    let mut r = Responder::new(info(), names.clone(), now);
    let number = Some(handshake(&mut r, 1, IDENT, now));
    let basic = request(0, IDENT, number, 0);
    let full = request(0, IDENT, number, 4);
    assert_eq!(r.answer(peer(1), &basic, now).unwrap(), hex(BASIC_EMPTY));
    let empty = r.answer(peer(1), &full, now).unwrap();
    assert_eq!(empty, hex(FULL_EMPTY));

    *names.lock().unwrap() = vec!["Alex".to_owned(), "Steve_2".to_owned()].into();
    // Basic is never cached, full is for 5 seconds.
    assert_eq!(r.answer(peer(1), &basic, now).unwrap(), hex(BASIC_TWO));
    let other = [9, 8, 7, 6];
    let later = now + Duration::from_millis(4999);
    let second = request(0, other, Some(handshake(&mut r, 2, other, later)), 4);
    let cached = r.answer(peer(2), &second, later).unwrap();
    // Only the session id differs.
    assert_eq!(cached[1..5], other);
    assert_eq!((&cached[..1], &cached[5..]), (&empty[..1], &empty[5..]));
    assert_eq!(
        r.answer(peer(2), &second, now + Duration::from_secs(5))
            .unwrap(),
        hex(FULL_TWO)
    );
    // The session id of the handshake is answered, whatever the request says.
    let lying = request(0, other, number, 0);
    assert_eq!(r.answer(peer(1), &lying, now).unwrap(), hex(BASIC_TWO));
    let lying = request(0, other, number, 4);
    for at in [later, now + Duration::from_secs(60)] {
        assert_eq!(r.answer(peer(1), &lying, at).unwrap()[1..5], IDENT);
    }
}

#[test]
fn only_the_address_of_a_challenge_may_use_it() {
    let now = Instant::now();
    let mut r = responder(now);
    let number = handshake(&mut r, 1, IDENT, now);
    let ask = |r: &mut Responder, port, number| {
        r.answer(peer(port), &request(0, IDENT, Some(number), 0), now)
            .is_some()
    };
    assert!(!ask(&mut r, 2, number));
    assert!(!ask(&mut r, 1, number ^ 1));
    assert!(ask(&mut r, 1, number));
    // As vanilla, which compares its clock with the date and so never expires one.
    let much_later = now + Duration::from_secs(3600);
    let request_ = request(0, IDENT, Some(number), 0);
    assert!(r.answer(peer(1), &request_, much_later).is_some());
    // A new handshake replaces it.
    let new = handshake(&mut r, 1, IDENT, now);
    assert!(new == number || !ask(&mut r, 1, number));
}

#[test]
fn what_is_short_unknown_or_long_is_not_answered_absurdly() {
    let now = Instant::now();
    let mut r = responder(now);
    let number = handshake(&mut r, 1, IDENT, now);
    for silent in [
        &b""[..],
        b"\xFE",
        b"\xFE\xFD",
        // No whole session id.
        b"\xFE\xFD\x09",
        b"\xFE\xFD\x09abc",
        b"\xFE\xFC\x09abcd",
        b"\xFF\xFD\x09abcd",
        b"\xFE\xFD\x05abcd",
        // No whole number: read as 0.
        b"\xFE\xFD\x00\x8a\x02\x03\x04",
    ] {
        assert_eq!(r.answer(peer(1), silent, now), None, "{silent:?}");
    }
    // Port 0 cannot be answered.
    assert_eq!(r.answer(peer(0), &request(9, IDENT, None, 0), now), None);
    // Every other length is the basic response.
    for padding in [1, 3, 5, 3000] {
        let answer = r.answer(peer(1), &request(0, IDENT, Some(number), padding), now);
        assert_eq!(answer.unwrap(), hex(BASIC_EMPTY), "{padding}");
    }
}

/// Without a challenge, the only answer is the handshake's: what a forged address is sent.
#[test]
fn an_answer_to_a_forged_address_is_small() {
    let now = Instant::now();
    let mut r = responder(now);
    let mut longest = 0;
    for byte in 0..=255 {
        let victim = SocketAddr::from(([192, 0, 2, byte], 1));
        let request = request(9, [byte; 4], None, 0);
        let answer = r.answer(victim, &request, now).unwrap();
        longest = longest.max(answer.len());
    }
    // 7 bytes asked: 14 for an ASCII session id, 22 when it is not UTF-8.
    assert!(longest <= 22, "{longest}");
    let ascii = r.answer(peer(999), &request(9, *b"abcd", None, 0), now);
    assert!(ascii.unwrap().len() <= 14);
}

#[test]
fn the_challenges_kept_are_bounded_and_the_recent_ones_stay() {
    let mut challenges = Challenges::default();
    let address = |i: usize| SocketAddr::from((Ipv4Addr::from(i as u32), 1));
    for i in 0..3 * CHALLENGES {
        challenges.insert(address(i), (IDENT, 1));
        assert!(challenges.newer.len() + challenges.older.len() <= CHALLENGES);
        let oldest_kept = i.saturating_sub(CHALLENGES / 2);
        assert!(challenges.get(&address(oldest_kept)).is_some(), "{i}");
    }
    assert!(challenges.get(&address(0)).is_none());
}

#[test]
fn answers_are_limited_by_address_and_in_all() {
    let now = Instant::now();
    let mut limiter = Limiter::new(now);
    let ip = |i: u32| IpAddr::from(Ipv4Addr::from(i));
    for _ in 0..50 {
        assert!(limiter.admit(ip(1), now));
    }
    assert!(!limiter.admit(ip(1), now));
    assert!(limiter.admit(ip(2), now));
    // 1000 in all, 51 of them spent.
    for i in 0..949 {
        assert!(limiter.admit(ip(10 + i), now));
    }
    for i in 0..10_000 {
        assert!(!limiter.admit(ip(100_000 + i), now));
    }
    // Refused addresses are not remembered.
    assert!(limiter.addresses.len() <= PER_SECOND as usize);
    assert!(limiter.admit(ip(1), now + Duration::from_secs(1)));
}

#[test]
fn a_flood_of_handshakes_does_not_shut_out_queries() {
    let now = Instant::now();
    let mut r = responder(now);
    let number = handshake(&mut r, 1, IDENT, now);
    for i in 0..5000 {
        let forged = SocketAddr::from((Ipv4Addr::from(i + 10), 1));
        let answered = r.answer(forged, &request(9, IDENT, None, 0), now);
        assert_eq!(answered.is_some(), i < PER_SECOND - 1, "{i}");
    }
    let basic = request(0, IDENT, Some(number), 0);
    assert!(r.answer(peer(1), &basic, now).is_some());
    for _ in 1..PER_ADDRESS {
        assert!(r.answer(peer(1), &basic, now).is_some());
    }
    assert_eq!(r.answer(peer(1), &basic, now), None);
}

#[test]
fn the_address_given_is_server_ip_or_that_of_the_machine() {
    assert_eq!(
        addresses("192.0.2.7"),
        ("192.0.2.7".into(), "192.0.2.7".into())
    );
    for empty in ["", "0.0.0.0"] {
        let (bound, given) = addresses(empty);
        assert_eq!(bound, "0.0.0.0");
        let given: IpAddr = given.parse().unwrap();
        // The machine's own name always resolves there.
        if cfg!(windows) {
            assert!(!given.is_unspecified());
        }
    }
}

#[test]
fn a_gone_client_is_not_a_socket_error() {
    for kind in [
        ErrorKind::Interrupted,
        ErrorKind::ConnectionReset,
        ErrorKind::ConnectionRefused,
    ] {
        assert!(harmless(kind), "{kind:?}");
    }
    assert!(!harmless(ErrorKind::Other));
    assert!(!harmless(ErrorKind::InvalidInput));
}

/// Bound and released at once: nothing is sent to it.
#[test]
fn the_ipv4_wildcard_listens_for_both_families() {
    let socket = bind(Ipv4Addr::UNSPECIFIED.into(), 0).unwrap();
    // Without IPv6, the fallback is the IPv4 wildcard.
    if socket.local_addr().unwrap().is_ipv6() {
        assert!(!socket2::SockRef::from(&socket).only_v6().unwrap());
    }
    let socket = bind(Ipv4Addr::LOCALHOST.into(), 0).unwrap();
    assert_eq!(socket.local_addr().unwrap().ip(), Ipv4Addr::LOCALHOST);
}

/// Only guards against a hang: nothing is judged by taking less.
const HANG: Duration = Duration::from_secs(60);

/// Once dropped, a query whose thread was not woken still holds its port.
fn dropped(query: Query, ip: IpAddr, port: u16) {
    drop(query);
    let bound = UdpSocket::bind((ip, port));
    assert!(bound.is_ok(), "{ip}: the thread did not stop");
}

fn config(port: i32) -> Config {
    let text = format!("server-ip=127.0.0.1\nquery.port={port}\nmotd=hello");
    let mut properties = Properties::parse(&text).unwrap();
    Config::load(&mut properties).unwrap()
}

/// A client of the query on a real socket.
struct Client(UdpSocket);

impl Client {
    fn new(port: u16) -> Self {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        socket.connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        socket.set_read_timeout(Some(HANG)).unwrap();
        Self(socket)
    }

    fn ask(&self, request: &[u8]) -> Vec<u8> {
        self.0.send(request).unwrap();
        let mut answer = vec![0; 1 << 16];
        let length = self.0.recv(&mut answer).unwrap();
        answer.truncate(length);
        answer
    }

    fn challenge(&self) -> u32 {
        number_of(&self.ask(&request(9, IDENT, None, 0)))
    }
}

#[test]
fn listens_on_a_socket_and_frees_it_when_dropped() {
    let port = free_port();
    let query = start(&config(port.into()), "world", 25570).unwrap();
    let client = Client::new(port);
    let number = Some(client.challenge());
    let basic = client.ask(&request(0, IDENT, number, 0));
    let expected = b"\0\x8a\x02\x03\x04hello\0SMP\0world\x000\x0020\0\xe2\x63127.0.0.1\0";
    assert_eq!(basic, expected);
    query.set_players(vec!["Alex".to_owned()]);
    // A request longer than any honest one is answered too.
    let full = client.ask(&request(0, IDENT, number, 4));
    assert!(full.ends_with(b"\x01player_\0\0Alex\0\0"), "{full:?}");
    let long = client.ask(&request(0, IDENT, number, 3000));
    assert_eq!(long[..5], basic[..5]);

    dropped(query, Ipv4Addr::LOCALHOST.into(), port);
}

/// On Windows, a receive whose time limit expires as a datagram arrives loses it.
#[test]
fn the_socket_waits_without_a_time_limit() {
    let socket = open("127.0.0.1", free_port()).unwrap();
    assert_eq!(socket.read_timeout().unwrap(), None);
}

#[test]
fn a_socket_is_woken_where_it_hears() {
    let at = |ip: IpAddr| SocketAddr::from((ip, 25565));
    let (v4, v6) = (
        at(Ipv4Addr::LOCALHOST.into()),
        at(Ipv6Addr::LOCALHOST.into()),
    );
    assert_eq!(reached_at(at(Ipv4Addr::UNSPECIFIED.into())), [v4]);
    // On Windows, `server-ip=::` hears IPv6 alone.
    assert_eq!(reached_at(at(Ipv6Addr::UNSPECIFIED.into())), [v6, v4]);
    let other = at(Ipv4Addr::new(192, 0, 2, 1).into());
    for address in [v4, v6, other] {
        assert_eq!(reached_at(address), [address]);
    }
    for ip in ["127.0.0.1", "::1"] {
        let port = free_port();
        let query = listen(ip.to_owned(), port, info()).unwrap();
        dropped(query, ip.parse().unwrap(), port);
    }
}

/// Not on Windows, whose firewall asks the user about each program that listens to all.
#[cfg(unix)]
#[test]
fn a_wildcard_address_is_woken_too() {
    for ip in ["0.0.0.0", "::"] {
        let port = free_port();
        let settings = format!("server-ip={ip}\nquery.port={port}");
        let mut properties = Properties::parse(&settings).unwrap();
        let query = start(&Config::load(&mut properties).unwrap(), "world", 25570).unwrap();
        dropped(query, ip.parse().unwrap(), port);
    }
}

/// A response too long for a datagram fails to be sent, which is a socket error.
#[test]
fn the_socket_is_opened_again_after_an_error() {
    let port = free_port();
    let query = start(&config(port.into()), "world", 25570).unwrap();
    let client = Client::new(port);
    let number = client.challenge();
    query.set_players((0..5000).map(|i| format!("player_number_{i}")).collect());
    client.0.send(&request(0, IDENT, Some(number), 4)).unwrap();
    // What arrives while the socket is being replaced is lost.
    let mut answer = [0; 64];
    client
        .0
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let started = Instant::now();
    let again = std::iter::repeat_with(|| started.elapsed())
        .take_while(|&t| t < HANG)
        .any(|_| {
            let sent = client.0.send(&request(9, IDENT, None, 0));
            sent.is_ok() && client.0.recv(&mut answer).is_ok()
        });
    assert!(again, "the query did not come back");
    drop(query);
}

#[test]
fn an_unusable_port_disables_the_query() {
    for port in [0, -1, 65536] {
        assert!(start(&config(port), "world", 25570).is_none(), "{port}");
    }
    let held = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = held.local_addr().unwrap().port();
    assert!(start(&config(port.into()), "world", 25570).is_none());
}

/// `cargo test --release -p blazerod query_flood -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, not a check"]
#[allow(clippy::print_stdout)]
fn query_flood() {
    let now = Instant::now();
    let mut r = responder(now);
    let number = handshake(&mut r, 1, IDENT, now);
    let forged = |i: u32| SocketAddr::from((Ipv4Addr::from(i + 10), 1000));
    let handshake_ = request(9, IDENT, None, 0);
    let wrong = request(0, IDENT, Some(number ^ 1), 4);
    for (name, request_) in [("handshakes", &handshake_), ("wrong numbers", &wrong)] {
        let started = Instant::now();
        let answered = (0..100_000)
            .filter(|&i| r.answer(forged(i), request_, now).is_some())
            .count();
        println!(
            "100 000 forged {name}: {:?}, {answered} answered",
            started.elapsed()
        );
    }
    // The table at its fullest: as if the flood went on.
    let mut challenges = Challenges::default();
    for i in 0..100_000 {
        challenges.insert(forged(i), (IDENT, 1));
    }
    let kept = challenges.newer.capacity() + challenges.older.capacity();
    let entry = size_of::<(SocketAddr, ([u8; 4], u32))>() + 1;
    println!("table: {} KiB at most", kept * entry / 1024);

    // Over a real socket, as fast as one sender can.
    let port = free_port();
    let query = start(&config(port.into()), "world", 25570).unwrap();
    let client = Client::new(port);
    let number = client.challenge();
    let started = Instant::now();
    // What the tick does with the listener, while the burst arrives.
    let names: Vec<_> = (0..100).map(|i| format!("player_{i}")).collect();
    let (mut updates, mut slowest) = (0, Duration::ZERO);
    std::thread::scope(|scope| {
        let burst = scope.spawn(|| {
            for _ in 0..100_000 {
                client.0.send(&handshake_).unwrap();
            }
        });
        while !burst.is_finished() {
            let update = Instant::now();
            query.set_players(names.clone());
            slowest = slowest.max(update.elapsed());
            updates += 1;
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    println!("100 000 datagrams sent in {:?}", started.elapsed());
    println!("{updates} updates of 100 names meanwhile, the slowest {slowest:?}");
    sleep_past_limit();
    let basic = client.ask(&request(0, IDENT, Some(number), 0));
    println!(
        "query answered {:?} after the burst began, {} bytes",
        started.elapsed(),
        basic.len()
    );
    drop(query);
}

fn sleep_past_limit() {
    std::thread::sleep(Duration::from_millis(1100));
}
