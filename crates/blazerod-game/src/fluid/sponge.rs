//! `SpongeBlock` and `WetSpongeBlock`.

use std::collections::{HashSet, VecDeque};

use blazerod_data::{Block, BlockState, Fluid, SoundEvent};

use super::bucket::User;
use super::{FluidEffect, Liquid, air, at, is_liquid_block};
use crate::block::Direction;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS, Update};

/// `MAX_DEPTH`, and `MAX_COUNT` with the sponge itself.
const DEPTH: u8 = 6;
const COUNT: usize = 65;

/// `Direction.values()`.
const AROUND: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

impl LoadedChunks {
    /// `onPlace` of a dry or wet sponge just written at `pos`: the block which stands after it.
    pub(crate) fn sponge_placed(&mut self, pos: [i32; 3], state: BlockState) -> BlockState {
        if state.block() == Block::SPONGE {
            self.try_absorb(pos);
        } else if self.fluid_rules.water_evaporates {
            self.change_block(pos, Block::SPONGE.default_state(), UPDATE_ALL);
            self.fluid_effects.push((pos, FluidEffect::Dried));
        }
        at(self, pos)
    }

    /// `neighborChanged` of the sponge at `pos`, from inside a chain of updates: what it writes
    /// asks for updates which wait until it is done, and are returned in order.
    pub(crate) fn sponge_updated(&mut self, pos: [i32; 3]) -> Vec<Update> {
        self.deferred = Some(Vec::new());
        self.try_absorb(pos);
        self.deferred.take().unwrap_or_default()
    }

    /// `tryAbsorbWater`.
    fn try_absorb(&mut self, pos: [i32; 3]) {
        if self.soak(pos) {
            let wet = Block::WET_SPONGE.default_state();
            self.change_block(pos, wet, UPDATE_CLIENTS);
            let sound = FluidEffect::Sound(SoundEvent::BLOCK_SPONGE_ABSORB);
            self.fluid_effects.push((pos, sound));
        }
    }

    /// `removeWaterBreadthFirstSearch`: whether any water was taken.
    fn soak(&mut self, start: [i32; 3]) -> bool {
        let mut queue = VecDeque::from([(start, 0)]);
        let mut visited = HashSet::new();
        let mut count = 0;
        while let Some((pos, depth)) = queue.pop_front() {
            if !visited.insert(pos) || (pos != start && !self.take_water(pos)) {
                continue;
            }
            count += 1;
            if count >= COUNT {
                break;
            }
            if depth < DEPTH {
                queue.extend(AROUND.map(|direction| (direction.from(pos), depth + 1)));
            }
        }
        count > 1
    }

    fn take_water(&mut self, pos: [i32; 3]) -> bool {
        let state = at(self, pos);
        if Liquid::of(state).is_none_or(|liquid| liquid.fluid != Fluid::WATER) {
            return false;
        }
        let no_one = User {
            sneaking: false,
            creative: false,
        };
        if self.pick_up(pos, no_one).is_some() {
            return true;
        }
        let plant = matches!(
            state.block(),
            Block::KELP | Block::KELP_PLANT | Block::SEAGRASS | Block::TALL_SEAGRASS
        );
        if plant {
            self.soaked.push((pos, state));
        }
        let taken = plant || is_liquid_block(state);
        if taken {
            self.change_block(pos, air(), UPDATE_ALL);
        }
        taken
    }
}
