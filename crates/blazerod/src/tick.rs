//! The server tick loop: `MinecraftServer.runServer` and `tickServer`, at 20 ticks per second.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

const NANOS_PER_SECOND: i64 = 1_000_000_000;
/// `computeNextAutosaveInterval`: 300 s of ticks, at 20 a second until told otherwise.
const AUTOSAVE_SECONDS: f32 = 300.0;
const AUTOSAVE_TICKS: u32 = 300 * 20;
pub const NANOS_PER_MILLI: i64 = 1_000_000;
pub const NANOS_PER_TICK: i64 = NANOS_PER_SECOND / 20;
/// Lag, on top of 20 ticks, from which the loop gives up catching up.
const OVERLOADED_THRESHOLD_NANOS: i64 = 20 * NANOS_PER_SECOND / 20;
/// Time, on top of 100 ticks, between two overload warnings.
const OVERLOADED_WARNING_INTERVAL_NANOS: i64 = 10 * NANOS_PER_SECOND;

/// What the loop needs from the outside world, so that tests can simulate time.
pub trait Host {
    /// Monotonic nanoseconds.
    fn now(&self) -> i64;
    fn sleep_until(&self, deadline: i64);
    fn info(&self, line: &str) {
        log::info!("{line}");
    }
    fn warn(&self, line: &str) {
        log::warn!("{line}");
    }
    fn error(&self, line: &str) {
        log::error!("{line}");
    }
}

#[derive(Clone, Copy)]
pub struct System(Instant);

impl System {
    pub fn new() -> Self {
        Self(Instant::now())
    }
}

impl Host for System {
    fn now(&self) -> i64 {
        self.0.elapsed().as_nanos() as i64
    }

    fn sleep_until(&self, deadline: i64) {
        // `thread::sleep` uses a high resolution waitable timer on Windows and
        // `clock_nanosleep` on Linux; `park_timeout` would round to 15.6 ms on Windows.
        let wait = deadline - self.now();
        if wait > 0 {
            std::thread::sleep(Duration::from_nanos(wait as u64));
        }
    }
}

/// Durations of the last 100 ticks, the window of `/tick query`.
pub struct TickTimes([AtomicI64; 100]);

impl TickTimes {
    fn record(&self, tick: u64, nanos: i64) {
        self.0[(tick % 100) as usize].store(nanos, Ordering::Relaxed);
    }

    /// `getAverageTickTimeNanos`: the sum of the window over the ticks it holds.
    pub fn average(&self, ticks: u64) -> i64 {
        let sum: i64 = self.0.iter().map(|t| t.load(Ordering::Relaxed)).sum();
        sum / ticks.clamp(1, 100) as i64
    }

    /// p50, p95 and p99 in nanoseconds, indexed as `TickCommand.tickQuery` does.
    pub fn percentiles(&self) -> [i64; 3] {
        let mut sorted: [i64; 100] = std::array::from_fn(|i| self.0[i].load(Ordering::Relaxed));
        sorted.sort_unstable();
        [sorted[50], sorted[95], sorted[99]]
    }
}

/// What the loop shares with the watchdog thread.
pub struct Heartbeat {
    /// Deadline of the running tick.
    pub next: AtomicI64,
    pub times: TickTimes,
}

pub struct TickLoop<H: Host> {
    host: H,
    heartbeat: Arc<Heartbeat>,
    next: i64,
    last_warning: Option<i64>,
    pause_when_empty_seconds: i32,
    empty_ticks: i32,
    ticks_until_autosave: u32,
    tick_count: u64,
    /// The time of a tick, none while sprinting, and the ticks between two autosaves.
    period: i64,
    autosave_interval: u32,
}

impl<H: Host> TickLoop<H> {
    pub fn new(host: H, pause_when_empty_seconds: i32) -> Self {
        let next = host.now();
        let heartbeat = Heartbeat {
            next: next.into(),
            times: TickTimes(std::array::from_fn(|_| AtomicI64::new(0))),
        };
        Self {
            host,
            heartbeat: Arc::new(heartbeat),
            next,
            last_warning: None,
            pause_when_empty_seconds,
            empty_ticks: 0,
            ticks_until_autosave: AUTOSAVE_TICKS,
            tick_count: 0,
            period: NANOS_PER_TICK,
            autosave_interval: AUTOSAVE_TICKS,
        }
    }

