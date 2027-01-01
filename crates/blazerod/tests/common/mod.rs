//! The binary on a free port of the loopback, and what speaks to it.

// Only some test binaries go past the login.
#[allow(dead_code)]
pub mod client;
// The client's side of the login encryption, unused by a release build.
#[allow(dead_code)]
pub mod client_crypto;
pub mod free_port;
pub mod service;
// The status and login tests read their sockets themselves.
#[allow(dead_code)]
pub mod watch;

#[path = "../../src/scratch.rs"]
mod scratch;
pub use scratch::Scratch;

use std::cell::Cell;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::marker::PhantomData;
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::sleep;
use std::time::{Duration, Instant};

use blazerod_protocol::handshake::{self, ClientIntent, Intention};
use blazerod_protocol::{Encode, FrameEncoder, McString, VarInt};

pub const PATIENCE: Duration = Duration::from_secs(10);

/// How long a server may take to stop. A debug build takes several times longer to tick
/// and to write what it has generated, and on a few shared cores passed [`PATIENCE`].
pub const STOP_PATIENCE: Duration =
    Duration::from_secs(if cfg!(debug_assertions) { 60 } else { 10 });
/// The last lines a server wrote, as they come.
pub type Tail = Arc<Mutex<VecDeque<String>>>;
/// How many of them are kept.
const TAIL: usize = 30;
/// Where a debug build reads the address of the services, having none otherwise.
pub const DISCOVERY: &str = "BLAZEROD_TEST_DISCOVERY_URL";

/// The program under test. Every test starts it through `blazerod` or `command`.
pub const BINARY: &str = env!("CARGO_BIN_EXE_blazerod");

/// `program`, without services, also for what it starts in turn: whatever the build and the
/// environment, no test reaches Mojang. A test with a stand-in sets `DISCOVERY` again.
pub fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    command.env(DISCOVERY, "");
    command
}

pub fn blazerod() -> Command {
    command(BINARY)
}

/// A new, empty directory, for this test alone.
pub fn temp_dir(name: &str) -> Scratch {
    Scratch::new(name)
}

/// A place among the tests which may have servers running: with all of them at once, a stop
/// takes longer than `PATIENCE`. A test takes one place, however many servers it holds, so
/// that none waits for another while holding it.
pub struct Slot {
    /// Released on the thread which took it.
    _thread: PhantomData<*const ()>,
}

#[derive(Default)]
struct Places {
    taken: usize,
    /// The tests waiting to run alone: no other starts meanwhile.
    alone: usize,
}

static PLACES: (Mutex<Places>, Condvar) =
    (Mutex::new(Places { taken: 0, alone: 0 }), Condvar::new());

thread_local! {
    /// What this thread holds: how many slots, and how many places for them.
    static HELD: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

fn places() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    (cores / 2).max(4)
}

impl Slot {
    fn take(alone: bool) -> Self {
        let (mut slots, mut held) = HELD.get();
        if slots == 0 {
            held = if alone { places() } else { 1 };
            let mut state = PLACES.0.lock().unwrap_or_else(PoisonError::into_inner);
            state.alone += usize::from(alone);
            let mut state = PLACES
                .1
                .wait_while(state, |state| {
                    state.taken + held > places() || (!alone && state.alone > 0)
                })
                .unwrap_or_else(PoisonError::into_inner);
            state.alone -= usize::from(alone);
            state.taken += held;
        }
        slots += 1;
        HELD.set((slots, held));
        Self {
            _thread: PhantomData,
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let (slots, held) = HELD.get();
        HELD.set((slots - 1, held));
        if slots == 1 {
            PLACES
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .taken -= held;
            PLACES.1.notify_all();
        }
    }
}

/// For a test which starts its server without `Server`: held as long as it runs.
pub fn place() -> Slot {
    Slot::take(false)
}

/// For a test whose server has so much to do that it must be the only one: held for the
/// whole test, taken before its first server.
pub fn alone() -> Slot {
    Slot::take(true)
}

pub struct Server {
    pub child: Child,
    pub dir: Scratch,
    pub lines: Receiver<String>,
    pub tail: Tail,
    /// Zero when the server never got to listen.
    pub port: u16,
    /// What was written up to the end of the start.
    pub startup: String,
    /// Dropped after `drop` has ended the process.
    _slot: Slot,
}

impl Server {
    /// Starts on a free port of the loopback, unless `settings` says otherwise.
    pub fn start(name: &str, settings: &str) -> Self {
        Self::start_with(name, settings, &[], |_| {})
    }

    pub fn start_with(
        name: &str,
        settings: &str,
        args: &[&str],
        prepare: impl FnOnce(&Path),
    ) -> Self {
        let dir = Self::directory(name, settings);
        prepare(&dir);
        let mut command = blazerod();
        command.args(args);
        Self::spawn(command, dir)
    }

