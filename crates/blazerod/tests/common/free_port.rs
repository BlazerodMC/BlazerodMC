//! Ports for a server that must be told its own. Shared with the unit tests of the binary.

use std::net::{Ipv4Addr, TcpListener, UdpSocket};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU16, Ordering};

/// Below what Windows and Linux hand out by themselves (from 49152 and 32768): a port the system
/// chose could be given to another program between its release and the start of the server. Above
/// the ports of the game and of RCON.
const PORTS: std::ops::Range<u16> = 26_000..32_000;
const PER_PROCESS: u16 = 50;

/// A port of the loopback which is free in TCP and UDP, and which no other process of tests takes.
pub fn free_port() -> u16 {
    /// The first port of the share of this process, which it holds until its end.
    static SHARE: OnceLock<(u16, TcpListener)> = OnceLock::new();
    static NEXT: AtomicU16 = AtomicU16::new(0);
    let (first, _held) = SHARE.get_or_init(|| {
        let mut firsts = PORTS.step_by(PER_PROCESS.into());
        firsts
            .find_map(|port| Some((port, TcpListener::bind((Ipv4Addr::LOCALHOST, port)).ok()?)))
            .expect("too many processes of tests at once")
    });
    for _ in 1..PER_PROCESS {
        let step = NEXT.fetch_add(1, Ordering::Relaxed);
        let port = first + 1 + step % (PER_PROCESS - 1);
        let at = (Ipv4Addr::LOCALHOST, port);
        if TcpListener::bind(at).is_ok() && UdpSocket::bind(at).is_ok() {
            return port;
        }
    }
    panic!("no port is free after {first}");
}
