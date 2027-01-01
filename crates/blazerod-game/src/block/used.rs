//! What a hand does to a block which only changes its own state (`useWithoutItem` of
//! `DoorBlock`, `TrapDoorBlock`, `FenceGateBlock`, `LeverBlock` and `ButtonBlock`), writing
//! nothing.
//!
//! The other half of a door follows through [`super::update_shape`].

use blazerod_data::{BlockState, SoundEvent, properties};

use super::Direction;
use super::context::horizontal;
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS};

/// `Block.UPDATE_IMMEDIATE`: only the client reads it.
const UPDATE_IMMEDIATE: u16 = 8;
/// The flags of a door or a gate.
const DOOR_FLAGS: u16 = UPDATE_CLIENTS | UPDATE_IMMEDIATE;

/// What the click writes, and the sound the others hear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Used {
    pub state: BlockState,
    pub flags: u16,
    /// Id in the `minecraft:sound_event` registry.
    pub sound: i32,
    pub volume: f32,
    /// `None` for one drawn between 0.9 and 1.
    pub pitch: Option<f32>,
    /// The client of a lever's clicker does not play its own click: the server sends it too.
    pub echoed: bool,
    /// The game ticks after which a button asks to come back up.
    pub press_ticks: Option<u8>,
}

/// What the block `state` becomes under the hand of a player turned to `yaw`. `None` if it does
/// not answer: iron, or another kind of block.
pub(crate) fn used(state: BlockState, yaw: f32) -> Option<Used> {
    let block = state.block();
    let opening = block.opening().filter(|opening| opening.by_hand)?;
    let (next, flags) = match block.interaction() {
        "LeverBlock" => {
            let powered = !state.get(properties::POWERED)?;
            let next = state.set(properties::POWERED, powered)?;
            return Some(Used {
                state: next,
                flags: UPDATE_ALL,
                sound: opening.open,
                volume: 0.3,
                pitch: Some(if powered { 0.6 } else { 0.5 }),
                echoed: true,
                press_ticks: None,
            });
        }
        "ButtonBlock" => {
            // A button already down answers without doing anything ([`held_down`]).
            let next = state.set(properties::POWERED, true)?;
            return (!state.get(properties::POWERED)?).then_some(Used {
                state: next,
                flags: UPDATE_ALL,
                sound: opening.open,
                volume: 1.0,
                pitch: Some(1.0),
                echoed: false,
                press_ticks: opening.press_ticks,
            });
        }
        "DoorBlock" => (state, DOOR_FLAGS),
        "TrapDoorBlock" => (state, UPDATE_CLIENTS),
        "FenceGateBlock" => {
            // A gate opens away from the player.
            let towards = horizontal(yaw);
            let facing = Direction::of(state.get(properties::FACING)?);
            let turn = !state.get(properties::OPEN)? && facing == towards.opposite();
            let next = match turn {
                true => state.set(properties::FACING, towards.facing())?,
                false => state,
            };
            (next, DOOR_FLAGS)
        }
        _ => return None,
    };
    let open = !next.get(properties::OPEN)?;
    Some(Used {
        state: next.set(properties::OPEN, open)?,
        flags,
        sound: if open { opening.open } else { opening.close },
        volume: 1.0,
        pitch: None,
        echoed: false,
        press_ticks: None,
    })
}

/// What the burst of a wind charge makes of the block `state` (`onExplosionHit`): doors,
/// trapdoors and gates which no signal holds turn, a button goes down, a lever is pulled, a lit
/// candle goes out. A bell rings, which is not a change of state.
pub(crate) fn burst(state: BlockState) -> Option<Used> {
    let powered = state.get(properties::POWERED) == Some(true);
    match state.block().interaction() {
        "LeverBlock" | "ButtonBlock" => used(state, 0.0),
        "DoorBlock" => {
            let lower = state.get(properties::HALF) == Some(properties::Half::Lower);
            used(state, 0.0).filter(|_| lower && !powered)
        }
        "TrapDoorBlock" => used(state, 0.0).filter(|_| !powered),
        // A gate keeps the way it faces, and tells what is beside it, which a hand does not.
        "FenceGateBlock" => used(state, 0.0).filter(|_| !powered).and_then(|used| {
            let open = !state.get(properties::OPEN)?;
            let state = state.set(properties::OPEN, open)?;
            let flags = UPDATE_ALL;
            Some(Used {
                state,
                flags,
                ..used
            })
        }),
        _ => {
            let candle = matches!(state.block().class(), "CandleBlock" | "CandleCakeBlock");
            if !candle || state.get(properties::LIT) != Some(true) {
                return None;
            }
            Some(Used {
                state: state.set(properties::LIT, false)?,
                flags: UPDATE_ALL | UPDATE_IMMEDIATE,
                sound: SoundEvent::BLOCK_CANDLE_EXTINGUISH.id().into(),
                volume: 1.0,
                pitch: Some(1.0),
                echoed: false,
                press_ticks: None,
            })
        }
    }
}

/// A button which is down: it answers a click, and nothing happens (`CONSUME`).
pub(crate) fn held_down(state: BlockState) -> bool {
    state.block().interaction() == "ButtonBlock" && state.get(properties::POWERED) == Some(true)
}

#[cfg(test)]
mod tests;
