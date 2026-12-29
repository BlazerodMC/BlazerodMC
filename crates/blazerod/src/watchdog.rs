//! `ServerWatchdog`: a tick running longer than `max-tick-time` kills the server.
//!
//! Vanilla's report holds a dump of every thread's stack. Rust cannot read another
//! thread's stack, so ours only says which tick was late and by how much.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::signals::Shutdown;
use crate::tick::{Heartbeat, Host, NANOS_PER_MILLI, NANOS_PER_TICK};
use crate::{journal, report};

/// Time the stuck tick has to end and the server to stop, before a forced exit.
const MAX_SHUTDOWN_TIME: Duration = Duration::from_secs(10);
/// Time the forced exit still gives to the queued lines.
const FORCED_FLUSH: Duration = Duration::from_secs(2);

/// `Runtime.halt(1)` after `delay`, once the last lines are written.
pub fn force_exit(delay: Duration) -> ! {
    std::thread::sleep(delay);
    journal::flush(FORCED_FLUSH);
    std::process::exit(1);
}

/// Sleeps until a tick is more than `max_tick_millis` past its deadline and returns
/// by how many nanoseconds, or `None` once a stop is requested.
pub fn watch(
    host: &impl Host,
    heartbeat: &Heartbeat,
    shutdown: &Shutdown,
    max_tick_millis: i64,
) -> Option<i64> {
    let max = max_tick_millis.saturating_mul(NANOS_PER_MILLI);
    while !shutdown.requested() {
        let next = heartbeat.next.load(Ordering::Relaxed);
        let delta = host.now() - next;
        if delta > max {
            return Some(delta);
        }
        host.sleep_until(next.saturating_add(max).saturating_add(NANOS_PER_MILLI));
    }
    None
}

/// Vanilla only starts the watchdog for a positive `max-tick-time`.
pub fn spawn(
    host: impl Host + Send + 'static,
    heartbeat: Arc<Heartbeat>,
    shutdown: Arc<Shutdown>,
    max_tick_millis: i64,
    dir: PathBuf,
) -> std::io::Result<()> {
    if max_tick_millis <= 0 {
        return Ok(());
    }
    std::thread::Builder::new()
        .name("Server Watchdog".to_owned())
        .spawn(move || {
            let Some(delta) = watch(&host, &heartbeat, &shutdown, max_tick_millis) else {
                return;
            };
            // Vanilla's `System.exit(1)` lets the shutdown hook stop the server, and
            // halts after 10 s.
            std::thread::spawn(|| force_exit(MAX_SHUTDOWN_TIME));
            let message = format!(
                "A single server tick took {} seconds (should be max {})",
                report::java_fixed(delta as f32 / 1e9, 2),
                report::java_fixed(NANOS_PER_TICK as f32 / 1e9, 2),
            );
            let saved = report::save(&dir, "Watching Server", &message, &heartbeat.times);
            host.error(&message);
            host.error("Considering it to be crashed, server will forcibly shutdown.");
            report::announce(&host, saved);
            shutdown.request_with(1);
        })?;
    Ok(())
}