    /// The pace of the ticks from now on (`ServerTickRateManager`): the time of one, none
    /// while sprinting, and the ticks a second which the autosave goes by.
    pub fn set_pace(&mut self, nanos_per_tick: i64, tick_rate: f32) {
        self.period = nanos_per_tick.max(0);
        let rate = match self.period {
            // `computeNextAutosaveInterval` goes by what a sprint makes.
            0 => {
                NANOS_PER_SECOND as f32 / (self.heartbeat.times.average(self.tick_count) + 1) as f32
            }
            _ => tick_rate,
        };
        self.autosave_interval = ((rate * AUTOSAVE_SECONDS) as u32).max(100);
        // `onTickRateChanged`.
        self.ticks_until_autosave = self.ticks_until_autosave.min(self.autosave_interval);
    }

    /// The mean of the last hundred ticks and their percentiles, for `/tick query`.
    pub fn times(&self) -> (i64, [i64; 3]) {
        let times = &self.heartbeat.times;
        (times.average(self.tick_count), times.percentiles())
    }

    pub fn heartbeat(&self) -> Arc<Heartbeat> {
        self.heartbeat.clone()
    }

    /// One turn of the loop: a tick, then the wait for the next one.
    ///
    /// `receive` takes what the connections sent and returns how many players there are,
    /// within the time of the tick. `work` is told whether the server is paused, a paused
    /// tick only serving connections, and whether to save the world.
    pub fn run_once(&mut self, receive: impl FnOnce() -> usize, work: impl FnOnce(bool, bool)) {
        if self.period == 0 {
            // A sprint waits for nothing, and is behind on nothing.
            self.next = self.host.now();
            self.last_warning = Some(self.next);
        } else {
            self.skip_ticks_if_overloaded(self.period);
            self.next += self.period;
        }
        self.heartbeat.next.store(self.next, Ordering::Relaxed);
        self.tick_server(receive, work);
        self.host.sleep_until(self.next);
    }

    fn skip_ticks_if_overloaded(&mut self, period: i64) {
        let behind = self.host.now() - self.next;
        // Vanilla's last warning starts at 0 on a clock with a far origin: the first one is free.
        if behind > OVERLOADED_THRESHOLD_NANOS + 20 * period
            && self.last_warning.is_none_or(|last| {
                self.next - last >= OVERLOADED_WARNING_INTERVAL_NANOS + 100 * period
            })
        {
            let ticks = behind / period;
            self.host.warn(&format!(
                "Can't keep up! Is the server overloaded? Running {}ms or {ticks} ticks behind",
                behind / NANOS_PER_MILLI
            ));
            self.next += ticks * period;
            self.last_warning = Some(self.next);
        }
    }

    fn tick_server(&mut self, receive: impl FnOnce() -> usize, work: impl FnOnce(bool, bool)) {
        let start = self.host.now();
        let players = receive();
        let threshold = self.pause_when_empty_seconds.wrapping_mul(20);
        if threshold > 0 {
            // A sprint is run with nobody there.
            if players == 0 && self.period != 0 {
                self.empty_ticks = self.empty_ticks.saturating_add(1);
            } else {
                self.empty_ticks = 0;
            }
            if self.empty_ticks >= threshold {
                let pausing = self.empty_ticks == threshold;
                if pausing {
                    self.host.info(&format!(
                        "Server empty for {} seconds, pausing",
                        self.pause_when_empty_seconds
                    ));
                    self.ticks_until_autosave = self.autosave_interval;
                }
                work(true, pausing);
                return;
            }
        }
        self.tick_count += 1;
        // A paused server does not count down.
        self.ticks_until_autosave -= 1;
        let autosave = self.ticks_until_autosave == 0;
        if autosave {
            self.ticks_until_autosave = self.autosave_interval;
        }
        work(false, autosave);
        self.heartbeat
            .times
            .record(self.tick_count, self.host.now() - start);
    }
}

#[cfg(test)]
mod pace_tests;
#[cfg(test)]
mod tests;
