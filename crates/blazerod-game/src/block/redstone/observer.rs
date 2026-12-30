//! Observers (`ObserverBlock`). One watches the block its `facing` points at: a change of shape
//! there makes it pulse, two ticks on, out of its back. The tick it asks for is one of the shape
//! updates' (`block/ticking.rs`).

use blazerod_data::{BlockState, properties};
use blazerod_world::ticks::NORMAL_PRIORITY;

use super::{Direction, MAX_SIGNAL, state_at};
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE};

/// How long it waits, and how long its pulse lasts.
pub(crate) const PULSE: i32 = 2;

pub(crate) fn is_observer(state: BlockState) -> bool {
    state.block().class() == "ObserverBlock"
}

fn powered(state: BlockState) -> bool {
    state.get(properties::POWERED) == Some(true)
}

/// Its signal, weak and strong alike: out of the side away from what it watches.
pub(super) fn own_signal(state: BlockState, towards: Direction) -> u8 {
    let facing = state.get(properties::FACING).map(Direction::of);
    if powered(state) && facing == Some(towards) {
        MAX_SIGNAL
    } else {
        0
    }
}

impl LoadedChunks {
    /// The start of a pulse, or its end.
    pub(crate) fn observer_tick(&mut self, pos: [i32; 3], state: BlockState) {
        let on = powered(state);
        let Some(next) = state.set(properties::POWERED, !on) else {
            return;
        };
        self.change_block(pos, next, UPDATE_CLIENTS);
        if !on {
            self.schedule_tick(pos, state.block(), PULSE, NORMAL_PRIORITY);
        }
        self.diode_notifies(pos, next);
    }

    /// `onPlace` of one which arrives powered with no tick to end it.
    pub(super) fn observer_placed(&mut self, pos: [i32; 3]) {
        let Some(state) = state_at(self, pos).filter(|&s| powered(s)) else {
            return;
        };
        if self.awaits_tick(pos, state.block()) {
            return;
        }
        if let Some(off) = state.set(properties::POWERED, false) {
            self.change_block(pos, off, UPDATE_CLIENTS | UPDATE_KNOWN_SHAPE);
            self.diode_notifies(pos, off);
        }
    }

    /// One taken away in the middle of its pulse: what it powered is told.
    pub(super) fn observer_removed(&mut self, pos: [i32; 3], old: BlockState) {
        if powered(old) && self.awaits_tick(pos, old.block()) {
            self.diode_notifies(pos, old);
        }
    }
}
