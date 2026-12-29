//! Vanilla's `ServerConnectionListener`: the TCP listener and one task per connection.
//! It runs on its own threads; what it says to the game goes by the messages of `bridge`.

mod chain;
mod cipher;
mod configuration;
mod connection;
#[cfg(test)]
#[path = "../tests/common/free_port.rs"]
mod free_port;
mod keep_alive;
mod login;
pub(crate) use login::offline_uuid;
pub(crate) use session::Sessions;
mod play;
mod profile_key;
pub(crate) mod query;
mod rate;
pub(crate) mod rcon;
mod room;
mod session;
mod signature_cache;
mod status;

pub(crate) use connection::hyphenated;

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs};
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

use socket2::{Domain, Socket, Type};
use tokio::net::TcpListener;
use tokio::runtime::{Builder, Runtime};

use crate::bridge::Gate;
use crate::config::Config;
use crate::tick::Host;
use status::ServerList;

/// Netty's `ServerBootstrapAcceptor` stops accepting this long after a failed `accept`.
const ACCEPT_RETRY_DELAY: Duration = Duration::from_secs(1);

/// `DedicatedServer.initServer`, with `online-mode=false`.
const OFFLINE_WARNING: [&str; 4] = [
    "**** SERVER IS RUNNING IN OFFLINE/INSECURE MODE!",
    "The server will make no attempt to authenticate usernames. Beware.",
    "While this makes the game possible to play without internet access, it also opens up \
     the ability for hackers to connect with any username they choose.",
    "To change this, set \"online-mode\" to \"true\" in the server.properties file.",
];

/// The running network. Dropping it closes the listener and the connections.
pub struct Network {
    _runtime: Runtime,
    ticks: Arc<AtomicU64>,
    list: Arc<ServerList>,
}

impl Network {
    /// Counts a server tick, paused or not: the login state gives up after some of them.
    pub fn tick(&self) {
        self.ticks.fetch_add(1, Ordering::Relaxed);
    }

    /// What the connections share: the tick publishes the status there.
    pub fn list(&self) -> &ServerList {
        &self.list
    }
}

/// Binds and starts to accept. `None` when the port cannot be bound, which is reported.
pub fn start(
    host: &impl Host,
    config: &Config,
    dir: &Path,
    world_icon: &Path,
    port: i32,
    gate: Gate,
) -> io::Result<Option<Network>> {
    let ip = match config.server_ip.as_str() {
        "" => None,
        name => Some(resolve(name)?),
    };
    let port = u16::try_from(port).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("port out of range:{port}"),
        )
    })?;
    let list = Arc::new(ServerList::new(host, config, dir, world_icon, gate)?);
    let runtime = Builder::new_multi_thread()
        .thread_name_fn(thread_names(config.use_native_transport))
        .enable_all()
        .build()?;
    let name = if config.server_ip.is_empty() {
        "*"
    } else {
        &config.server_ip
    };
    host.info(&format!("Starting Minecraft server on {name}:{port}"));
    let guard = runtime.enter();
    let listener = match bind(ip, port).and_then(TcpListener::from_std) {
        Ok(listener) => listener,
        Err(error) => {
            host.warn("**** FAILED TO BIND TO PORT!");
            host.warn(&format!("The exception was: {error}"));
            host.warn("Perhaps a server is already running on that port?");
            return Ok(None);
        }
    };
    drop(guard);
    if port == 0 {
        host.info(&format!(
            "Listening on port {}",
            listener.local_addr()?.port()
        ));
    }
    if !config.online_mode {
        for line in OFFLINE_WARNING {
            host.warn(line);
        }
    }
    // Fetched from the start, as vanilla's, and only waited for where vanilla asks for
    // them before its first tick: `enforceSecureProfile`, when it builds its status.
    let keys = list.sessions.start_key_fetch();
    if config.online_mode && config.enforce_secure_profile {
        // An error: the thread could not start.
        let _ = keys.recv();
    }
    let ticks = Arc::new(AtomicU64::new(0));
    runtime.spawn(accept(listener, list.clone(), ticks.clone()));
    Ok(Some(Network {
        _runtime: runtime,
        ticks,
        list,
    }))
}

/// `EventLoopGroupHolder`'s thread names, after the transport Netty would take.
fn thread_names(native: bool) -> impl Fn() -> String + Send + Sync + 'static {
    let kind = match std::env::consts::OS {
        "linux" if native => "Epoll",
        "macos" if native => "Kqueue",
        _ => "NIO",
    };
    let count = AtomicUsize::new(0);
    move || format!("Netty {kind} IO #{}", count.fetch_add(1, Ordering::Relaxed))
}

/// `InetAddress.getByName`, which puts IPv4 addresses first by default.
fn resolve(name: &str) -> io::Result<IpAddr> {
    let bare = name.strip_prefix('[').and_then(|n| n.strip_suffix(']'));
    let found: Vec<SocketAddr> = (bare.unwrap_or(name), 0).to_socket_addrs()?.collect();
    prefer_ipv4(&found)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("unknown host: {name}")))
}

fn prefer_ipv4(found: &[SocketAddr]) -> Option<IpAddr> {
    let address = found.iter().find(|a| a.is_ipv4()).or(found.first());
    address.map(SocketAddr::ip)
}

