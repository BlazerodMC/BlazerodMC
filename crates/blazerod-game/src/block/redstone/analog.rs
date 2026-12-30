//! What a comparator reads in a block itself (`getAnalogOutputSignal`), and who hears that it
//! changed (`updateNeighbourForOutputSignal`): the comparators beside, and those behind a
//! conductor beside. Nothing else is walked.

use blazerod_data::properties::{self, Type};
use blazerod_data::{Block, BlockState};

use super::{Direction, MAX_SIGNAL, diode, state_at};
use crate::container;
use crate::inventory::Slot;
use crate::loaded_chunks::LoadedChunks;

/// `getAnalogOutputSignal`. The second `None`: a signal which is not computed yet.
type Analog = Option<Option<u8>>;

/// `hasAnalogOutputSignal`.
pub(crate) fn has_analog(state: BlockState) -> bool {
    matches!(
        state.block().class(),
        "BarrelBlock"
            | "ChestBlock"
            | "TrappedChestBlock"
            | "CopperChestBlock"
            | "WeatheringCopperChestBlock"
            | "FurnaceBlock"
            | "BlastFurnaceBlock"
            | "SmokerBlock"
            | "BrewingStandBlock"
            | "HopperBlock"
            | "DispenserBlock"
            | "DropperBlock"
            | "ShulkerBoxBlock"
            | "CauldronBlock"
            | "LayeredCauldronBlock"
            | "LavaCauldronBlock"
            | "CakeBlock"
            | "CandleCakeBlock"
            | "ComposterBlock"
            | "EndPortalFrameBlock"
            | "RespawnAnchorBlock"
            | "BeehiveBlock"
            | "JukeboxBlock"
            | "LecternBlock"
            | "CopperBulbBlock"
            | "WeatheringCopperBulbBlock"
            | "CopperGolemStatueBlock"
            | "WeatheringCopperGolemStatueBlock"
            | "CrafterBlock"
            | "ChiseledBookShelfBlock"
            | "ShelfBlock"
            | "DecoratedPotBlock"
            | "CommandBlock"
            | "SculkSensorBlock"
            | "CalibratedSculkSensorBlock"
            | "CreakingHeartBlock"
            | "DetectorRailBlock"
    )
}

/// `getRedstoneSignalFromContainer`: how full the slots are, on average, 1 as soon as one is not
/// empty. `None` with an item which is not known.
fn fullness<'a>(slots: impl ExactSizeIterator<Item = &'a Slot>) -> Option<u8> {
    let size = slots.len() as f32;
    let mut full = 0.0f32;
    for slot in slots {
        match slot {
            Slot::Empty => {}
            Slot::Stack(stack) => full += stack.count as f32 / stack.kind.max.min(99) as f32,
            Slot::Unreadable(_) => return None,
        }
    }
    full /= size;
    // `Mth.lerpDiscrete` from 0 to 15.
    Some((full * f32::from(MAX_SIGNAL - 1)).floor() as u8 + u8::from(full > 0.0))
}

impl LoadedChunks {
    pub(super) fn analog(&mut self, pos: [i32; 3], state: BlockState) -> Analog {
        if !has_analog(state) {
            return None;
        }
        let full = |on: bool| u8::from(on) * MAX_SIGNAL;
        Some(match state.block().class() {
            "ChestBlock"
            | "TrappedChestBlock"
            | "CopperChestBlock"
            | "WeatheringCopperChestBlock" => self.chest_signal(pos, state),
            "BarrelBlock" | "FurnaceBlock" | "BlastFurnaceBlock" | "SmokerBlock"
            | "BrewingStandBlock" | "HopperBlock" | "DispenserBlock" | "DropperBlock"
            | "ShulkerBoxBlock" => {
                let slots = self.slots(pos, state.block());
                slots.and_then(|slots| fullness(slots.iter()))
            }
            "LayeredCauldronBlock" | "ComposterBlock" => state.get(properties::LEVEL),
            "CauldronBlock" => Some(0),
            "LavaCauldronBlock" => Some(3),
            "CakeBlock" => state.get(properties::BITES).map(|bites| (7 - bites) * 2),
            "CandleCakeBlock" => Some(14),
            "EndPortalFrameBlock" => state.get(properties::EYE).map(full),
            "RespawnAnchorBlock" => {
                let charges = state.get(properties::CHARGES).map(f32::from);
                charges.map(|c| (c / 4.0 * f32::from(MAX_SIGNAL)).floor() as u8)
            }
            "BeehiveBlock" => state.get(properties::HONEY_LEVEL),
            "CopperBulbBlock" | "WeatheringCopperBulbBlock" => state.get(properties::LIT).map(full),
            // Empty, they give nothing whatever else they hold.
            "JukeboxBlock" => (state.get(properties::HAS_RECORD) == Some(false)).then_some(0),
            "LecternBlock" => (state.get(properties::HAS_BOOK) == Some(false)).then_some(0),
            _ => None,
        })
    }

    /// The slots of the container at `pos`, held or as its file has them.
    fn slots(&mut self, pos: [i32; 3], block: Block) -> Option<Vec<Slot>> {
        if container::kind(block).is_some() {
            return self.container(pos).map(<[Slot]>::to_vec);
        }
        match self.block_entity(pos) {
            Some(entity) => container::read(block, entity).map(Vec::from),
            None => Some(vec![Slot::Empty; container::size(block)]),
        }
    }

    /// A chest, or both halves of a double one, the right one first. Under a conductor, none of
    /// it can be opened and it gives nothing (`isChestBlockedAt`; cats are not there yet).
    fn chest_signal(&mut self, pos: [i32; 3], state: BlockState) -> Option<u8> {
        let facing = state.get(properties::FACING).map(Direction::of)?;
        let kind = state.get(properties::TYPE)?;
        let other = match kind {
            Type::Left => Some((facing.clockwise().from(pos), Type::Right)),
            Type::Right => Some((facing.clockwise().opposite().from(pos), Type::Left)),
            _ => None,
        };
        let other = other.filter(|&(at, kind)| {
            state_at(self, at).is_some_and(|next| {
                next.block() == state.block()
                    && next.get(properties::TYPE) == Some(kind)
                    && next.get(properties::FACING) == state.get(properties::FACING)
            })
        });
        let mut halves = vec![pos];
        if let Some((at, _)) = other {
            let first = usize::from(kind == Type::Right);
            halves.insert(1 - first, at);
        }
        let blocked =
            |at| state_at(self, Direction::Up.from(at)).is_some_and(|s| s.redstone_conductor());
        if halves.iter().any(|&at| blocked(at)) {
            return Some(0);
        }
        let mut slots = Vec::new();
        for at in halves {
            slots.extend(self.slots(at, state.block())?);
        }
        fullness(slots.iter())
    }

    /// `updateNeighbourForOutputSignal`: what `block` at `pos` shows to comparators has changed.
    pub(crate) fn output_changed(&mut self, pos: [i32; 3], block: Block) {
        let horizontal = [
            Direction::North,
            Direction::East,
            Direction::South,
            Direction::West,
        ];
        for towards in horizontal {
            let mut at = towards.from(pos);
            let Some(state) = state_at(self, at) else {
                continue;
            };
            if !diode::is_comparator(state) {
                if !state.redstone_conductor() {
                    continue;
                }
                at = towards.from(at);
                if !state_at(self, at).is_some_and(diode::is_comparator) {
                    continue;
                }
            }
            self.neighbor_changed_at(at, block);
        }
    }
}