    /// A new server directory, for a free port of the loopback.
    pub fn directory(name: &str, settings: &str) -> Scratch {
        let dir = temp_dir(name);
        std::fs::write(dir.join("eula.txt"), "eula=true").unwrap();
        // The last value of a key wins.
        // A flat world is the only one players can enter.
        // Vanilla's default, the whitelist, would keep every test client out.
        // Slimes appear by themselves in a flat world, as in vanilla, and would be among what
        // the tests count: no monsters, unless a test asks for them.
        let settings = format!(
            "server-ip=127.0.0.1\nserver-port=0\nlevel-type=flat\nwhite-list=false\n\
             difficulty=peaceful\n{settings}"
        );
        std::fs::write(dir.join("server.properties"), settings).unwrap();
        dir
    }

    pub fn spawn(mut command: Command, dir: Scratch) -> Self {
        let slot = Slot::take(false);
        let mut child = command
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Read on threads, so that a silent server fails the test instead of hanging it.
        let (sender, lines) = mpsc::channel();
        let outputs: [Box<dyn Read + Send>; 2] = [
            Box::new(child.stdout.take().unwrap()),
            Box::new(child.stderr.take().unwrap()),
        ];
        let tail = Tail::default();
        for output in outputs {
            let (sender, tail) = (sender.clone(), tail.clone());
            std::thread::spawn(move || {
                for line in BufReader::new(output).lines() {
                    let line = line.unwrap();
                    let mut last = tail.lock().unwrap_or_else(PoisonError::into_inner);
                    if last.len() == TAIL {
                        last.pop_front();
                    }
                    last.push_back(line.clone());
                    drop(last);
                    let _ = sender.send(line);
                }
            });
        }
        let mut server = Self {
            child,
            dir,
            lines,
            tail,
            port: 0,
            startup: String::new(),
            _slot: slot,
        };
        let ready =
            |line: &str| line.contains("Server started") || line.contains("Stopping server");
        server.startup = server.read_until(ready);
        for line in server.startup.clone().lines() {
            if let Some((_, port)) = line.split_once("]: Listening on port ") {
                server.port = port.parse().unwrap();
            }
        }
        server
    }

    pub fn read_until(&mut self, last: impl Fn(&str) -> bool) -> String {
        let mut output = String::new();
        loop {
            let line = self.lines.recv_timeout(PATIENCE).unwrap_or_else(|_| {
                let _ = self.child.kill();
                panic!("server said nothing more after: {output}");
            });
            output += &line;
            output.push('\n');
            if last(&line) {
                return output;
            }
        }
    }

    pub fn connect(&self) -> TcpStream {
        connect(self.port)
    }

    /// Sends `bytes` on a new connection and returns everything received until the
    /// server closes it.
    pub fn exchange(&self, bytes: &[u8]) -> Vec<u8> {
        let mut stream = self.connect();
        stream.write_all(bytes).unwrap();
        read_to_close(&mut stream)
    }

    pub fn wait(&mut self) -> Option<i32> {
        let deadline = Instant::now() + STOP_PATIENCE;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status.code();
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let tail = self.tail.lock().unwrap_or_else(PoisonError::into_inner);
                let said = tail
                    .iter()
                    .fold(String::new(), |said, line| said + "\n" + line);
                panic!("server did not stop, its last lines:{said}");
            }
            sleep(Duration::from_millis(10));
        }
    }

    pub fn stop(&mut self) {
        self.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(b"stop\n")
            .unwrap();
        assert_eq!(self.wait(), Some(0));
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn connect(port: u16) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(PATIENCE)).unwrap();
    stream
}

/// A reset counts as closed: it is what a server that leaves bytes unread causes.
pub fn read_to_close(stream: &mut TcpStream) -> Vec<u8> {
    let mut received = Vec::new();
    if let Err(error) = stream.read_to_end(&mut received) {
        assert!(
            matches!(
                error.kind(),
                ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
            ),
            "not closed: {error}"
        );
    }
    received
}

pub fn frame(packet: &impl Encode) -> Vec<u8> {
    let mut body = Vec::new();
    packet.encode(&mut body).unwrap();
    let mut frame = Vec::new();
    FrameEncoder::default()
        .encode(&body, None, &mut frame)
        .unwrap();
    frame
}

pub fn intention(protocol: i32, intent: ClientIntent, host: &str) -> Vec<u8> {
    frame(&handshake::Serverbound::Intention(Intention {
        protocol_version: VarInt(protocol),
        host_name: McString(host.into()),
        port: 25565,
        intent,
    }))
}
