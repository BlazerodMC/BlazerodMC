//! The pace which `/tick` gives the loop, in simulated time.

use std::cell::Cell;
use std::rc::Rc;

use super::*;

const MS: i64 = NANOS_PER_MILLI;

#[derive(Clone, Default)]
struct Fake(Rc<Cell<i64>>);

impl Host for Fake {
    fn now(&self) -> i64 {
        self.0.get()
    }
    fn sleep_until(&self, deadline: i64) {
        self.0.set(self.0.get().max(deadline));
    }
}

/// Runs one tick taking a millisecond: when it started, and what it was told.
fn tick(ticks: &mut TickLoop<Fake>, players: usize) -> (i64, bool, bool) {
    let fake = ticks.host.clone();
    let start = fake.now();
    let mut told = (false, false);
    ticks.run_once(
        || players,
        |paused, save| {
            told = (paused, save);
            fake.0.set(start + MS);
        },
    );
    (start, told.0, told.1)
}

#[test]
fn a_tick_lasts_what_the_rate_asks_and_a_sprint_waits_for_nothing() {
    let mut ticks = TickLoop::new(Fake::default(), 0);
    ticks.set_pace(80 * MS, 12.5);
    assert_eq!(tick(&mut ticks, 1).0, 0);
    assert_eq!(tick(&mut ticks, 1).0, 80 * MS);
    ticks.set_pace(0, 12.5);
    assert_eq!(tick(&mut ticks, 1).0, 160 * MS);
    assert_eq!(tick(&mut ticks, 1).0, 161 * MS);
    // Back to a rate: from now on, with nothing to catch up.
    ticks.set_pace(50 * MS, 20.0);
    assert_eq!(tick(&mut ticks, 1).0, 162 * MS);
    // From the start of the last tick of the sprint, as vanilla counts.
    assert_eq!(tick(&mut ticks, 1).0, 211 * MS);
}

#[test]
fn a_sprint_goes_on_with_nobody_there() {
    let mut ticks = TickLoop::new(Fake::default(), 1);
    ticks.set_pace(0, 20.0);
    for _ in 0..25 {
        assert!(!tick(&mut ticks, 0).1);
    }
    ticks.set_pace(50 * MS, 20.0);
    for _ in 0..19 {
        assert!(!tick(&mut ticks, 0).1);
    }
    assert!(tick(&mut ticks, 0).1);
}

#[test]
fn the_world_is_saved_every_five_minutes_of_the_rate_and_no_sooner_than_100_ticks() {
    for (rate, every) in [(20.0_f32, 6000), (1.0, 300), (0.25, 100)] {
        let mut ticks = TickLoop::new(Fake::default(), 0);
        ticks.set_pace(50 * MS, rate);
        let saved = (1..=12_000).find(|_| tick(&mut ticks, 0).2);
        let expected: u32 = every.min(6000);
        assert_eq!(saved, Some(expected), "{rate}");
    }
}

#[test]
fn the_mean_is_of_the_ticks_which_ran() {
    let mut ticks = TickLoop::new(Fake::default(), 0);
    assert_eq!(ticks.times().0, 0);
    for _ in 0..4 {
        tick(&mut ticks, 0);
    }
    assert_eq!(ticks.times().0, MS);
}
