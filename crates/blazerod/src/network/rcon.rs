//! Remote console, after vanilla's `RconThread` and `RconClient`. Whoever knows the password
//! has the whole server, and vanilla lets it be guessed without any limit: the limits here are
//! our own. The listener reads those which have not given the password, one thread serves each
//! of the others, and the commands are run by the tick.

use std::collections::HashMap;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv6Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::config::Config;

/// What vanilla reads of one `read` of its `BufferedInputStream`, and the buffer of that.
const MAX_REQUEST: usize = 1460;
const READ_BUFFER: usize = 8192;
/// Characters (UTF-16 units, as Java counts) of a response in one packet.
const CHUNK: usize = 4096;
const AUTH: i32 = 3;
const EXEC: i32 = 2;
const RESPONSE: i32 = 0;
const AUTH_RESPONSE: i32 = 2;

/// Clients served at once, and those which have not given the password, in all and of one
/// source: a newer one takes the place of an older one.
const MAX_CLIENTS: usize = 32;
const MAX_PENDING: usize = 8;
const MAX_PENDING_OF_SOURCE: usize = 3;
/// How long a client has to give the password, and to take what it is sent.
const AUTH_TIME: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 10 });
const WRITE_TIME: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });
/// How long the listener waits when there is nothing to accept.
const WAIT: Duration = Duration::from_millis(10);
/// Wrong passwords one address may give before it is refused, and for how long.
const MAX_FAILURES: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(60);
/// Addresses whose failures are remembered.
const MAX_SOURCES: usize = 4096;

/// A line to run, and where its output goes.
pub struct Command {
    pub line: String,
    pub reply: SyncSender<String>,
}

/// The running listener. Dropping it closes the port and the connections.
pub struct Rcon {
    /// `None` once it stops, which lets go of the clients waiting for an output.
    commands: Option<Receiver<Command>>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Rcon {
    /// The commands received since the last call.
    pub fn commands(&self) -> impl Iterator<Item = Command> {
        let received = self.commands.iter().flat_map(Receiver::try_iter);
        received.take(MAX_CLIENTS)
    }
}

impl Drop for Rcon {
    fn drop(&mut self) {
        self.commands = None;
        self.shared.running.store(false, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
            log::info!("Thread RCON Listener stopped");
        }
    }
}

/// `RconThread.create`. `None`, which is reported, when RCON cannot or must not listen.
pub fn start(config: &Config) -> Option<Rcon> {
    start_with(config, AUTH_TIME, WRITE_TIME)
}

/// What the listener and the threads of its clients share.
struct Shared {
    running: AtomicBool,
    /// [`AUTH_TIME`] and [`WRITE_TIME`], but where a test waits for neither.
    auth_time: Duration,
    write_time: Duration,
    /// The client threads in `read`, for a test to send when one waits.
    #[cfg(test)]
    reading: std::sync::atomic::AtomicUsize,
}

fn start_with(config: &Config, auth_time: Duration, write_time: Duration) -> Option<Rcon> {
    let port = match u16::try_from(config.rcon_port) {
        Ok(port) if port > 0 => port,
        _ => {
            log::warn!(
                "Invalid rcon port {} found in server.properties, rcon disabled!",
                config.rcon_port
            );
            return None;
        }
    };
    let password = config.rcon_password.0.clone();
    if password.is_empty() {
        log::warn!("No rcon password set in server.properties, rcon disabled!");
        return None;
    }
    let server_ip = config.server_ip.as_str();
    let name = if server_ip.is_empty() {
        "0.0.0.0"
    } else {
        server_ip
    };
    // Java listens for both families when asked for the IPv4 wildcard.
    let ip = (name != "0.0.0.0")
        .then(|| super::resolve(name))
        .transpose();
    let listener = ip.and_then(|ip| super::bind(ip, port));
    let listener = listener
        .inspect_err(|error| log::warn!("Unable to initialise RCON on {name}:{port}: {error}"))
        .ok()?;
    let (sender, commands) = mpsc::sync_channel(MAX_CLIENTS);
    let shared = Arc::new(Shared {
        running: AtomicBool::new(true),
        auth_time,
        write_time,
        #[cfg(test)]
        reading: Default::default(),
    });
    let gate = Arc::new(Gate::new(password));
    let flag = shared.clone();
    let thread = std::thread::Builder::new()
        .name("RCON Listener #1".to_owned())
        .spawn(move || listen(&listener, &gate, &sender, &flag))
        .inspect_err(|error| log::warn!("Unable to start the RCON thread: {error}"))
        .ok()?;
    log::info!("Thread RCON Listener started");
    log::info!("RCON running on {name}:{port}");
    Some(Rcon {
        commands: Some(commands),
        shared,
        thread: Some(thread),
    })
}

/// A client which has not given the password. The listener reads it, without blocking: a
/// thread for each would let a flood of connections decide how fast the next is heard.
struct Pending {
    stream: TcpStream,
    ip: IpAddr,
    deadline: Instant,
}

/// What becomes of a client which has not given the password.
enum Heard {
    Waiting,
    Closed,
    /// It gave it, and gets a thread.
    Passed,
}

impl Pending {
    /// Answers what has arrived, if anything has.
    fn hear(&mut self, gate: &Gate) -> Heard {
        let mut buffer = [0; READ_BUFFER];
        let read = match self.stream.read(&mut buffer) {
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                return match Instant::now() < self.deadline {
                    true => Heard::Waiting,
                    false => Heard::Closed,
                };
            }
            Err(_) => return Heard::Closed,
            Ok(read) => read,
        };
        let mut authed = false;
        // Nothing is run without the password, and the answers are too short to block.
        let kept = handle(
            &mut self.stream,
            gate,
            self.ip,
            &mut authed,
            &buffer,
            read,
            &mut |_| None,
        );
        match kept {
            Ok(true) if authed => Heard::Passed,
            Ok(true) if Instant::now() < self.deadline => Heard::Waiting,
            _ => Heard::Closed,
        }
    }
}

