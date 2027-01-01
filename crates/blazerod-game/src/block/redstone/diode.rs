//! Repeaters and comparators (`DiodeBlock`, `RepeaterBlock`, `ComparatorBlock`). Each looks
//! towards its `facing` for its input and gives its signal the other way.

use blazerod_data::properties::Mode;
use blazerod_data::{Block, BlockState, properties};
use blazerod_world::ticks::NORMAL_PRIORITY;

use super::{Direction, MAX_SIGNAL, direct_at, signal, state_at, wire};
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

pub(super) fn is_comparator(state: BlockState) -> bool {
    state.block().class() == "ComparatorBlock"
}

/// Repeaters and comparators (`isDiode`).
pub(super) fn is_diode(state: BlockState) -> bool {
    is_repeater(state) || is_comparator(state)
}

fn facing(state: BlockState) -> Direction {
    state
        .get(properties::FACING)
        .map_or(Direction::North, Direction::of)
}

fn powered(state: BlockState) -> bool {
    state.get(properties::POWERED) == Some(true)
}

/// Whether it gives anything that way: weak and strong alike, from its output side only.
pub(super) fn gives(state: BlockState, towards: Direction) -> bool {
    powered(state) && facing(state) == towards
}

pub(super) fn own_signal(state: BlockState, towards: Direction) -> u8 {
    if gives(state, towards) { MAX_SIGNAL } else { 0 }
}

/// `shouldTurnOn`: something comes in from the block it looks at. Wire there which has power
/// gives it too: a repeater on its line is always joined.
fn has_input(view: &impl BlockView, pos: [i32; 3], state: BlockState) -> bool {
    let facing = facing(state);
    signal(view, facing.from(pos), facing, true) > 0
}

/// `isLocked`: a repeater or a comparator powers one of its sides.
pub(crate) fn locked(view: &impl BlockView, pos: [i32; 3], state: BlockState) -> bool {
    let facing = facing(state);
    let sides = [facing.clockwise(), facing.clockwise().opposite()];
    sides.into_iter().any(|side| {
        let at = side.from(pos);
        state_at(view, at)
            .is_some_and(|state| is_diode(state) && direct_at(view, at, state, side) > 0)
    })
}

/// `canSurviveOn`: a rigid top face.
pub(crate) fn holds_diode(view: &impl BlockView, at: [i32; 3], below: BlockState) -> bool {
    view.sturdy_faces(at, below) & (1 << (Direction::Up as u32 * 3 + RIGID)) != 0
}

fn delay(state: BlockState) -> i32 {
    i32::from(state.get(properties::DELAY).unwrap_or(1)) * 2
}

impl LoadedChunks {
    /// `neighborChanged`: it goes if its support has, and else asks for a tick if its input is
    /// not what it gives.
    pub(super) fn repeater_changed(&mut self, pos: [i32; 3], state: BlockState) {
        let block = state.block();
        if self.drops_unsupported(pos, state) || locked(self, pos, state) {
            return;
        }
        let on = powered(state);
        if on == has_input(self, pos, state) || self.will_tick(pos, block) {
            return;
        }
        let priority = if self.feeds_a_diode(pos, state) {
            EXTREMELY_HIGH
        } else if on {
            VERY_HIGH
        } else {
            HIGH
        };
        self.schedule_tick(pos, block, delay(state), priority);
    }

    /// `neighborChanged` of a diode whose support has gone. Whether it was so.
    fn drops_unsupported(&mut self, pos: [i32; 3], state: BlockState) -> bool {
        let below = Direction::Down.from(pos);
        if state_at(self, below).is_some_and(|state| holds_diode(self, below, state)) {
            return false;
        }
        self.soaked.push((pos, state));
        self.change_block(pos, Block::AIR.default_state(), UPDATE_ALL);
        for towards in Direction::ALL {
            self.update_neighbors(towards.from(pos), state.block());
        }
        true
    }