/// Java takes its listening address exclusively on Windows, which only `unsafe` code can
/// ask for. Binding the addresses another server is most likely to hold finds it instead;
/// one that listens on a single network interface goes unnoticed.
#[cfg(windows)]
fn check_free(ip: Option<IpAddr>, port: u16) -> io::Result<()> {
    let any = match ip {
        Some(IpAddr::V6(_)) => IpAddr::V6(Ipv6Addr::UNSPECIFIED),
        _ => IpAddr::V4(Ipv4Addr::UNSPECIFIED),
    };
    let loopback = ip.is_none().then_some(IpAddr::V4(Ipv4Addr::LOCALHOST));
    for address in std::iter::once(any).chain(loopback) {
        let address = SocketAddr::new(address, port);
        // Bound but not listening, and released right away.
        let socket = Socket::new(Domain::for_address(address), Type::STREAM, None)?;
        socket.bind(&address.into())?;
    }
    Ok(())
}

/// Without an address, listens for IPv4 and IPv6 on one socket, as Java does.
fn bind(ip: Option<IpAddr>, port: u16) -> io::Result<std::net::TcpListener> {
    #[cfg(windows)]
    if port != 0 {
        check_free(ip, port)?;
    }
    let (socket, address) = socket(ip, port)?;
    // As Java: a restart must not wait for old connections to leave `TIME_WAIT`. On
    // Windows the option would instead let two servers share the port.
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    socket.bind(&address.into())?;
    socket.listen(1024)?;
    socket.set_nonblocking(true)?;
    Ok(socket.into())
}

/// The socket to listen with, and where to bind it.
fn socket(ip: Option<IpAddr>, port: u16) -> io::Result<(Socket, SocketAddr)> {
    let dual = ip
        .is_none()
        .then(|| Socket::new(Domain::IPV6, Type::STREAM, None).ok())
        .flatten()
        .filter(|socket| socket.set_only_v6(false).is_ok());
    let (socket, ip) = match (dual, ip) {
        (Some(socket), _) => (socket, IpAddr::V6(Ipv6Addr::UNSPECIFIED)),
        (None, ip) => {
            let ip = ip.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
            let domain = Domain::for_address(SocketAddr::new(ip, port));
            (Socket::new(domain, Type::STREAM, None)?, ip)
        }
    };
    Ok((socket, SocketAddr::new(ip, port)))
}

async fn accept(listener: TcpListener, list: Arc<ServerList>, ticks: Arc<AtomicU64>) {
    // `ServerConnectionListener`'s session id: drawn for the first login that needs it, and
    // forgotten once every connection is closed.
    let mut session = Weak::new();
    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                // Best effort, as in vanilla.
                let _ = stream.set_nodelay(true);
                let held = session
                    .upgrade()
                    .unwrap_or_else(|| Arc::new(OnceLock::new()));
                session = Arc::downgrade(&held);
                let serve = connection::serve(stream, peer, list.clone(), held, ticks.clone());
                tokio::spawn(serve);
            }
            // Typically too many open files: waiting lets connections close.
            Err(error) => {
                log::warn!("Failed to accept a connection: {error}");
                tokio::time::sleep(ACCEPT_RETRY_DELAY).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_resolves_to_its_ipv4_address_first() {
        let v6: SocketAddr = "[::1]:0".parse().unwrap();
        let v4: SocketAddr = "127.0.0.1:0".parse().unwrap();
        assert_eq!(prefer_ipv4(&[v6, v4]), Some(v4.ip()));
        assert_eq!(prefer_ipv4(&[v6]), Some(v6.ip()));
        assert_eq!(prefer_ipv4(&[]), None);
    }

    /// Nothing listens here: only the sockets are looked at.
    #[test]
    fn no_address_means_one_socket_for_ipv4_and_ipv6() {
        let (socket, address) = socket(None, 1).unwrap();
        // Without IPv6, the fallback is the IPv4 wildcard.
        if address.is_ipv6() {
            assert_eq!(address, "[::]:1".parse().unwrap());
            assert!(!socket.only_v6().unwrap());
        } else {
            assert_eq!(address, "0.0.0.0:1".parse().unwrap());
        }
        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let (_, address) = super::socket(Some(ip), 1).unwrap();
        assert_eq!(address, SocketAddr::new(ip, 1));
    }

    /// Bound but never listening, so nothing is reachable from outside.
    #[cfg(windows)]
    #[test]
    fn an_ipv6_address_ignores_the_ipv4_port() {
        let held = Socket::new(Domain::IPV4, Type::STREAM, None).unwrap();
        held.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)).into())
            .unwrap();
        let port = held.local_addr().unwrap().as_socket().unwrap().port();
        check_free(Some(IpAddr::V6(Ipv6Addr::LOCALHOST)), port).unwrap();
        check_free(Some(IpAddr::V4(Ipv4Addr::LOCALHOST)), port).unwrap_err();
    }

    #[test]
    fn threads_are_named_after_netty_transports() {
        let native = match std::env::consts::OS {
            "linux" => "Epoll",
            "macos" => "Kqueue",
            _ => "NIO",
        };
        for (use_native, kind) in [(true, native), (false, "NIO")] {
            let names = super::thread_names(use_native);
            assert_eq!(names(), format!("Netty {kind} IO #0"));
            assert_eq!(names(), format!("Netty {kind} IO #1"));
        }
    }
}
