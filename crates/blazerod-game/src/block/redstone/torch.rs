//! Redstone torches (`RedstoneTorchBlock`, `RedstoneWallTorchBlock`), which give the opposite of
//! what their support does, and burn out if that changes too often.

use blazerod_data::{Block, BlockState, properties};
use blazerod_world::ticks::NORMAL_PRIORITY;

use super::{MAX_SIGNAL, signal};
use crate::block::Direction;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_ALL;

/// The game ticks a torch takes to answer.
const DELAY: i32 = 2;
/// So many times off within [`MEMORY`] game ticks, and a torch burns out.
const BURNOUT: usize = 8;
const MEMORY: i64 = 60;
/// The game ticks before a burnt out torch tries again.
const RESTART: i32 = 160;
/// `LevelEvent.REDSTONE_TORCH_BURNOUT`.
const BURNT_OUT: i32 = 1502;

pub(super) fn is_torch(state: BlockState) -> bool {
    matches!(
        state.block().class(),
        "RedstoneTorchBlock" | "RedstoneWallTorchBlock"
    )
}

fn is_lit(state: BlockState) -> bool {
    state.get(properties::LIT) == Some(true)
}

/// The side a wall torch looks to, none for a standing one.
fn facing(state: BlockState) -> Option<Direction> {
    state.get(properties::FACING).map(Direction::of)
}

/// The side of the support, from the torch.
fn support(state: BlockState) -> Direction {
    facing(state).map_or(Direction::Down, Direction::opposite)
}

/// `getSignal`: all around, but not into the support of a standing torch nor behind a wall one.
pub(super) fn own_signal(state: BlockState, towards: Direction) -> u8 {
    let kept = facing(state).unwrap_or(Direction::Up);
    let gives = is_lit(state) && towards != kept;
    if gives { MAX_SIGNAL } else { 0 }
}

/// `getDirectSignal`: strong power to the block above only.
pub(super) fn direct_signal(state: BlockState, towards: Direction) -> u8 {
    match towards {
        Direction::Down => own_signal(state, towards),
        _ => 0,
    }
}

impl LoadedChunks {
    /// Whether the support of the torch `state` at `pos` is powered (`hasNeighborSignal`).
    fn torch_powered(&self, pos: [i32; 3], state: BlockState) -> bool {
        let towards = support(state);
        signal(self, towards.from(pos), towards, true) > 0
    }

    pub(super) fn torch_changed(&mut self, pos: [i32; 3], state: BlockState) {
        let block = state.block();
        if is_lit(state) == self.torch_powered(pos, state) && !self.will_tick(pos, block) {
            self.schedule_tick(pos, block, DELAY, NORMAL_PRIORITY);
        }
    }

    /// Around each of its six neighbours (`notifyNeighbors`), as it is written and as it goes.
    pub(super) fn torch_notifies(&mut self, pos: [i32; 3], block: Block) {
        for towards in Direction::ALL {
            self.update_neighbors(towards.from(pos), block);
        }
    }

    pub(crate) fn torch_tick(&mut self, pos: [i32; 3], state: BlockState) {
        let powered = self.torch_powered(pos, state);
        let now = self.tick_time;
        while self
            .torch_toggles
            .front()
            .is_some_and(|&(_, when)| now - when > MEMORY)
        {
            self.torch_toggles.pop_front();
        }
        let lit = is_lit(state);
        let Some(other) = state.set(properties::LIT, !lit) else {
            return;
        };
        if lit && powered {
            self.change_block(pos, other, UPDATE_ALL);
            self.torch_toggles.push_back((pos, now));
            if self.burnt_out(pos) {
                self.level_events.push((pos, BURNT_OUT, 0));
                let [x, y, z] = pos;
                if let Some(there) = crate::collision::BlockView::block_state(self, x, y, z) {
                    self.schedule_tick(pos, there.block(), RESTART, NORMAL_PRIORITY);
                }
            }
        } else if !lit && !powered && !self.burnt_out(pos) {
            self.change_block(pos, other, UPDATE_ALL);
        }
    }

    fn burnt_out(&self, pos: [i32; 3]) -> bool {
        let here = self.torch_toggles.iter().filter(|&&(at, _)| at == pos);
        here.count() >= BURNOUT
    }
}
