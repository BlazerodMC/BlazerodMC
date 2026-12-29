//! The GS4 query protocol over UDP, after vanilla's `QueryThreadGs4`, which server lists and
//! monitoring tools speak. One thread, which the tick only hands the names of the players.

use std::collections::HashMap;
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use blazerod_protocol::VERSION_NAME;
use socket2::{Domain, Socket, Type};

use crate::config::Config;

/// How long a full response is served again (`buildRuleResponse`).
const CACHE: Duration = Duration::from_secs(5);
/// How often the thread is woken when the server stops, and for how long.
const WAKE: Duration = Duration::from_millis(5);
const WAKES: u32 = 1000;
/// Challenges kept: vanilla never drops one, so forged addresses grow its table without end.
/// The last half of this many are always kept, over 30 s at the handshake rate below.
const CHALLENGES: usize = 65_536;
/// Answers of each kind per second, to one address and to all.
const PER_ADDRESS: u32 = 50;
const PER_SECOND: u32 = 1000;

/// The names of the players, in the order they joined.
type Names = Arc<Mutex<Arc<[String]>>>;

/// The running listener. Dropping it stops the thread and closes the socket.
pub struct Query {
    names: Names,
    running: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Where the thread hears this machine, to wake it.
    addresses: Vec<SocketAddr>,
}

impl Query {
    /// Called by the tick when the players change.
    pub fn set_players(&self, names: Vec<String>) {
        *self.names.lock().unwrap_or_else(PoisonError::into_inner) = names.into();
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        let Some(thread) = self.thread.take() else {
            return;
        };
        for _ in 0..WAKES {
            if thread.is_finished() {
                log::info!("Thread Query Listener stopped");
                return;
            }
            // Its receive has no time limit: on Windows, one that expires as a datagram arrives
            // loses it. Again each time, as a datagram may be lost.
            for &address in &self.addresses {
                let _ = wake(address);
            }
            std::thread::sleep(WAKE);
        }
        log::warn!("The query thread does not stop");
    }
}

/// `QueryThreadGs4.create`. `None`, which is reported, when the port cannot be used.
pub fn start(config: &Config, world_name: &str, server_port: i32) -> Option<Query> {
    let port = match u16::try_from(config.query_port) {
        Ok(port) if port > 0 => port,
        _ => {
            log::warn!(
                "Invalid query port {} found in server.properties (queries disabled)",
                config.query_port
            );
            return None;
        }
    };
    let (ip, host_ip) = addresses(&config.server_ip);
    let info = Info {
        motd: config.motd.clone(),
        world: world_name.to_owned(),
        max_players: config.max_players,
        // Java casts to a `short`.
        server_port: server_port as u16,
        host_ip,
    };
    listen(ip, port, info)
}

fn listen(ip: String, port: u16, info: Info) -> Option<Query> {
    let socket = open(&ip, port)?;
    let addresses = reached_at(socket.local_addr().ok()?);
    let names = Names::default();
    let running = Arc::new(AtomicBool::new(true));
    let responder = Responder::new(info, names.clone(), Instant::now());
    let flag = running.clone();
    let thread = std::thread::Builder::new()
        .name("Query Listener #1".to_owned())
        .spawn(move || serve(socket, &ip, port, responder, &flag))
        .inspect_err(|error| log::warn!("Unable to start the query thread: {error}"))
        .ok()?;
    log::info!("Thread Query Listener started");
    Some(Query {
        names,
        running,
        thread: Some(thread),
        addresses,
    })
}

/// Where to listen, and the address the answers give.
fn addresses(server_ip: &str) -> (String, String) {
    if !server_ip.is_empty() && server_ip != "0.0.0.0" {
        return (server_ip.to_owned(), server_ip.to_owned());
    }
    let wildcard = Ipv4Addr::UNSPECIFIED.to_string();
    // `InetAddress.getLocalHost`: what the name of the machine resolves to.
    #[cfg(unix)]
    let name = rustix::system::uname()
        .nodename()
        .to_string_lossy()
        .into_owned();
    // Windows resolves an empty name to the same addresses, and `COMPUTERNAME` is cut at
    // 15 characters.
    #[cfg(not(unix))]
    let name = String::new();
    let local = super::resolve(&name);
    let local = local.map(|ip| ip.to_string()).unwrap_or_else(|error| {
        log::warn!(
            "Unable to determine local host IP, please set server-ip in server.properties: {error}"
        );
        wildcard.clone()
    });
    (wildcard, local)
}

