//! Simulated time: `work` advances the clock, sleeping jumps to the deadline.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::*;
use crate::signals::Shutdown;
use crate::watchdog::watch;

const MS: i64 = NANOS_PER_MILLI;
const SECOND: i64 = NANOS_PER_SECOND;

#[derive(Clone, Default)]
struct Fake {
    now: Rc<Cell<i64>>,
    logs: Rc<RefCell<Vec<String>>>,
}

impl Host for Fake {
    fn now(&self) -> i64 {
        self.now.get()
    }
    fn sleep_until(&self, deadline: i64) {
        self.now.set(self.now.get().max(deadline));
    }
    fn info(&self, line: &str) {
        self.logs.borrow_mut().push(line.to_owned());
    }
    fn warn(&self, line: &str) {
        self.info(line);
    }
}

fn server(pause: i32) -> (TickLoop<Fake>, Fake) {
    let fake = Fake::default();
    (TickLoop::new(fake.clone(), pause), fake)
}

/// Runs one tick taking `busy` and returns when it started.
fn tick(ticks: &mut TickLoop<Fake>, busy: i64) -> i64 {
    let fake = ticks.host.clone();
    let start = fake.now();
    ticks.run_once(|| 0, |_, _| fake.now.set(start + busy));
    start
}

fn logs(fake: &Fake) -> Vec<String> {
    fake.logs.borrow_mut().drain(..).collect()
}

#[test]
fn a_late_tick_is_caught_up_without_waiting() {
    let (mut ticks, fake) = server(0);
    assert_eq!(tick(&mut ticks, 10 * MS), 0);
    assert_eq!(fake.now(), 50 * MS);
    tick(&mut ticks, 175 * MS);
    // Deadlines stay on the 50 ms grid until the delay is absorbed.
    assert_eq!(tick(&mut ticks, MS), 225 * MS);
    assert_eq!(tick(&mut ticks, MS), 226 * MS);
    assert_eq!(tick(&mut ticks, MS), 227 * MS);
    assert_eq!(fake.now(), 250 * MS);
    assert!(logs(&fake).is_empty());
}

#[test]
fn the_time_of_the_receipt_is_part_of_the_tick() {
    let (mut ticks, fake) = server(0);
    ticks.run_once(
        || {
            fake.now.set(30 * MS);
            0
        },
        |_, _| fake.now.set(40 * MS),
    );
    // The first tick is counted at index 1; the 99 others are still empty.
    let mut times = [0; 100];
    ticks
        .heartbeat
        .times
        .0
        .iter()
        .zip(&mut times)
        .for_each(|(from, to)| {
            *to = from.load(std::sync::atomic::Ordering::Relaxed);
        });
    assert_eq!((times[1], times.iter().sum::<i64>()), (40 * MS, 40 * MS));
}

#[test]
fn overload_skips_ticks_and_warns_at_most_every_15_seconds() {
    let (mut ticks, fake) = server(0);
    // 2 s behind is not more than 1 s plus 20 ticks.
    fake.now.set(2 * SECOND);
    tick(&mut ticks, 0);
    assert!(logs(&fake).is_empty());

    let (mut ticks, fake) = server(0);
    fake.now.set(2 * SECOND + 1);
    tick(&mut ticks, 0);
    assert_eq!(
        logs(&fake),
        ["Can't keep up! Is the server overloaded? Running 2000ms or 40 ticks behind"]
    );
    assert_eq!(ticks.next, 2 * SECOND + 50 * MS);

    // Again late right away: silent, and the backlog is kept.
    fake.now.set(10 * SECOND);
    tick(&mut ticks, 0);
    assert!(logs(&fake).is_empty());
    assert_eq!(ticks.next, 2 * SECOND + 100 * MS);
    // 10 s plus 100 ticks after the last warning, counted on deadlines.
    ticks.next = 17 * SECOND - 1;
    fake.now.set(30 * SECOND);
    tick(&mut ticks, 0);
    assert!(logs(&fake).is_empty());
    tick(&mut ticks, 0);
    assert_eq!(logs(&fake).len(), 1);
}

#[test]
fn an_empty_server_pauses_until_a_player_joins() {
    let (mut ticks, fake) = server(2);
    let paused = |ticks: &mut TickLoop<Fake>, players| {
        let mut paused = false;
        ticks.run_once(|| players, |p, _| paused = p);
        paused
    };
    assert!((0..39).all(|_| !paused(&mut ticks, 0)));
    assert!(logs(&fake).is_empty());
    assert!(paused(&mut ticks, 0) && paused(&mut ticks, 0));
    assert_eq!(logs(&fake), ["Server empty for 2 seconds, pausing"]);
    assert_eq!((ticks.tick_count, fake.now()), (39, 41 * 50 * MS));
    assert!(!paused(&mut ticks, 1));
    assert!((0..39).all(|_| !paused(&mut ticks, 0)));
    assert!(paused(&mut ticks, 0));

    for never in [0, -1] {
        let (mut ticks, _) = server(never);
        assert!((0..2000).all(|_| !paused(&mut ticks, 0)), "{never}");
    }
}