/// The listening socket does not block.
fn listen(
    listener: &TcpListener,
    gate: &Arc<Gate>,
    commands: &SyncSender<Command>,
    shared: &Arc<Shared>,
) {
    let mut clients: Vec<Client> = Vec::new();
    let mut pending: Vec<Pending> = Vec::new();
    // Gives the client a thread once it has the password, and forgets it when it is over.
    let settle = |mut client: Pending, clients: &mut Vec<Client>| match client.hear(gate) {
        Heard::Waiting => Some(client),
        Heard::Closed => None,
        Heard::Passed => {
            if clients.len() < MAX_CLIENTS {
                clients.extend(serve(client, gate, commands, shared));
            }
            None
        }
    };
    while shared.running.load(Ordering::Relaxed) {
        clients.retain(|client| !client.thread.is_finished());
        for client in &clients {
            client.line.close_if_late(Instant::now());
        }
        // Heard first: none loses its place while its password waits to be read.
        pending = std::mem::take(&mut pending)
            .into_iter()
            .filter_map(|client| settle(client, &mut clients))
            .collect();
        let (stream, peer) = match listener.accept() {
            Ok(accepted) => accepted,
            Err(error) => {
                if error.kind() != ErrorKind::WouldBlock {
                    log::info!("IO exception: {error}");
                }
                std::thread::sleep(WAIT);
                continue;
            }
        };
        let ip = peer.ip().to_canonical();
        if gate.locked(ip, Instant::now()) || stream.set_nonblocking(true).is_err() {
            continue;
        }
        let client = Pending {
            stream,
            ip,
            deadline: Instant::now() + shared.auth_time,
        };
        if let Some(client) = settle(client, &mut clients) {
            let waiting: Vec<IpAddr> = pending.iter().map(|c| source(c.ip)).collect();
            if let Some(dropped) = to_drop(&waiting, source(ip)) {
                pending.remove(dropped);
            }
            pending.push(client);
        }
    }
    for client in clients {
        // The answer under way is sent first, the one to `stop` among them.
        while !client.thread.is_finished() && !client.line.reading.load(Ordering::SeqCst) {
            std::thread::sleep(WAIT);
        }
        // Not joined: on Windows, its read only returns once the other side has closed too.
        client.line.close();
    }
}

