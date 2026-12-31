//! Shelves (`ShelfBlock`). Those with a signal which stand side by side, facing the same way,
//! join into rows of three at most (`SideChainPartBlock`).

use blazerod_data::properties::{self, SideChain};
use blazerod_data::{BlockState, SoundEvent};

use super::context::has_tag;
use super::{Direction, redstone};
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_ALL;

/// `getMaxChainLength`.
const LONGEST: usize = 3;

/// A wooden shelf with a signal: the only kind which joins others (`isConnectable`).
fn joins(state: BlockState) -> bool {
    has_tag(state.block(), "minecraft:wooden_shelves")
        && state.get(properties::POWERED) == Some(true)
}

fn facing(state: BlockState) -> Option<Direction> {
    state.get(properties::FACING).map(Direction::of)
}

/// The place in its row of the shelf at `at`, if it is one which joins and faces `front`.
fn part_at(view: &impl BlockView, [x, y, z]: [i32; 3], front: Direction) -> Option<SideChain> {
    let state = view.block_state(x, y, z)?;
    let fits = joins(state) && facing(state) == Some(front);
    fits.then(|| state.get(properties::SIDE_CHAIN)).flatten()
}

/// The shelves of the row the one at `pos` belongs to, the left one first as who looks at them
/// sees them (`getAllBlocksConnectedTo`); none if it joins nothing.
pub(crate) fn row(view: &impl BlockView, pos @ [x, y, z]: [i32; 3]) -> Vec<[i32; 3]> {
    let state = view.block_state(x, y, z).filter(|&state| joins(state));
    let Some(front) = state.and_then(facing) else {
        return Vec::new();
    };
    let mut row = vec![pos];
    let sides = [
        (front.clockwise(), SideChain::Left),
        (front.counter_clockwise(), SideChain::Right),
    ];
    for (towards, end) in sides {
        let mut at = pos;
        for _ in 1..LONGEST {
            at = towards.from(at);
            let Some(part) = part_at(view, at, front) else {
                break;
            };
            if part == SideChain::Center || part == end {
                match end {
                    SideChain::Left => row.insert(0, at),
                    _ => row.push(at),
                }
            }
            if part != SideChain::Center {
                break;
            }
        }
    }
    row
}

// What a place in a row becomes when the neighbour on one hand joins it or leaves.

fn joined_right(part: SideChain) -> SideChain {
    match part {
        SideChain::Unconnected | SideChain::Left => SideChain::Left,
        _ => SideChain::Center,
    }
}

fn joined_left(part: SideChain) -> SideChain {
    match part {
        SideChain::Unconnected | SideChain::Right => SideChain::Right,
        _ => SideChain::Center,
    }
}

fn left_right(part: SideChain) -> SideChain {
    match part {
        SideChain::Unconnected | SideChain::Left => SideChain::Unconnected,
        _ => SideChain::Right,
    }
}

fn left_left(part: SideChain) -> SideChain {
    match part {
        SideChain::Unconnected | SideChain::Right => SideChain::Unconnected,
        _ => SideChain::Left,
    }
}

impl LoadedChunks {
    /// `neighborChanged`: a signal powers the shelf, and one without leaves its row.
    pub(super) fn shelf_changed(&mut self, pos: [i32; 3], state: BlockState) {
        let signal = redstone::has_neighbor_signal(self, pos);
        if state.get(properties::POWERED) == Some(signal) {
            return;
        }
        let Some(mut new) = state.set(properties::POWERED, signal) else {
            return;
        };
        if !signal {
            new = new
                .set(properties::SIDE_CHAIN, SideChain::Unconnected)
                .unwrap_or(new);
        }
        self.change_block(pos, new, UPDATE_ALL);
        let sound = match signal {
            true => SoundEvent::BLOCK_SHELF_ACTIVATE,
            false => SoundEvent::BLOCK_SHELF_DEACTIVATE,
        };
        self.sounds.push((pos, i32::from(sound.id())));
    }

    /// `onPlace`, of every state a shelf is given.
    pub(super) fn shelf_placed(&mut self, pos: [i32; 3], state: BlockState, old: BlockState) {
        if state.get(properties::POWERED) != Some(true) {
            return self.shelf_left(pos, state);
        }
        let connected = |state: BlockState| {
            state
                .get(properties::SIDE_CHAIN)
                .is_some_and(|part| part != SideChain::Unconnected)
        };
        // One already in a row was written by its neighbour, or has nothing to look for.
        if !joins(state) || connected(state) || joins(old) && connected(old) {
            return;
        }
        let Some(front) = facing(state) else {
            return;
        };
        let (left, right) = (
            front.clockwise().from(pos),
            front.counter_clockwise().from(pos),
        );
        let (left_part, right_part) = (part_at(self, left, front), part_at(self, right, front));
        let on_left = left_part.map_or(0, |_| row(self, left).len());
        let on_right = right_part.map_or(0, |_| row(self, right).len());
        let mut own = SideChain::Unconnected;
        let mut length = 1;
        let fits = |more: usize, length: usize| more > 0 && length + more <= LONGEST;
        if let Some(part) = left_part.filter(|_| fits(on_left, length)) {
            own = joined_left(own);
            self.set_part(left, joined_right(part));
            length += on_left;
        }
        if let Some(part) = right_part.filter(|_| fits(on_right, length)) {
            own = joined_right(own);
            self.set_part(right, joined_left(part));
        }
        self.set_part(pos, own);
    }

    /// The neighbours which held on to the shelf at `pos` let go of it: it has no signal, or is
    /// gone (`updateNeighborsAfterPoweringDown`).
    pub(super) fn shelf_left(&mut self, pos: [i32; 3], state: BlockState) {
        let Some(front) = facing(state) else {
            return;
        };
        let left = front.clockwise().from(pos);
        if let Some(part) = part_at(self, left, front) {
            self.set_part(left, left_right(part));
        }
        let right = front.counter_clockwise().from(pos);
        if let Some(part) = part_at(self, right, front) {
            self.set_part(right, left_left(part));
        }
    }

    fn set_part(&mut self, pos @ [x, y, z]: [i32; 3], part: SideChain) {
        let Some(state) = self.block_state(x, y, z) else {
            return;
        };
        if state.get(properties::SIDE_CHAIN) != Some(part)
            && let Some(new) = state.set(properties::SIDE_CHAIN, part)
        {
            self.change_block(pos, new, UPDATE_ALL);
        }
    }
}