#[test]
fn percentiles_cover_the_last_100_ticks() {
    let (mut ticks, _) = server(0);
    for i in 1..=250 {
        tick(&mut ticks, i * MS / 10);
    }
    let heartbeat = ticks.heartbeat();
    // Durations 15.1 ms to 25.0 ms remain.
    assert_eq!(
        heartbeat.times.percentiles(),
        [201, 246, 250].map(|tenths| tenths * MS / 10)
    );
    let dir = crate::test_dir("percentiles");
    let path = crate::report::save(&dir, "", "", &heartbeat.times).unwrap();
    let report = std::fs::read_to_string(path).unwrap();
    let line = "Last 100 ticks: P50: 20.1ms P95: 24.6ms P99: 25.0ms\n";
    assert!(report.contains(line), "{report}");
    std::fs::remove_dir_all(dir).unwrap();
    let slots = heartbeat.times.0.iter();
    let kept: i64 = slots.map(|t| t.load(Ordering::Relaxed)).sum();
    assert_eq!(kept, (151..=250).sum::<i64>() * MS / 10);
}

#[test]
fn the_watchdog_fires_past_max_tick_time() {
    let (mut ticks, fake) = server(0);
    let heartbeat = ticks.heartbeat();
    tick(&mut ticks, MS);
    tick(&mut ticks, MS);
    // The loop's second deadline is 100 ms: exactly 500 ms past it is still allowed.
    fake.now.set(600 * MS);
    let shutdown = Shutdown::default();
    assert_eq!(watch(&fake, &heartbeat, &shutdown, 500), Some(501 * MS));
    assert_eq!(fake.now(), 601 * MS);
    shutdown.request();
    assert_eq!(watch(&fake, &heartbeat, &shutdown, 500), None);
}

/// Run with `cargo test --release -p blazerod jitter -- --ignored --nocapture`.
#[test]
#[ignore = "measures the real clock for a minute"]
#[allow(clippy::print_stdout, reason = "a measurement")]
fn jitter_on_this_machine() {
    let host = System::new();
    let mut ticks = TickLoop::new(host, 0);
    let mut late = Vec::with_capacity(1200);
    for _ in 0..1200 {
        let due = ticks.next;
        ticks.run_once(|| 0, |_, _| late.push(host.now() - due));
    }
    late.remove(0);
    late.sort_unstable();
    let ms = |i: usize| late[i] as f64 / 1e6;
    println!(
        "lateness over {} ticks: min {:.3} p50 {:.3} p95 {:.3} p99 {:.3} max {:.3} ms",
        late.len(),
        ms(0),
        ms(late.len() / 2),
        ms(late.len() * 95 / 100),
        ms(late.len() * 99 / 100),
        ms(late.len() - 1),
    );
}

/// CFG-0097: a full save every 6000 ticks played, and once when the pause starts.
#[test]
fn the_world_is_saved_every_6000_ticks_and_when_pausing() {
    // The turns after which a save is asked, among `count`.
    let saves = |ticks: &mut TickLoop<Fake>, players, count| {
        let mut saved = Vec::new();
        for turn in 1..=count {
            ticks.run_once(|| players, |_, save| saved.extend(save.then_some(turn)));
        }
        saved
    };
    let (mut ticks, _fake) = server(0);
    assert_eq!(saves(&mut ticks, 1, 12_000), [6000, 12_000]);
    // Pausing after 40 empty ticks: saved then, and not while paused.
    let (mut ticks, _fake) = server(2);
    assert_eq!(saves(&mut ticks, 0, 7000), [40]);
    // The countdown starts again from the pause.
    assert_eq!(saves(&mut ticks, 1, 6000), [6000]);
}

/// `MinecraftServer.processPacketsAndTick`: what arrived is taken before the tick plays.
#[test]
fn what_arrived_is_taken_before_each_tick_is_played() {
    let (mut ticks, _) = server(0);
    let order = std::cell::RefCell::new(Vec::new());
    for _ in 0..2 {
        ticks.run_once(
            || {
                order.borrow_mut().push("taken");
                1
            },
            |_, _| order.borrow_mut().push("played"),
        );
    }
    assert_eq!(order.into_inner(), ["taken", "played", "taken", "played"]);
}