/// Where this machine can send to a socket which listens at `address`. The IPv6 wildcard may hear
/// IPv6 alone, and also stands for both families, of which the machine may lack one.
fn reached_at(address: SocketAddr) -> Vec<SocketAddr> {
    if !address.ip().is_unspecified() {
        return vec![address];
    }
    let v4 = SocketAddr::from((Ipv4Addr::LOCALHOST, address.port()));
    let v6 = SocketAddr::from((Ipv6Addr::LOCALHOST, address.port()));
    match address {
        SocketAddr::V4(_) => vec![v4],
        SocketAddr::V6(_) => vec![v6, v4],
    }
}

/// An empty datagram, which gets no answer, from the address it goes to: it is this machine's.
fn wake(address: SocketAddr) -> io::Result<usize> {
    let mut from = address;
    from.set_port(0);
    UdpSocket::bind(from)?.send_to(&[], address)
}

/// `initSocket`.
fn open(ip: &str, port: u16) -> Option<UdpSocket> {
    super::resolve(ip)
        .and_then(|ip| bind(ip, port))
        .inspect_err(|error| {
            log::warn!("Unable to initialise query system on {ip}:{port}: {error}")
        })
        .ok()
}

/// As Java, which listens for both families when asked for the IPv4 wildcard.
fn bind(ip: IpAddr, port: u16) -> io::Result<UdpSocket> {
    if ip == Ipv4Addr::UNSPECIFIED
        && let Ok(socket) = Socket::new(Domain::IPV6, Type::DGRAM, None)
        && socket.set_only_v6(false).is_ok()
    {
        socket.bind(&SocketAddr::from((Ipv6Addr::UNSPECIFIED, port)).into())?;
        return Ok(socket.into());
    }
    UdpSocket::bind((ip, port))
}

/// An interruption, or what Java calls `PortUnreachableException`: Windows reports on a later
/// call that a client was gone when its answer arrived.
fn harmless(kind: ErrorKind) -> bool {
    matches!(
        kind,
        ErrorKind::Interrupted | ErrorKind::ConnectionReset | ErrorKind::ConnectionRefused
    )
}

fn serve(
    mut socket: UdpSocket,
    ip: &str,
    port: u16,
    mut responder: Responder,
    running: &AtomicBool,
) {
    log::info!("Query running on {ip}:{port}");
    // Room for any datagram: Windows fails a `receive` whose buffer is too short. Vanilla
    // cuts at 1460 bytes, which changes no answer: beyond 15, every length is read the same.
    let mut buffer = vec![0; 1 << 16];
    while running.load(Ordering::Relaxed) {
        let done = socket.recv_from(&mut buffer).and_then(|(length, peer)| {
            match responder.answer(peer, &buffer[..length], Instant::now()) {
                Some(answer) => socket.send_to(&answer, peer).map(|_| ()),
                None => Ok(()),
            }
        });
        let Err(error) = done else { continue };
        if harmless(error.kind()) {
            continue;
        }
        log::warn!("Unexpected exception: {error}");
        // Closed first: vanilla keeps the old socket, so its new one never binds.
        drop(socket);
        match open(ip, port) {
            Some(new) => socket = new,
            None => {
                log::error!("Failed to recover from exception, shutting down!");
                return;
            }
        }
    }
}

/// What does not change while the server runs.
struct Info {
    motd: String,
    world: String,
    max_players: i32,
    server_port: u16,
    host_ip: String,
}

/// Everything but the socket.
struct Responder {
    info: Info,
    names: Names,
    challenges: Challenges,
    handshakes: Limiter,
    queries: Limiter,
    /// The full response and when it was built.
    full: Option<(Instant, Vec<u8>)>,
}

impl Responder {
    fn new(info: Info, names: Names, now: Instant) -> Self {
        Self {
            info,
            names,
            challenges: Challenges::default(),
            handshakes: Limiter::new(now),
            queries: Limiter::new(now),
            full: None,
        }
    }

    /// `processPacket`.
    fn answer(&mut self, peer: SocketAddr, request: &[u8], now: Instant) -> Option<Vec<u8>> {
        let [0xFE, 0xFD, kind, rest @ ..] = request else {
            return None;
        };
        match kind {
            // Nothing can be sent to port 0, which only a forged datagram comes from.
            _ if peer.port() == 0 => None,
            9 => {
                // Vanilla answers without a whole session id, with what the last datagram
                // left in its buffer; no client sends that.
                let &ident = rest.first_chunk::<4>()?;
                if !self.handshakes.admit(peer.ip(), now) {
                    return None;
                }
                let number = getrandom::u32().ok()? % (1 << 24);
                self.challenges.insert(peer, (ident, number));
                Some(challenge_response(ident, number))
            }
            0 => {
                let (ident, number) = self.challenges.get(&peer)?;
                // Read after the session id of this request, 0 when it is too short.
                let sent = rest.get(4..).and_then(|r| r.first_chunk());
                if sent.map_or(0, |&bytes| u32::from_be_bytes(bytes)) != number
                    || !self.queries.admit(peer.ip(), now)
                {
                    return None;
                }
                // The session id of the handshake, not of this request.
                Some(if request.len() == 15 {
                    self.full(ident, now)
                } else {
                    self.basic(ident)
                })
            }
            _ => None,
        }
    }