/// Which of those waiting for the password, oldest first, gives up its place to one more of
/// `from`: the oldest of its own source when that one has its share, else, when all the
/// places are taken, the oldest of the source which has the most.
fn to_drop(waiting: &[IpAddr], from: IpAddr) -> Option<usize> {
    let of = |source| waiting.iter().filter(|&&other| other == source).count();
    if of(from) >= MAX_PENDING_OF_SOURCE {
        waiting.iter().position(|&other| other == from)
    } else if waiting.len() >= MAX_PENDING {
        // `max_by_key` keeps the last of equals: reversed, the oldest.
        (0..waiting.len()).rev().max_by_key(|&i| of(waiting[i]))
    } else {
        None
    }
}

fn serve(
    client: Pending,
    gate: &Arc<Gate>,
    commands: &SyncSender<Command>,
    shared: &Arc<Shared>,
) -> Option<Client> {
    let Pending { stream, ip, .. } = client;
    stream.set_nonblocking(false).ok()?;
    stream.set_write_timeout(Some(shared.write_time)).ok()?;
    let line = Arc::new(Line {
        stream,
        reading: AtomicBool::new(false),
        deadline: Mutex::default(),
    });
    let mut socket = Socket {
        line: line.clone(),
        shared: shared.clone(),
    };
    let (gate, commands) = (gate.clone(), commands.clone());
    let name = format!("RCON Client /{ip}");
    let thread = std::thread::Builder::new()
        .name(name.clone())
        .spawn(move || {
            log::info!("Thread {name} started");
            let run = |line| {
                let (reply, output) = mpsc::sync_channel(1);
                commands.send(Command { line, reply }).ok()?;
                output.recv().ok()
            };
            // Errors of the socket end the connection without a word, as in vanilla.
            let _ = converse(&mut socket, &gate, ip, true, run);
            log::info!("Thread {name} shutting down");
        })
        .inspect_err(|error| log::warn!("Unable to start an RCON client thread: {error}"))
        .ok()?;
    Some(Client { thread, line })
}

/// A client which has the password, as the listener sees it.
struct Client {
    thread: JoinHandle<()>,
    line: Arc<Line>,
}

/// What the listener and the thread of a client share.
struct Line {
    stream: TcpStream,
    /// Whether the thread waits for a packet.
    reading: AtomicBool,
    /// When a client which no longer has the password is dropped.
    deadline: Mutex<Option<Instant>>,
}

impl Line {
    fn close(&self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }

    fn close_if_late(&self, now: Instant) {
        let mut deadline = self.deadline.lock().unwrap_or_else(PoisonError::into_inner);
        if deadline.take_if(|at| now >= *at).is_some() {
            self.close();
        }
    }
}

/// The client's side of a conversation.
trait Transport: Read + Write {
    fn set_authed(&mut self, authed: bool);
}

struct Socket {
    line: Arc<Line>,
    shared: Arc<Shared>,
}

impl Read for Socket {
    /// Blocks without a time limit, as vanilla: whatever polls, or wakes before it reads, may find
    /// two packets where a client sent one after the other, and close. (On Windows, a read whose
    /// time limit expires as bytes arrive may also lose them.) The listener closes the connection
    /// of a client which must go.
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.line.reading.store(true, Ordering::SeqCst);
        #[cfg(test)]
        self.shared.reading.fetch_add(1, Ordering::SeqCst);
        let read = (&self.line.stream).read(buffer);
        #[cfg(test)]
        self.shared.reading.fetch_sub(1, Ordering::SeqCst);
        self.line.reading.store(false, Ordering::SeqCst);
        match self.shared.running.load(Ordering::SeqCst) {
            true => read,
            false => Ok(0),
        }
    }
}

