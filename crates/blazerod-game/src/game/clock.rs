//! The world clocks (`ServerClockManager`, `world_clocks.dat`): every clock of the registry
//! runs while the `advance_time` game rule is on, and clients are told of each change.

use blazerod_data::synced::WORLD_CLOCK;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::clientbound::ClockState;

use super::{Game, VarInt, VarLong, encoded};
use crate::player::number;

/// The rank of `minecraft:overworld`, the clock of the dimension players are in.
pub(super) const OVERWORLD_CLOCK: usize = 0;

/// `ServerClockInstance`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Clock {
    pub time: i64,
    partial_tick: f32,
    pub rate: f32,
    pub paused: bool,
}

impl Clock {
    fn at(time: i64) -> Self {
        Self {
            time,
            partial_tick: 0.0,
            rate: 1.0,
            paused: false,
        }
    }

    /// `ClockState.CODEC`.
    fn read(tag: &Tag) -> Option<Self> {
        let Tag::Compound(clock) = tag else {
            return None;
        };
        let or = |key, absent| clock.get(key).map_or(Some(absent), number);
        let time = match clock.get("total_ticks")? {
            &Tag::Long(time) => time,
            other => number(other)? as i64,
        };
        let rate = or("rate", 1.0)? as f32;
        Some(Self {
            time,
            partial_tick: or("partial_tick", 0.0)? as f32,
            rate: (rate > 0.0 && rate <= f32::MAX).then_some(rate)?,
            paused: or("paused", 0.0)? != 0.0,
        })
    }

    /// Over `read`, with what has its default value left out if it was.
    fn write(self, mut read: Compound) -> Compound {
        read.insert("total_ticks", Tag::Long(self.time));
        if self.partial_tick != 0.0 || read.get("partial_tick").is_some() {
            read.insert("partial_tick", Tag::Float(self.partial_tick));
        }
        if self.rate != 1.0 || read.get("rate").is_some() {
            read.insert("rate", Tag::Float(self.rate));
        }
        if self.paused || read.get("paused").is_some() {
            read.insert("paused", Tag::Byte(self.paused.into()));
        }
        read
    }
}

#[derive(Debug)]
pub(super) struct Clocks {
    /// By rank in the registry.
    states: Vec<Clock>,
    /// The `advance_time` game rule.
    pub advance_time: bool,
    /// The file as read: what is not run of it is written back.
    read: Compound,
}

impl Clocks {
    /// Those of a world without the file, started from its game time.
    pub fn new(time: i64) -> Self {
        Self {
            states: vec![Clock::at(time); WORLD_CLOCK.registry.entries.len()],
            advance_time: true,
            read: Compound::new(),
        }
    }

    pub fn get(&self, clock: usize) -> Clock {
        self.states[clock]
    }
}

impl Game {
    /// The data of `world_clocks.dat`. False, and nothing taken, if vanilla would not read it.
    #[must_use]
    pub fn load_clocks(&mut self, data: &Tag) -> bool {
        let Tag::Compound(clocks) = data else {
            return false;
        };
        if clocks.iter().any(|(_, clock)| Clock::read(clock).is_none()) {
            return false;
        }
        let names = WORLD_CLOCK.registry.entries;
        for (state, name) in self.clocks.states.iter_mut().zip(names) {
            if let Some(clock) = clocks.get(name).and_then(Clock::read) {
                *state = clock;
            }
        }
        self.clocks.read = clocks.clone();
        true
    }

    /// What `world_clocks.dat` must hold now.
    #[must_use]
    pub fn clocks(&self) -> Tag {
        let mut clocks = self.clocks.read.clone();
        let names = WORLD_CLOCK.registry.entries;
        for (state, name) in self.clocks.states.iter().zip(names) {
            let read = match clocks.get(name) {
                Some(Tag::Compound(read)) => read.clone(),
                _ => Compound::new(),
            };
            clocks.insert(*name, Tag::Compound(state.write(read)));
        }
        Tag::Compound(clocks)
    }

    /// The ticks of the overworld clock.
    pub(super) fn day_time(&self) -> i64 {
        self.clocks.get(OVERWORLD_CLOCK).time
    }

    /// `ServerClockManager.tick`, before the levels tick.
    pub(super) fn tick_clocks(&mut self) {
        if !self.clocks.advance_time {
            return;
        }
        for clock in self.clocks.states.iter_mut().filter(|clock| !clock.paused) {
            clock.partial_tick += clock.rate;
            let full = clock.partial_tick.floor() as i32;
            clock.partial_tick -= full as f32;
            clock.time = clock.time.wrapping_add(full.into());
        }
    }

    /// A clock as clients are told it (`packNetworkState`).
    pub(super) fn clock_state(&self, clock: usize) -> (VarInt, ClockState) {
        let state = self.clocks.get(clock);
        let runs = self.clocks.advance_time && !state.paused;
        let sent = ClockState {
            total_ticks: VarLong(state.time),
            partial_tick: state.partial_tick,
            rate: if runs { state.rate } else { 0.0 },
        };
        // The registry has two clocks.
        (VarInt(clock as i32), sent)
    }

    /// `createFullSyncPacket`: everyone is told of every clock.
    pub(super) fn tell_clocks(&mut self) {
        let clocks = 0..self.clocks.states.len();
        let sent = clocks.map(|clock| self.clock_state(clock)).collect();
        if let Ok(time) = encoded(&self.set_time(sent)) {
            self.broadcast(&time);
        }
    }

    /// `modifyClock`: everyone is told of the clock, whether or not it changed.
    pub(super) fn modify_clock<R>(
        &mut self,
        clock: usize,
        change: impl FnOnce(&mut Clock) -> R,
    ) -> R {
        let result = change(&mut self.clocks.states[clock]);
        let sent = self.clock_state(clock);
        if let Ok(time) = encoded(&self.set_time(vec![sent])) {
            self.broadcast(&time);
        }
        result
    }

    /// `setTotalTicks`.
    pub(super) fn set_clock(&mut self, clock: usize, ticks: i64) {
        self.modify_clock(clock, |state| {
            state.time = ticks;
            state.partial_tick = 0.0;
        });
    }

    /// `moveToTimeMarker`. `None` if the clock has no such marker, false if it is there.
    pub(super) fn move_to_marker(&mut self, clock: usize, name: &str) -> Option<bool> {
        let marker = crate::timeline::marker_of(clock, name);
        self.modify_clock(clock, |state| {
            // `occursAt` and `resolveTimeToMoveTo`.
            let (ticks, period) = marker?;
            let now = period.map_or(state.time, |period| state.time % period);
            if now == ticks {
                return Some(false);
            }
            state.time = match period {
                Some(period) => {
                    let ahead = ticks - now;
                    let ahead = if ahead > 0 { ahead } else { period + ahead };
                    state.time.wrapping_add(ahead)
                }
                None => ticks,
            };
            state.partial_tick = 0.0;
            Some(true)
        })
    }
}
