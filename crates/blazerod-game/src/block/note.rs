//! Note blocks (`NoteBlock`): the instrument the blocks around give, and when one sounds.

use blazerod_data::{Block, BlockState, properties, properties::Instrument};

use super::Refusal;
use super::family::with;
use super::redstone::has_neighbor_signal;
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_ALL;

/// The notes a click goes through.
const NOTES: u8 = 25;

/// `worksAboveNoteBlock`: the heads, which are read above a note block and not below.
#[must_use]
pub(crate) fn works_above(instrument: Instrument) -> bool {
    use Instrument::{Creeper, CustomHead, Dragon, Piglin, Skeleton, WitherSkeleton, Zombie};
    matches!(
        instrument,
        Zombie | Skeleton | Creeper | Dragon | WitherSkeleton | Piglin | CustomHead
    )
}

/// `setInstrument`: that of the head above, else that of the block below if it is not a head.
pub(super) fn instrumented(
    state: BlockState,
    above: BlockState,
    below: BlockState,
) -> Result<BlockState, Refusal> {
    let instrument = if works_above(above.instrument()) {
        above.instrument()
    } else if works_above(below.instrument()) {
        Instrument::Harp
    } else {
        below.instrument()
    };
    with(state, properties::INSTRUMENT, instrument)
}

/// The state after a click: the next note.
pub(crate) fn tuned(state: BlockState) -> Option<BlockState> {
    let note = state.get(properties::NOTE)?;
    state.set(properties::NOTE, (note + 1) % NOTES)
}

impl LoadedChunks {
    /// `playNote`: asks for the block event, unless something lies on a note block which plays
    /// no head.
    pub(crate) fn play_note(&mut self, pos @ [x, y, z]: [i32; 3]) {
        let Some(state) = self.block_state(x, y, z) else {
            return;
        };
        let heard = state.get(properties::INSTRUMENT).is_some_and(works_above)
            || self.block_state(x, y + 1, z).is_none_or(BlockState::air);
        if heard {
            self.asked_events.push((pos, Block::NOTE_BLOCK, 0, 0));
        }
    }

    /// `NoteBlock.neighborChanged`: a signal which comes plays it.
    pub(super) fn note_changed(&mut self, pos: [i32; 3], state: BlockState) {
        let signal = has_neighbor_signal(self, pos);
        if state.get(properties::POWERED) == Some(!signal) {
            if signal {
                self.play_note(pos);
            }
            if let Some(new) = state.set(properties::POWERED, signal) {
                self.change_block(pos, new, UPDATE_ALL);
            }
        }
    }
}