impl Write for Socket {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        (&self.line.stream).write(data)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Transport for Socket {
    fn set_authed(&mut self, authed: bool) {
        let deadline = &self.line.deadline;
        let mut deadline = deadline.lock().unwrap_or_else(PoisonError::into_inner);
        if authed {
            *deadline = None;
        } else {
            // A client which gave a wrong password after the right one gets the time again, once.
            deadline.get_or_insert_with(|| Instant::now() + self.shared.auth_time);
        }
    }
}

/// `RconClient.run`, from where the listener left it. `run` gives the output of a command,
/// `None` when the server stops.
fn converse(
    stream: &mut impl Transport,
    gate: &Gate,
    ip: IpAddr,
    mut authed: bool,
    mut run: impl FnMut(String) -> Option<String>,
) -> io::Result<()> {
    let mut buffer = [0; READ_BUFFER];
    loop {
        buffer.fill(0);
        let read = stream.read(&mut buffer)?;
        if !handle(stream, gate, ip, &mut authed, &buffer, read, &mut run)? {
            return Ok(());
        }
        stream.set_authed(authed);
    }
}

/// Answers the packet which one `read` gave: as vanilla, what follows it is lost. `false`
/// when the connection is to be closed.
fn handle(
    stream: &mut impl Write,
    gate: &Gate,
    ip: IpAddr,
    authed: &mut bool,
    buffer: &[u8],
    read: usize,
    run: &mut impl FnMut(String) -> Option<String>,
) -> io::Result<bool> {
    let read = read.min(MAX_REQUEST);
    let Some((id, kind)) = header(buffer, read) else {
        return Ok(false);
    };
    match kind {
        EXEC if *authed => {
            let Some(output) = text(&buffer[..read]).and_then(run) else {
                return Ok(false);
            };
            respond(stream, id, &output)?;
        }
        EXEC => send(stream, -1, AUTH_RESPONSE, "")?,
        AUTH => {
            let Some(password) = text(&buffer[..read]) else {
                return Ok(false);
            };
            let verdict = gate.check(ip, &password, Instant::now());
            if verdict == Verdict::Locked {
                return Ok(false);
            }
            *authed = verdict == Verdict::Right;
            let id = if *authed { id } else { -1 };
            send(stream, id, AUTH_RESPONSE, "")?;
            if verdict == Verdict::Last {
                log::warn!(
                    "Too many wrong RCON passwords from {ip}, refused for {} seconds",
                    LOCKOUT.as_secs()
                );
                return Ok(false);
            }
        }
        _ => respond(stream, id, &format!("Unknown request {kind:x}"))?,
    }
    Ok(true)
}

/// The id and type of a packet, `None` when it is shorter than 10 bytes or not as long as
/// it says.
fn header(buffer: &[u8], read: usize) -> Option<(i32, i32)> {
    let int = |at: usize| {
        let bytes = buffer.get(at..)?.first_chunk()?;
        Some(i32::from_le_bytes(*bytes))
    };
    let complete = read >= 10 && usize::try_from(int(0)?).ok() == Some(read - 4);
    complete.then_some((int(4)?, int(8)?))
}

/// `PktUtils.stringFromByteArray` from the body: up to a NUL, or to before the last byte.
/// `None` where vanilla throws, on a packet too short to have a body.
fn text(packet: &[u8]) -> Option<String> {
    let body = packet.get(12..packet.len().checked_sub(1)?)?;
    let end = body.iter().position(|&b| b == 0).unwrap_or(body.len());
    Some(String::from_utf8_lossy(&body[..end]).into_owned())
}

fn send(stream: &mut impl Write, id: i32, kind: i32, body: &str) -> io::Result<()> {
    // A body is at most a chunk of three bytes a character.
    let length = body.len() as i32 + 10;
    let mut packet = Vec::with_capacity(body.len() + 14);
    for number in [length, id, kind] {
        packet.extend(number.to_le_bytes());
    }
    packet.extend(body.as_bytes());
    packet.extend([0, 0]);
    stream.write_all(&packet)
}

/// `sendCmdResponse`: one packet for each 4096 characters, and one for nothing.
fn respond(stream: &mut impl Write, id: i32, output: &str) -> io::Result<()> {
    let units: Vec<u16> = output.encode_utf16().collect();
    let mut chunks = units.chunks(CHUNK);
    let mut chunk: &[u16] = chunks.next().unwrap_or_default();
    loop {
        // Java writes `?` for half of a surrogate pair.
        let body: String = char::decode_utf16(chunk.iter().copied())
            .map(|c| c.unwrap_or('?'))
            .collect();
        send(stream, id, RESPONSE, &body)?;
        let Some(next) = chunks.next() else {
            return Ok(());
        };
        chunk = next;
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Right,
    Wrong,
    /// Wrong, and the address is refused from now on.
    Last,
    /// The address is refused: the password was not looked at.
    Locked,
}

/// The password, and the addresses which got it wrong.
struct Gate {
    password: String,
    /// How many times, and when the first or the refusal was.
    failures: Mutex<HashMap<IpAddr, (u32, Instant)>>,
}

/// One network is one source: an IPv6 host chooses its addresses in a `/64`.
fn source(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(ip) => IpAddr::V6(Ipv6Addr::from_bits(ip.to_bits() & !u128::from(u64::MAX))),
        v4 => v4,
    }
}

impl Gate {
    fn new(password: String) -> Self {
        Self {
            password,
            failures: Mutex::default(),
        }
    }

