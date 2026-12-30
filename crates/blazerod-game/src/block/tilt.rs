//! The tilt of a big dripleaf (`BigDripleafBlock`): under what stands on it, under a
//! projectile and against a signal.

use blazerod_data::{Block, BlockState, properties, properties::Tilt};
use blazerod_world::ticks::NORMAL_PRIORITY;

use super::redstone::has_neighbor_signal;
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_CLIENTS;

/// `DELAY_UNTIL_NEXT_TILT_STATE`: the ticks for which a leaf stays so.
fn delay(tilt: Tilt) -> Option<i32> {
    match tilt {
        Tilt::None => None,
        Tilt::Unstable | Tilt::Partial => Some(10),
        Tilt::Full => Some(100),
    }
}

impl LoadedChunks {
    /// `setTilt`, with the sound of a leaf which goes down or comes back.
    fn set_tilt(&mut self, pos: [i32; 3], state: BlockState, tilt: Tilt) {
        if let Some(new) = state.set(properties::TILT, tilt) {
            self.change_block(pos, new, UPDATE_CLIENTS);
        }
    }

    /// `setTiltAndScheduleTick`. A tick which already waits keeps its time.
    fn tilt(&mut self, pos: [i32; 3], state: BlockState, tilt: Tilt, heard: bool) {
        self.set_tilt(pos, state, tilt);
        if heard {
            self.tilts.push((pos, true));
        }
        if let Some(delay) = delay(tilt) {
            self.schedule_tick(pos, Block::BIG_DRIPLEAF, delay, NORMAL_PRIORITY);
        }
    }

    /// `resetTilt`: heard only from a leaf which was tilted.
    fn straighten(&mut self, pos: [i32; 3], state: BlockState) {
        if state.get(properties::TILT) != Some(Tilt::None) {
            self.set_tilt(pos, state, Tilt::None);
            self.tilts.push((pos, false));
        }
    }

    /// `entityInside`, once the caller has seen it stand on the leaf.
    pub(crate) fn step_on_leaf(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let Some(state) = self.block_state(x, y, z) else {
            return;
        };
        if state.get(properties::TILT) == Some(Tilt::None) && !has_neighbor_signal(self, pos) {
            self.tilt(pos, state, Tilt::Unstable, false);
        }
    }

    /// `onProjectileHit`: all the way down at once.
    pub(crate) fn projectile_hit_leaf(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let state = self.block_state(x, y, z);
        if let Some(state) = state.filter(|state| state.block() == Block::BIG_DRIPLEAF) {
            self.tilt(pos, state, Tilt::Full, true);
        }
    }

    /// `BigDripleafBlock.tick`.
    pub(crate) fn leaf_tick(&mut self, pos: [i32; 3], state: BlockState) {
        if has_neighbor_signal(self, pos) {
            return self.straighten(pos, state);
        }
        match state.get(properties::TILT) {
            Some(Tilt::Unstable) => self.tilt(pos, state, Tilt::Partial, true),
            Some(Tilt::Partial) => self.tilt(pos, state, Tilt::Full, true),
            Some(Tilt::Full) => self.straighten(pos, state),
            _ => {}
        }
    }

    /// `BigDripleafBlock.neighborChanged`: a signal holds it up.
    pub(super) fn leaf_changed(&mut self, pos: [i32; 3], state: BlockState) {
        if has_neighbor_signal(self, pos) {
            self.straighten(pos, state);
        }
    }
}
