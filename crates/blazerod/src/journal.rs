//! The server log, as vanilla's `log4j2.xml` configures it: each line goes to the console
//! and to `logs/latest.log`, which is archived at every start and at midnight.
//!
//! Vanilla writes on the calling thread. Here a call only formats and queues the line, and
//! one thread per output writes it, so that a slow console or disk delays neither the tick
//! nor the other output. A kill or an abort loses the lines still queued.

mod file;
#[cfg(test)]
mod tests;

use std::backtrace::Backtrace;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{self, BufWriter, Write};
use std::panic::{self, PanicHookInfo};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use chrono::{Local, NaiveDate, NaiveDateTime, Offset, TimeDelta, TimeZone, Timelike, Utc};
use log::{Level, LevelFilter, Log, Metadata, Record};

use file::{Compressing, LogFile};

/// Bytes of queued lines an output may hold back. Beyond it the oldest are dropped: the caller
/// never waits, and the last lines before a stop or a crash are the ones that remain.
const CAPACITY: usize = 4 << 20;
/// Time a stop waits for the outputs in all; a console nobody reads must not prevent the
/// exit.
const FLUSH_TIMEOUT: Duration = Duration::from_secs(5);
/// Time a stop then waits for the compression of the archives. Vanilla waits for its end.
/// Stopping in the middle loses nothing here, so this only bounds a huge or stuck one; a
/// wait is still worth it, or a server restarted over and over would never finish.
const COMPRESSION_TIMEOUT: Duration = Duration::from_secs(60);
/// Java's `%n`.
pub const END_OF_LINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

static JOURNAL: OnceLock<Journal> = OnceLock::new();

thread_local! {
    static THREAD_NAME: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// Whether a panic of this thread is about to be caught by [`catch`].
    static CATCHING: Cell<bool> = const { Cell::new(false) };
    static LAST_PANIC: RefCell<String> = const { RefCell::new(String::new()) };
    /// A second since the epoch, and the offset of local time during it.
    static OFFSET: Cell<(i64, i32)> = const { Cell::new((i64::MIN, 0)) };
}

struct Line {
    text: String,
    day: NaiveDate,
}

impl Line {
    /// The memory it takes, roughly.
    fn cost(&self) -> usize {
        // The text, the line and the two counts of its `Arc`.
        self.text.capacity() + size_of::<Self>() + 2 * size_of::<usize>()
    }
}

/// `Local::now()`, which reads the time zone on every call: most of its cost. The offset
/// only changes on a whole second, so it is kept for the second.
fn local_time(utc: chrono::DateTime<Utc>) -> NaiveDateTime {
    let second = utc.timestamp();
    let (cached, mut offset) = OFFSET.get();
    if cached != second {
        let zone = Local.offset_from_utc_datetime(&utc.naive_utc());
        offset = zone.fix().local_minus_utc();
        OFFSET.set((second, offset));
    }
    utc.naive_utc() + TimeDelta::seconds(offset.into())
}

fn local_now() -> NaiveDateTime {
    local_time(Utc::now())
}

/// The lines of a multiline text, ended as Java ends those of a stack trace.
pub fn lines(text: &str) -> String {
    text.trim_end()
        .replace("\r\n", "\n")
        .replace('\n', END_OF_LINE)
}

/// `[%d{HH:mm:ss}] [%t/%level]: %msg%n`.
fn format_line(
    now: NaiveDateTime,
    thread: &str,
    level: Level,
    message: &std::fmt::Arguments,
) -> Line {
    let (hour, minute, second) = (now.hour(), now.minute(), now.second());
    let text =
        format!("[{hour:02}:{minute:02}:{second:02}] [{thread}/{level}]: {message}{END_OF_LINE}");
    Line {
        text,
        day: now.date(),
    }
}

#[derive(Default)]
struct Pending {
    lines: VecDeque<Arc<Line>>,
    bytes: usize,
    dropped: u64,
    writing: bool,
}

/// The lines one output has yet to write.
struct Queue {
    pending: Mutex<Pending>,
    changed: Condvar,
    capacity: usize,
}

impl Queue {
    /// Starts the thread that hands the lines to `write`, in order.
    fn start(
        name: &str,
        capacity: usize,
        mut write: impl FnMut(&[Arc<Line>]) + Send + 'static,
    ) -> io::Result<Arc<Self>> {
        let queue = Arc::new(Self {
            pending: Mutex::default(),
            changed: Condvar::new(),
            capacity,
        });
        let writer = queue.clone();
        thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                loop {
                    let mut lines = writer.take();
                    write(lines.make_contiguous());
                    writer.lock().writing = false;
                    writer.changed.notify_all();
                }
            })?;
        Ok(queue)
    }

    fn lock(&self) -> MutexGuard<'_, Pending> {
        // Nothing can panic with the lock held.
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn push(&self, line: Arc<Line>) {
        let mut pending = self.lock();
        // The writer only sleeps on an empty queue.
        let wake = pending.lines.is_empty();
        pending.bytes += line.cost();
        pending.lines.push_back(line);
        while pending.bytes > self.capacity && pending.lines.len() > 1 {
            if let Some(oldest) = pending.lines.pop_front() {
                pending.bytes -= oldest.cost();
                pending.dropped += 1;
            }
        }
        drop(pending);
        if wake {
            self.changed.notify_all();
        }
    }

    /// Waits for lines, and says where some were dropped.
    fn take(&self) -> VecDeque<Arc<Line>> {
        let mut pending = self
            .changed
            .wait_while(self.lock(), |pending| pending.lines.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        pending.writing = true;
        pending.bytes = 0;
        let dropped = std::mem::take(&mut pending.dropped);
        let mut lines = std::mem::take(&mut pending.lines);
        drop(pending);
        if dropped > 0 {
            let notice = format_line(
                local_now(),
                "Server log",
                Level::Warn,
                &format_args!("{dropped} lines were dropped here: the output was too slow"),
            );
            lines.push_front(Arc::new(notice));
        }
        lines
    }

    /// Whether everything was written before `deadline`.
    fn flush(&self, deadline: Instant) -> bool {
        let wait = deadline.saturating_duration_since(Instant::now());
        let (_pending, result) = self
            .changed
            .wait_timeout_while(self.lock(), wait, |pending| {
                pending.writing || !pending.lines.is_empty()
            })
            .unwrap_or_else(PoisonError::into_inner);
        !result.timed_out()
    }
}

