//! Repeaters (`DiodeBlock`, `RepeaterBlock`). A repeater looks towards its `facing` for its
//! input and gives its signal the other way.

use blazerod_data::{Block, BlockState, properties};
use blazerod_world::ticks::NORMAL_PRIORITY;

use super::{Direction, MAX_SIGNAL, signal, state_at, wire};
use crate::block::context::RIGID;
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

/// `TickPriority`: the lower runs first.
const HIGH: i8 = NORMAL_PRIORITY - 1;
const VERY_HIGH: i8 = NORMAL_PRIORITY - 2;
const EXTREMELY_HIGH: i8 = NORMAL_PRIORITY - 3;

pub(super) fn is_repeater(state: BlockState) -> bool {
    state.block().class() == "RepeaterBlock"
}

/// Repeaters and comparators (`isDiode`).
fn is_diode(state: BlockState) -> bool {
    matches!(state.block().class(), "RepeaterBlock" | "ComparatorBlock")
}

fn facing(state: BlockState) -> Direction {
    state
        .get(properties::FACING)
        .map_or(Direction::North, Direction::of)
}

fn powered(state: BlockState) -> bool {
    state.get(properties::POWERED) == Some(true)
}

/// Its signal, weak and strong alike: from its output side only.
pub(super) fn own_signal(state: BlockState, towards: Direction) -> u8 {
    if powered(state) && facing(state) == towards {
        MAX_SIGNAL
    } else {
        0
    }
}

/// `shouldTurnOn`: something comes in from the block it looks at, or that block is powered wire.
fn has_input(view: &impl BlockView, pos: [i32; 3], state: BlockState) -> bool {
    let facing = facing(state);
    let from = facing.from(pos);
    signal(view, from, facing, true) > 0
        || state_at(view, from).is_some_and(|state| {
            wire::is_wire(state) && state.get(properties::POWER).is_some_and(|power| power > 0)
        })
}

/// `isLocked`: a repeater or a comparator powers one of its sides.
pub(crate) fn locked(view: &impl BlockView, pos: [i32; 3], state: BlockState) -> bool {
    let facing = facing(state);
    let sides = [facing.clockwise(), facing.clockwise().opposite()];
    sides.into_iter().any(|side| {
        state_at(view, side.from(pos))
            .is_some_and(|state| is_repeater(state) && own_signal(state, side) > 0)
    })
}

/// `canSurviveOn`: a rigid top face.
pub(crate) fn holds_diode(below: BlockState) -> bool {
    below.sturdy_faces() & (1 << (Direction::Up as u32 * 3 + RIGID)) != 0
}

fn delay(state: BlockState) -> i32 {
    i32::from(state.get(properties::DELAY).unwrap_or(1)) * 2
}

impl LoadedChunks {
    /// `neighborChanged`: it goes if its support has, and else asks for a tick if its input is
    /// not what it gives.
    pub(super) fn repeater_changed(&mut self, pos: [i32; 3], state: BlockState) {
        let block = state.block();
        if !state_at(self, Direction::Down.from(pos)).is_some_and(holds_diode) {
            self.soaked.push((pos, state));
            self.change_block(pos, Block::AIR.default_state(), UPDATE_ALL);
            for towards in Direction::ALL {
                self.update_neighbors(towards.from(pos), block);
            }
            return;
        }
        if locked(self, pos, state) {
            return;
        }
        let on = powered(state);
        if on == has_input(self, pos, state) || self.will_tick(pos, block) {
            return;
        }
        // Before another diode which it feeds from the side or the back.
        let front = facing(state).opposite();
        let ahead = state_at(self, front.from(pos));
        let priority = if ahead.is_some_and(|next| is_diode(next) && facing(next) != front) {
            EXTREMELY_HIGH
        } else if on {
            VERY_HIGH
        } else {
            HIGH
        };
        self.schedule_tick(pos, block, delay(state), priority);
    }

    pub(crate) fn repeater_tick(&mut self, pos: [i32; 3], state: BlockState) {
        if locked(self, pos, state) {
            return;
        }
        let input = has_input(self, pos, state);
        let on = powered(state);
        if on && input {
            return;
        }
        let Some(next) = state.set(properties::POWERED, !on) else {
            return;
        };
        self.change_block(pos, next, UPDATE_CLIENTS);
        // A pulse shorter than its delay still comes out, as long as the delay.
        if !on && !input {
            self.schedule_tick(pos, state.block(), delay(state), VERY_HIGH);
        }
    }

    /// `updateNeighborsInFront`, as it is written and as it goes: the block it gives to, then
    /// those around that one.
    pub(super) fn repeater_notifies(&mut self, pos: [i32; 3], state: BlockState) {
        let towards = facing(state);
        let front = towards.opposite().from(pos);
        self.neighbor_changed_at(front, state.block());
        self.update_neighbors_except(front, state.block(), towards);
    }

    /// `setPlacedBy`: placed with its input on, it follows a tick later.
    pub(crate) fn repeater_placed(&mut self, pos: [i32; 3]) {
        let state = state_at(self, pos).filter(|&state| is_repeater(state));
        if let Some(state) = state
            && has_input(self, pos, state)
        {
            self.schedule_tick(pos, state.block(), 1, NORMAL_PRIORITY);
        }
    }

    /// A hand on the repeater at `pos`: the next of its four delays.
    pub(super) fn turn_delay(&mut self, pos: [i32; 3], state: BlockState) {
        let delay = state.get(properties::DELAY).unwrap_or(1);
        if let Some(next) = state.set(properties::DELAY, delay % 4 + 1) {
            self.change_block(pos, next, UPDATE_ALL);
        }
    }
}
