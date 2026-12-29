//! Vanilla's JVM shutdown hook: the signals that ask the server to stop.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

/// The request to stop, from the console, a signal or the watchdog.
#[derive(Default)]
pub struct Shutdown {
    requested: AtomicBool,
    status: AtomicU8,
}

impl Shutdown {
    pub fn request(&self) {
        self.requested.store(true, Ordering::Relaxed);
    }

    /// Stops and exits with `status`. Only the first status counts.
    pub fn request_with(&self, status: u8) {
        let _ = self
            .status
            .compare_exchange(0, status, Ordering::Relaxed, Ordering::Relaxed);
        self.request();
    }

    pub fn requested(&self) -> bool {
        self.requested.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> u8 {
        self.status.load(Ordering::Relaxed)
    }
}

/// Stops on Ctrl+C, SIGTERM, SIGHUP, and on Windows when the console closes or the
/// system shuts down. The exit status is the JVM's, 128 plus the signal. As in the
/// JVM, a signal ignored by the parent (`nohup`, `&` in a script) stays ignored.
pub fn listen(shutdown: Arc<Shutdown>) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    // Handlers are installed here, before the server says it is ready.
    let guard = runtime.enter();

    macro_rules! on {
        ($signal:expr, $status:expr) => {
            let mut signal = $signal?;
            let shutdown = shutdown.clone();
            let status = $status;
            runtime.spawn(async move {
                while signal.recv().await.is_some() {
                    shutdown.request_with(status);
                }
            });
        };
    }
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let ignored = ignored_signals();
        for kind in [
            SignalKind::interrupt(),
            SignalKind::terminate(),
            SignalKind::hangup(),
        ] {
            let number = kind.as_raw_value();
            if ignored & (1 << (number - 1)) == 0 {
                on!(signal(kind), 128 + number as u8);
            }
        }
    }
    // For the console closing, tokio holds Windows' handler thread, which gives the
    // process a few seconds to stop before it is killed.
    #[cfg(windows)]
    {
        use tokio::signal::windows;
        // A JVM exits with 130 on Ctrl+C. 143 for the last two assumes it takes them
        // as SIGTERM: not verified.
        on!(windows::ctrl_c(), 130);
        on!(windows::ctrl_break(), 130);
        on!(windows::ctrl_close(), 143);
        on!(windows::ctrl_shutdown(), 143);
    }

    drop(guard);
    std::thread::Builder::new()
        .name("Signal listener".to_owned())
        .spawn(move || runtime.block_on(std::future::pending::<()>()))?;
    Ok(())
}

/// The mask of ignored signals, bit 0 being signal 1. Empty where `/proc` is missing.
#[cfg(unix)]
fn ignored_signals() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            let mask = status.lines().find_map(|l| l.strip_prefix("SigIgn:"))?;
            u64::from_str_radix(mask.trim(), 16).ok()
        })
        .unwrap_or(0)
}
