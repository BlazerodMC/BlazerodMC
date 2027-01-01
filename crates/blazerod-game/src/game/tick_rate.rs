//! `ServerTickRateManager`: how fast the game runs, and sprinting through ticks. The server's
//! loop asks each turn for its pace, and tells what the turns took.

use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound as packets;

use super::{Game, Out, Playing, encoded};

const NANOS_PER_SECOND: f64 = 1e9;
/// Nanoseconds in a millisecond, as the reports divide by it.
const NANOS_PER_MILLI: f64 = 1e6;

/// What the server's loop does with the coming tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pace {
    /// The time of the tick: none while sprinting.
    pub nanos_per_tick: i64,
    /// The ticks a second which what is counted in seconds goes by.
    pub tick_rate: f32,
    pub sprinting: bool,
}

#[derive(Debug)]
pub(super) struct TickRate {
    pub(super) rate: f32,
    /// The ticks of the sprint asked for, and those still to run.
    sprint_asked: i64,
    sprint_left: i64,
    /// The time its ticks have taken.
    sprint_nanos: i64,
    /// The mean of the last hundred ticks, and their percentiles 50, 95 and 99.
    pub(super) average: i64,
    pub(super) percentiles: [i64; 3],
}

impl Default for TickRate {
    fn default() -> Self {
        Self {
            rate: 20.0,
            sprint_asked: 0,
            sprint_left: 0,
            sprint_nanos: 0,
            average: 0,
            percentiles: [0; 3],
        }
    }
}

impl TickRate {
    pub(super) fn nanos_per_tick(&self) -> i64 {
        (NANOS_PER_SECOND / f64::from(self.rate)) as i64
    }

    pub(super) fn sprinting(&self) -> bool {
        self.sprint_asked > 0
    }

    /// `requestGameToSprint`: whether another sprint was under way.
    pub(super) fn sprint(&mut self, ticks: i32) -> bool {
        let interrupted = self.sprint_left > 0;
        self.sprint_nanos = 0;
        self.sprint_asked = ticks.into();
        self.sprint_left = ticks.into();
        interrupted
    }

    /// `finishTickSprint`: the ticks a second it made, and the milliseconds of one.
    fn finish(&mut self) -> (i32, String) {
        let completed = self.sprint_asked - self.sprint_left;
        let millis = (self.sprint_nanos as f64).max(1.0) / NANOS_PER_MILLI;
        let per_second = (1000.0 * completed as f64 / millis) as i32;
        let each = match completed {
            0 => self.nanos_per_tick() as f64 / NANOS_PER_MILLI,
            _ => millis / completed as f64,
        };
        self.sprint_asked = 0;
        self.sprint_left = 0;
        self.sprint_nanos = 0;
        (per_second, format!("{each:.2}"))
    }

    /// `stopSprinting`: the report of the sprint, if one was under way.
    pub(super) fn stop(&mut self) -> Option<(i32, String)> {
        (self.sprint_left > 0).then(|| self.finish())
    }
}

impl Game {
    /// `checkShouldSprintThisTick`: the pace of the coming tick, and the report of a sprint
    /// whose last tick has run.
    pub fn pace(&mut self) -> (Pace, Option<(i32, String)>) {
        let rate = &mut self.tick_rate;
        let mut report = None;
        if rate.sprinting() && rate.sprint_left == 0 {
            report = Some(rate.finish());
        }
        let sprinting = rate.sprinting();
        if sprinting {
            rate.sprint_left -= 1;
        }
        let pace = Pace {
            nanos_per_tick: if sprinting { 0 } else { rate.nanos_per_tick() },
            tick_rate: rate.rate,
            sprinting,
        };
        (pace, report)
    }

    /// `endTickWork`: what a tick of a sprint took.
    pub fn sprinted(&mut self, nanos: i64) {
        let spent = &mut self.tick_rate.sprint_nanos;
        *spent = spent.saturating_add(nanos);
    }

    /// The mean and the percentiles 50, 95 and 99 of the last ticks, for `/tick query`.
    pub fn set_tick_times(&mut self, average: i64, percentiles: [i64; 3]) {
        self.tick_rate.average = average;
        self.tick_rate.percentiles = percentiles;
    }

    fn ticking_state(&self) -> Clientbound<'static> {
        Clientbound::TickingState(packets::TickingState {
            tick_rate: self.tick_rate.rate,
            frozen: false,
        })
    }

    /// `updateStateToClients`.
    pub(super) fn tell_tick_rate(&mut self) {
        if let Ok(state) = encoded(&self.ticking_state()) {
            let state: Out = state;
            self.broadcast(&state);
        }
    }

    /// `updateJoiningPlayer`.
    pub(super) fn send_ticking_state(&self, playing: &mut Playing) {
        playing.send(&self.ticking_state());
        playing.send(&Clientbound::TickingStep(packets::TickingStep {
            steps: VarInt(0),
        }));
    }
}
