//! The lines logged by a test's thread.

use std::cell::RefCell;

use log::{Level, LevelFilter, Log, Metadata, Record};

thread_local! {
    static LINES: RefCell<Vec<(Level, String)>> = const { RefCell::new(Vec::new()) };
}

struct Capture;

impl Log for Capture {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        let line = (record.level(), record.args().to_string());
        LINES.with_borrow_mut(|lines| lines.push(line));
    }

    fn flush(&self) {}
}

/// To be called before what must be captured.
pub fn install() {
    // Fails from the second test on: the capture is already in place.
    let _ = log::set_logger(&Capture);
    log::set_max_level(LevelFilter::Info);
}

/// The number of captured lines.
pub fn count() -> usize {
    LINES.with_borrow(Vec::len)
}

#[track_caller]
pub fn assert_logged(level: Level, text: &str) {
    LINES.with_borrow(|lines| {
        assert!(
            lines.iter().any(|(l, m)| *l == level && m.contains(text)),
            "{text}: {lines:?}"
        );
    });
}