    /// `shouldPrioritize`: another diode ahead which it feeds from the side or the back.
    fn feeds_a_diode(&self, pos: [i32; 3], state: BlockState) -> bool {
        let front = facing(state).opposite();
        let ahead = state_at(self, front.from(pos));
        ahead.is_some_and(|next| is_diode(next) && facing(next) != front)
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
    pub(super) fn diode_notifies(&mut self, pos: [i32; 3], state: BlockState) {
        let towards = facing(state);
        let front = towards.opposite().from(pos);
        self.neighbor_changed_at(front, state.block());
        self.update_neighbors_except(front, state.block(), towards);
    }

    /// `setPlacedBy`: placed with its input on, it follows a tick later.
    pub(crate) fn diode_placed(&mut self, pos: [i32; 3]) {
        let Some(state) = state_at(self, pos).filter(|&state| is_diode(state)) else {
            return;
        };
        let on = if is_repeater(state) {
            has_input(self, pos, state)
        } else {
            self.comparison(pos, state).is_some_and(|(_, on)| on)
        };
        if on {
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

/// `getAlternateSignal`: the stronger of its two sides, which a comparator takes from wire, blocks
/// of redstone and every source.
fn sides(view: &impl BlockView, pos: [i32; 3], state: BlockState) -> u8 {
    let side = facing(state).clockwise();
    let given = |side: Direction| {
        let at = side.from(pos);
        state_at(view, at).map_or(0, |state| {
            if state.block() == Block::REDSTONE_BLOCK {
                MAX_SIGNAL
            } else if wire::is_wire(state) {
                state.get(properties::POWER).unwrap_or(0)
            } else {
                direct_at(view, at, state, side)
            }
        })
    };
    given(side).max(given(side.opposite()))
}

impl LoadedChunks {
    /// `getInputSignal`: what comes in from behind, or what the block there shows, or the one
    /// behind it through a conductor. `None` for a block whose signal is not computed yet.
    fn comparator_input(&mut self, pos: [i32; 3], state: BlockState) -> Option<u8> {
        let facing = facing(state);
        let mut from = facing.from(pos);
        let mut input = signal(self, from, facing, true);
        let target = state_at(self, from);
        if input < MAX_SIGNAL && target.is_some_and(wire::is_wire) {
            input = input.max(target?.get(properties::POWER)?);
        }
        let Some(target) = target else {
            return Some(input);
        };
        if let Some(analog) = self.analog(from, target, facing) {
            return analog;
        }
        if input < MAX_SIGNAL && target.redstone_conductor() {
            from = facing.from(from);
            let beyond = state_at(self, from);
            let block = beyond.and_then(|beyond| self.analog(from, beyond, facing));
            // The greater of the frame there and what the block shows, when there is either.
            match (self.frame_signal(from, facing), block) {
                (frame, Some(analog)) => return analog.map(|a| a.max(frame.unwrap_or(0))),
                (Some(frame), None) => return Some(frame),
                (None, None) => {}
            }
        }
        Some(input)
    }

    /// `calculateOutputSignal` and `shouldTurnOn`: what it would give, and whether it is on.
    fn comparison(&mut self, pos: [i32; 3], state: BlockState) -> Option<(u8, bool)> {
        let input = self.comparator_input(pos, state)?;
        if input == 0 {
            return Some((0, false));
        }
        let side = sides(self, pos, state);
        let subtracts = state.get(properties::MODE) == Some(Mode::Subtract);
        let output = match subtracts {
            _ if side > input => 0,
            true => input - side,
            false => input,
        };
        Some((output, input > side || input == side && !subtracts))
    }

    /// `neighborChanged`: it asks for a tick if it would not give what it gives.
    pub(super) fn comparator_changed(&mut self, pos: [i32; 3], state: BlockState) {
        let block = state.block();
        if self.drops_unsupported(pos, state) || self.will_tick(pos, block) {
            return;
        }
        let Some((output, on)) = self.comparison(pos, state) else {
            return;
        };
        if i32::from(output) != self.output_of(pos) || powered(state) != on {
            let priority = if self.feeds_a_diode(pos, state) {
                HIGH
            } else {
                NORMAL_PRIORITY
            };
            self.schedule_tick(pos, block, 2, priority);
        }
    }

    /// `refreshOutputState`, which its tick does too.
    pub(crate) fn comparator_tick(&mut self, pos: [i32; 3], state: BlockState) {
        let Some((output, on)) = self.comparison(pos, state) else {
            return;
        };
        let old = self.output_of(pos);
        self.set_output(pos, output.into());
        // In compare mode those ahead are told whether it changed or not.
        if old == i32::from(output) && state.get(properties::MODE) == Some(Mode::Subtract) {
            return;
        }
        if powered(state) != on
            && let Some(next) = state.set(properties::POWERED, on)
        {
            self.change_block(pos, next, UPDATE_CLIENTS);
        }
        self.diode_notifies(pos, state);
    }

    /// A hand on the comparator at `pos`: the other of its two modes, at once.
    pub(super) fn turn_mode(&mut self, pos: [i32; 3], state: BlockState) {
        let other = match state.get(properties::MODE) {
            Some(Mode::Subtract) => Mode::Compare,
            _ => Mode::Subtract,
        };
        let Some(next) = state.set(properties::MODE, other) else {
            return;
        };
        self.change_block(pos, next, UPDATE_CLIENTS);
        if let Some(now) = state_at(self, pos).filter(|&now| is_comparator(now)) {
            self.comparator_tick(pos, now);
        }
    }
}