    fn players(&self) -> Arc<[String]> {
        self.names
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn basic(&self, ident: [u8; 4]) -> Vec<u8> {
        let info = &self.info;
        let mut out = vec![0];
        out.extend(ident);
        let online = self.players().len().to_string();
        let max = info.max_players.to_string();
        for text in [&info.motd, "SMP", &info.world, &online, &max] {
            string(&mut out, text);
        }
        out.extend(info.server_port.to_le_bytes());
        string(&mut out, &info.host_ip);
        out
    }

    /// `buildRuleResponse`: only the session id changes in what is served again.
    fn full(&mut self, ident: [u8; 4], now: Instant) -> Vec<u8> {
        if let Some((built, response)) = &mut self.full
            && now < *built + CACHE
        {
            response[1..5].copy_from_slice(&ident);
            return response.clone();
        }
        let (info, players) = (&self.info, self.players());
        let mut out = vec![0];
        out.extend(ident);
        string(&mut out, "splitnum");
        out.extend([128, 0]);
        for (key, value) in [
            ("hostname", info.motd.as_str()),
            ("gametype", "SMP"),
            ("game_id", "MINECRAFT"),
            ("version", VERSION_NAME),
            ("plugins", ""),
            ("map", &info.world),
            ("numplayers", &players.len().to_string()),
            ("maxplayers", &info.max_players.to_string()),
            ("hostport", &info.server_port.to_string()),
            ("hostip", &info.host_ip),
        ] {
            string(&mut out, key);
            string(&mut out, value);
        }
        out.extend([0, 1]);
        string(&mut out, "player_");
        out.push(0);
        for name in players.iter() {
            string(&mut out, name);
        }
        out.push(0);
        self.full = Some((now, out.clone()));
        out
    }
}

/// `NetworkDataOutputStream.writeString`.
fn string(out: &mut Vec<u8>, text: &str) {
    out.extend(text.as_bytes());
    out.push(0);
}

/// Vanilla makes a `String` of the session id and encodes it again, which replaces what is
/// not UTF-8.
fn challenge_response(ident: [u8; 4], number: u32) -> Vec<u8> {
    let mut out = vec![9];
    let mut rest = &ident[..];
    // Java takes the start of an encoded surrogate, with what follows it, for one malformed
    // sequence, where Rust sees two or three.
    while let Some(at) = rest
        .windows(2)
        .position(|w| matches!(w, [0xED, 0xA0..=0xBF]))
    {
        out.extend(String::from_utf8_lossy(&rest[..at]).bytes());
        out.extend("\u{FFFD}".bytes());
        let third = matches!(rest.get(at + 2), Some(0x80..=0xBF));
        rest = &rest[at + 2 + usize::from(third)..];
    }
    out.extend(String::from_utf8_lossy(rest).bytes());
    string(&mut out, &number.to_string());
    out
}

/// The session id and the number of each address. Two generations: when the newer one is
/// full, the older one goes.
#[derive(Default)]
struct Challenges {
    newer: HashMap<SocketAddr, ([u8; 4], u32)>,
    older: HashMap<SocketAddr, ([u8; 4], u32)>,
}

impl Challenges {
    fn insert(&mut self, peer: SocketAddr, challenge: ([u8; 4], u32)) {
        if self.newer.len() >= CHALLENGES / 2 {
            self.older = std::mem::take(&mut self.newer);
        }
        self.newer.insert(peer, challenge);
    }

    fn get(&self, peer: &SocketAddr) -> Option<([u8; 4], u32)> {
        self.newer
            .get(peer)
            .or_else(|| self.older.get(peer))
            .copied()
    }
}

/// A budget of answers, renewed every second.
struct Limiter {
    since: Instant,
    total: u32,
    addresses: HashMap<IpAddr, u32>,
}

impl Limiter {
    fn new(since: Instant) -> Self {
        Self {
            since,
            total: 0,
            addresses: HashMap::new(),
        }
    }

    fn admit(&mut self, ip: IpAddr, now: Instant) -> bool {
        if now.duration_since(self.since) >= Duration::from_secs(1) {
            (self.since, self.total) = (now, 0);
            self.addresses.clear();
        }
        // Checked first, so that no more addresses than the budget are remembered.
        if self.total >= PER_SECOND {
            return false;
        }
        let count = self.addresses.entry(ip).or_default();
        if *count >= PER_ADDRESS {
            return false;
        }
        *count += 1;
        self.total += 1;
        true
    }
}

#[cfg(test)]
mod tests;
