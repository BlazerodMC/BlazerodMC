//! `ServerCommonPacketListenerImpl`'s keep alive, for the configuration and play states.

use std::time::Duration;

use tokio::time::Instant;

/// Between two keep alives, and after the last packet of a state.
pub const INTERVAL: Duration = Duration::from_secs(15);

pub struct KeepAliveState {
    /// When the last keep alive was sent, or else when the state started.
    pub last: Instant,
    /// The id of the keep alive not answered yet.
    pub pending: Option<i64>,
    /// In milliseconds.
    pub latency: i32,
}

impl KeepAliveState {
    pub fn new(latency: i32) -> Self {
        Self {
            last: Instant::now(),
            pending: None,
            latency,
        }
    }

    /// `false` for an answer that was not asked for, which is a timeout.
    pub fn answer(&mut self, id: i64) -> bool {
        if self.pending != Some(id) {
            return false;
        }
        self.pending = None;
        let time = self.last.elapsed().as_millis() as i32;
        self.latency = (self.latency.wrapping_mul(3).wrapping_add(time)) / 4;
        true
    }

    /// The id to send now, `Util.getMillis` whose origin is arbitrary.
    pub fn send(&mut self, origin: Instant) -> i64 {
        let id = origin.elapsed().as_millis() as i64;
        self.last = Instant::now();
        self.pending = Some(id);
        id
    }
}
