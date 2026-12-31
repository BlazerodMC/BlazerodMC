//! Offline test client: it plays scenarios against a local server and keeps the trace of received
//! packets. It only connects to the machine itself.

#![forbid(unsafe_code)]

mod canonical;
mod client;
mod diff;
mod gaps;
mod load;
mod motion;
mod rules;
mod scenario;
pub mod server;
mod twin;
mod world;
mod worlddiff;

pub use client::Bot;
pub use diff::{compare, diff};
pub use load::{Summary, load};
pub use scenario::{SCENARIOS, run};
pub use twin::twin;
pub use world::{Servers, compare_world};
pub use worlddiff::diff_worlds;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

pub type Result<T = ()> = std::result::Result<T, String>;

/// A loopback address, the only kind a bot can connect to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local(SocketAddr);

impl Local {
    pub fn new(address: SocketAddr) -> Result<Self> {
        if !address.ip().is_loopback() {
            return Err(format!("{address} is not a loopback address: rejected"));
        }
        Ok(Self(address))
    }

    /// `127.0.0.1:port`, `[::1]:port` or `localhost:port`. No name is resolved.
    pub fn parse(text: &str) -> Result<Self> {
        let address: Option<SocketAddr> = match text.strip_prefix("localhost:") {
            Some(port) => (port.parse().ok())
                .map(|port| SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port)),
            None => text.parse().ok(),
        };
        Self::new(address.ok_or_else(|| format!("unreadable or non-local address: {text}"))?)
    }

    pub fn address(self) -> SocketAddr {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loopback_addresses_are_accepted() {
        for local in ["127.0.0.1:1", "127.8.0.1:2", "[::1]:3", "localhost:4"] {
            assert!(Local::parse(local).is_ok(), "{local}");
        }
        for other in [
            "192.168.1.2:25565",
            "0.0.0.0:1",
            "8.8.8.8:1",
            "[::ffff:127.0.0.1]:1",
            "example.com:25565",
            "127.0.0.1",
        ] {
            assert!(Local::parse(other).is_err(), "{other}");
        }
    }
}