struct Journal {
    console: Arc<Queue>,
    file: Arc<Queue>,
    compressing: Arc<Compressing>,
}

impl Journal {
    fn start(folder: &Path) -> io::Result<Self> {
        // A closed stream is ignored, as Java's `PrintStream` does.
        let console = Queue::start("Console writer", CAPACITY, |lines| {
            let mut stdout = BufWriter::with_capacity(1 << 16, io::stdout().lock());
            for line in lines {
                let _ = stdout.write_all(line.text.as_bytes());
            }
            let _ = stdout.flush();
        })?;
        let mut log = LogFile::new(folder);
        let compressing = log.compressing.clone();
        let report = console.clone();
        let file = Queue::start("Log writer", CAPACITY, move |lines| {
            // On the console only: the file cannot take it.
            if let Some(error) = log.record(lines) {
                let message = format_args!("Unable to write to the log file: {error}");
                let line = format_line(local_now(), "Server log", Level::Error, &message);
                report.push(Arc::new(line));
            }
        })?;
        Ok(Self {
            console,
            file,
            compressing,
        })
    }

    fn flush_within(&self, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        self.file.flush(deadline);
        self.console.flush(deadline);
    }
}

impl Log for Journal {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= Level::Info
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let current = thread::current();
        // `net.minecraft.bundler.Main` starts the server on a thread of this name.
        let name = THREAD_NAME.get().unwrap_or(match current.name() {
            Some("main") => "ServerMain",
            Some(name) => name,
            None => "Thread",
        });
        let line = format_line(local_now(), name, record.level(), record.args());
        let line = Arc::new(line);
        self.file.push(line.clone());
        self.console.push(line);
    }

    fn flush(&self) {
        self.flush_within(FLUSH_TIMEOUT);
    }
}

/// Ends the log on drop, which includes the unwinding of a panic: writes what is queued,
/// then lets the archives be compressed.
pub struct Flush;

impl Drop for Flush {
    fn drop(&mut self) {
        if let Some(journal) = JOURNAL.get() {
            let started = Instant::now();
            journal.flush_within(FLUSH_TIMEOUT);
            let left = FLUSH_TIMEOUT.saturating_sub(started.elapsed());
            if journal.compressing.wait(Duration::ZERO) {
                return;
            }
            log::info!(
                "Waiting up to {} seconds for the logs to be compressed",
                COMPRESSION_TIMEOUT.as_secs()
            );
            journal.compressing.wait(COMPRESSION_TIMEOUT);
            // That line and what the compression reported, in what is left of the time.
            journal.flush_within(left.max(Duration::from_millis(100)));
        }
    }
}

/// Starts the log, with its files in `folder`, and logs the panics nothing catches.
pub fn init(folder: &Path) -> io::Result<Flush> {
    let journal = Journal::start(folder)?;
    // Both only fail when called twice.
    let journal = JOURNAL.get_or_init(|| journal);
    if log::set_logger(journal).is_ok() {
        log::set_max_level(LevelFilter::Info);
        panic::set_hook(Box::new(on_panic));
    }
    Ok(Flush)
}

/// Keeps the trace of a panic for [`catch`], or logs it when nothing will catch it.
fn on_panic(info: &PanicHookInfo) {
    let panic = format!("{info}\n{}", Backtrace::force_capture());
    if CATCHING.get() {
        LAST_PANIC.set(panic);
    } else {
        let trace = lines(&panic);
        log::error!("Caught previously unhandled exception :{END_OF_LINE}{trace}");
    }
}

/// Keeps the traces of the panics [`catch`] takes, as [`init`] does, for a test.
#[cfg(test)]
pub fn keep_traces() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if CATCHING.get() {
                on_panic(info);
            } else {
                previous(info);
            }
        }));
    });
}

pub fn flush(timeout: Duration) {
    if let Some(journal) = JOURNAL.get() {
        journal.flush_within(timeout);
    }
}

/// Names the current thread in the log, for the main thread which cannot be renamed.
pub fn name_thread(name: &'static str) {
    THREAD_NAME.set(Some(name));
}

/// Runs `work`; a panic is returned with its backtrace for the caller to log.
pub fn catch(work: impl FnOnce()) -> Result<(), String> {
    // One may run inside another: the tick loop's holds that of each packet.
    let previous = CATCHING.replace(true);
    let outcome = panic::catch_unwind(panic::AssertUnwindSafe(work));
    CATCHING.set(previous);
    outcome.map_err(|_| LAST_PANIC.take())
}