    fn locked(&self, ip: IpAddr, now: Instant) -> bool {
        let failures = self.failures.lock().unwrap_or_else(PoisonError::into_inner);
        failures.get(&source(ip)).is_some_and(|&(count, since)| {
            count >= MAX_FAILURES && now.duration_since(since) < LOCKOUT
        })
    }

    fn check(&self, ip: IpAddr, given: &str, now: Instant) -> Verdict {
        // Held over the comparison, so that two connections cannot share a last try.
        let mut failures = self.failures.lock().unwrap_or_else(PoisonError::into_inner);
        let ip = source(ip);
        let (mut count, mut since) = failures.get(&ip).copied().unwrap_or((0, now));
        if now.duration_since(since) >= LOCKOUT {
            (count, since) = (0, now);
        }
        if count >= MAX_FAILURES {
            return Verdict::Locked;
        }
        if same(given.as_bytes(), self.password.as_bytes()) {
            failures.remove(&ip);
            return Verdict::Right;
        }
        count += 1;
        if count == MAX_FAILURES {
            since = now;
        }
        if failures.len() >= MAX_SOURCES && !failures.contains_key(&ip) {
            failures.retain(|_, &mut (_, since)| now.duration_since(since) < LOCKOUT);
            let oldest = failures.iter().min_by_key(|(_, (_, since))| *since);
            if failures.len() >= MAX_SOURCES
                && let Some(&oldest) = oldest.map(|(ip, _)| ip)
            {
                failures.remove(&oldest);
            }
        }
        failures.insert(ip, (count, since));
        if count == MAX_FAILURES {
            Verdict::Last
        } else {
            Verdict::Wrong
        }
    }
}

/// Whether the two are equal, in a time which depends on the length of `given` alone: it says
/// nothing of the password, which must not be empty.
fn same(given: &[u8], password: &[u8]) -> bool {
    let mut difference = given.len() ^ password.len();
    for (byte, expected) in given.iter().zip(password.iter().cycle()) {
        difference |= usize::from(byte ^ expected);
    }
    std::hint::black_box(difference) == 0 && !given.is_empty()
}

#[cfg(test)]
mod tests;
