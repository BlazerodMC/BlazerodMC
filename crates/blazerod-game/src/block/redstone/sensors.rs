//! What senses the world: the target.

use blazerod_data::{Block, properties};
use blazerod_world::ChunkPos;
use blazerod_world::ticks::NORMAL_PRIORITY;

use crate::block::Direction;
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_ALL;

/// How long a target gives a signal after an arrow (`ACTIVATION_TICKS_ARROWS`).
pub(crate) const ARROW_ON_TARGET: i32 = 20;
/// And after anything else.
pub(crate) const OTHER_ON_TARGET: i32 = 8;

/// The signal of a hit at `at` on the face `face` of a target: 15 at the middle, down to 1 at
/// the edge.
fn strength(at: [f64; 3], face: Direction) -> u8 {
    let across = face.from([0; 3]);
    let off = (0..3)
        .filter(|&a| across[a] == 0)
        .map(|a| (at[a] - at[a].floor() - 0.5).abs())
        .fold(0.0, f64::max);
    (15.0 * ((0.5 - off) / 0.5).clamp(0.0, 1.0)).ceil().max(1.0) as u8
}

impl LoadedChunks {
    /// A projectile has struck the block at `pos` (`TargetBlock.onProjectileHit`): a target
    /// which is not giving a signal yet gives one for `ticks`.
    pub(crate) fn hit_target(&mut self, pos: [i32; 3], at: [f64; 3], face: Direction, ticks: i32) {
        let [x, y, z] = pos;
        let state = self.block_state(x, y, z);
        let Some(state) = state.filter(|state| state.block() == Block::TARGET) else {
            return;
        };
        let chunk = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        if self.ticks.waits(chunk, pos, Block::TARGET) {
            return;
        }
        if let Some(new) = state.set(properties::POWER, strength(at, face)) {
            self.change_block(pos, new, UPDATE_ALL);
        }
        self.schedule_tick(pos, Block::TARGET, ticks, NORMAL_PRIORITY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_of_a_target_gives_15_and_its_edge_1() {
        let up = |x, z| strength([x, 5.0, z], Direction::Up);
        assert_eq!(up(3.5, 7.5), 15);
        assert_eq!(up(3.75, 7.5), 8);
        assert_eq!(up(3.5, 7.75), 8);
        assert_eq!(up(3.0, 7.5), 1);
        // The farther of the two counts, and the depth does not.
        assert_eq!(up(3.6, 7.9), 3);
        assert_eq!(strength([3.0, 5.5, 7.5], Direction::West), 15);
        assert_eq!(strength([3.5, 5.5, 7.0], Direction::North), 15);
    }
}
