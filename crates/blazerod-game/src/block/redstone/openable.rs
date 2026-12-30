//! Doors, trapdoors and fence gates which open by power (`DoorBlock`, `TrapDoorBlock`,
//! `FenceGateBlock`).

use blazerod_data::{Block, BlockState, Fluid, properties};

use super::{Direction, has_neighbor_signal, unknown_reaches};
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_CLIENTS;

impl LoadedChunks {
    /// `neighborChanged` of the door, trapdoor or gate `state` at `pos`, told by `source`.
    /// It opens when power comes and closes when it goes: a hand may turn it in between.
    pub(super) fn openable_changed(&mut self, pos: [i32; 3], state: BlockState, source: Block) {
        let class = state.block().shape_update();
        let other_half = match class {
            "DoorBlock" => {
                // A door does not listen to a door of its own kind.
                if state.block() == source {
                    return;
                }
                match state.get(properties::HALF) {
                    Some(properties::Half::Lower) => Some(Direction::Up.from(pos)),
                    _ => Some(Direction::Down.from(pos)),
                }
            }
            _ => None,
        };
        let halves = [Some(pos), other_half];
        let mut halves = halves.into_iter().flatten();
        let powered = halves.clone().any(|half| has_neighbor_signal(self, half));
        // Left as it is rather than closed under a source which may be powering it.
        if !powered && halves.any(|half| unknown_reaches(self, half)) {
            return;
        }
        let (Some(was), Some(open)) = (state.get(properties::POWERED), state.get(properties::OPEN))
        else {
            return;
        };
        if was == powered {
            return;
        }
        let next = state.set(properties::POWERED, powered);
        let Some(next) = next.and_then(|next| next.set(properties::OPEN, powered)) else {
            return;
        };
        let sound = state.block().opening();
        let sound = sound.map(|opening| if powered { opening.open } else { opening.close });
        // A gate writes before it sounds, the others after.
        let first = class != "FenceGateBlock";
        if open != powered && first {
            self.sounds.extend(sound.map(|sound| (pos, sound)));
        }
        self.change_block(pos, next, UPDATE_CLIENTS);
        if open != powered && !first {
            self.sounds.extend(sound.map(|sound| (pos, sound)));
        }
        if class == "TrapDoorBlock" && next.get(properties::WATERLOGGED) == Some(true) {
            let delay = self.fluid_rules.tick_delay(Fluid::WATER);
            self.schedule_fluid_tick(pos, Fluid::WATER, delay);
        }
    }
}
