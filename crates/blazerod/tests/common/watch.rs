//! What a test knows of a connection which ends while it waits for a packet: without it,
//! a kick, a reset and a machine too slow read the same.

use std::fmt::Write as _;
use std::io::{self, ErrorKind};
use std::thread::sleep;
use std::time::{Duration, Instant};

use blazerod_protocol::{configuration, login, play};

use super::{Server, Tail};

pub struct Watch {
    /// The player of the connection.
    name: String,
    log: Tail,
    /// When the last packet came, or the connection was opened.
    at: Instant,
    last: Vec<u8>,
}

impl Watch {
    pub fn new(server: &Server, name: &str) -> Self {
        Self {
            name: name.to_owned(),
            log: server.tail.clone(),
            at: Instant::now(),
            last: Vec::new(),
        }
    }

    pub fn heard(&mut self, body: &[u8]) {
        body.clone_into(&mut self.last);
        self.at = Instant::now();
    }

    /// Why the wait is over: `error` is `None` when the server closed.
    pub fn report(&self, error: Option<&io::Error>) -> String {
        let silence = self.at.elapsed();
        let end = match error.map(io::Error::kind) {
            None => "closed".to_owned(),
            Some(ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted) => "reset".to_owned(),
            Some(ErrorKind::TimedOut | ErrorKind::WouldBlock) => "timed out".to_owned(),
            Some(kind) => format!("failed ({kind})"),
        };
        let mut report = format!(
            "{}: the connection {end}, {silence:.1?} after the last packet",
            self.name
        );
        match disconnect_reason(&self.last) {
            Some(reason) => write!(report, "\ndisconnect: {reason}").unwrap(),
            None => report += "\nno disconnect packet came last",
        }
        // The server says why it closes about when it does.
        sleep(Duration::from_millis(500));
        report += "\nthe last lines of the server:";
        for line in self.log.lock().unwrap().iter() {
            write!(report, "\n  {line}").unwrap();
        }
        report
    }
}

/// The reason of `body`, if it reads as the `disconnect` of any state. The state is not
/// followed: only a whole packet reads.
fn disconnect_reason(body: &[u8]) -> Option<String> {
    // A text in NBT, read by eye: its tags become spaces.
    let text = |bytes: &[u8]| {
        String::from_utf8_lossy(bytes)
            .replace(|c: char| c.is_control(), " ")
            .trim()
            .to_owned()
    };
    if let Ok(play::Clientbound::Disconnect(packet)) = play::Clientbound::decode(body) {
        return Some(text(packet.reason.0));
    }
    if let Ok(configuration::Clientbound::Disconnect(packet)) =
        configuration::Clientbound::decode(body)
    {
        return Some(text(packet.reason.0));
    }
    match login::Clientbound::decode(body) {
        Ok(login::Clientbound::LoginDisconnect(packet)) => Some(packet.reason.0.into_owned()),
        _ => None,
    }
}
