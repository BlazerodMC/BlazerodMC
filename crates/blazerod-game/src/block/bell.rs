//! Bells (`BellBlock`): how they hang, where a hit rings them and what a ring asks for.

use blazerod_data::{Block, BlockState, properties};

use super::context::{CENTER, FULL, World};
use super::family::with;
use super::redstone::has_neighbor_signal;
use super::{Direction, Refusal};
use crate::collision::BlockView;
use crate::loaded_chunks::LoadedChunks;
use crate::world_change::UPDATE_ALL;

/// The height of a click above which the yoke is hit, not the bell.
const BELL_TOP: f32 = 0.8124;

/// The block event of a ring (`EVENT_BELL_RING`).
const RING: u8 = 1;

fn facing(state: BlockState) -> Result<Direction, Refusal> {
    let facing = state.get(properties::FACING).ok_or(Refusal::Unsupported)?;
    Ok(Direction::of(facing))
}

/// Where what holds it is.
fn support(state: BlockState) -> Result<Direction, Refusal> {
    Ok(match state.get(properties::ATTACHMENT) {
        Some(properties::Attachment::Floor) => Direction::Down,
        Some(properties::Attachment::Ceiling) => Direction::Up,
        _ => facing(state)?,
    })
}

/// `canSurvive`: the middle of a ceiling is enough, else a full face.
pub(super) fn survives<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<bool, Refusal> {
    let towards = support(state)?;
    let at = towards.from(pos);
    let next = world.state(at)?;
    let needed = if towards == Direction::Up {
        CENTER
    } else {
        FULL
    };
    Ok(world.sturdy(next, at, towards.opposite(), needed))
}

/// `updateShape`: it goes with its only support, and hangs between two walls once there are two.
pub(super) fn shape<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> Result<BlockState, Refusal> {
    use properties::Attachment::{DoubleWall, SingleWall};
    let attachment = state.get(properties::ATTACHMENT);
    if towards == support(state)? && attachment != Some(DoubleWall) && !survives(world, pos, state)?
    {
        return Ok(Block::AIR.default_state());
    }
    let facing = facing(state)?;
    if towards.axis() != facing.axis() {
        return Ok(state);
    }
    let sturdy = |face| world.sturdy(next, towards.from(pos), face, FULL);
    // Two walls are asked for their far face, the second for the one towards the bell.
    if attachment == Some(DoubleWall) && !sturdy(towards) {
        let state = with(state, properties::ATTACHMENT, SingleWall)?;
        return with(state, properties::FACING, towards.opposite().facing());
    }
    if attachment == Some(SingleWall) && towards == facing.opposite() && sturdy(towards.opposite())
    {
        return with(state, properties::ATTACHMENT, DoubleWall);
    }
    Ok(state)
}

/// `isProperHit`: a side of the bell itself, `height` above the bottom of the block.
pub(crate) fn proper_hit(state: BlockState, face: Direction, height: f64) -> bool {
    use properties::Attachment::{Ceiling, Floor};
    let Ok(facing) = facing(state) else {
        return false;
    };
    if matches!(face, Direction::Down | Direction::Up) || height > f64::from(BELL_TOP) {
        return false;
    }
    match state.get(properties::ATTACHMENT) {
        Some(Floor) => facing.axis() == face.axis(),
        Some(Ceiling) => true,
        _ => facing.axis() != face.axis(),
    }
}

impl LoadedChunks {
    /// `attemptToRing`: the sound, at once, and the block event which swings the bell, from the
    /// side `hit`, or else from where it faces.
    pub(crate) fn ring_bell(&mut self, pos @ [x, y, z]: [i32; 3], hit: Option<Direction>) {
        let state = self.block_state(x, y, z);
        let Some(state) = state.filter(|state| state.block() == Block::BELL) else {
            return;
        };
        let Some(side) = hit.or_else(|| facing(state).ok()) else {
            return;
        };
        self.rings.push(pos);
        // `Direction.get3DDataValue` is the order of the enum.
        self.asked_events.push((pos, Block::BELL, RING, side as u8));
    }

    /// `onProjectileHit` of the block at `pos`, hit at `at` on its `face`.
    pub(crate) fn projectile_hit_bell(&mut self, pos: [i32; 3], at: [f64; 3], face: Direction) {
        let [x, y, z] = pos;
        let height = at[1] - f64::from(y);
        let state = self.block_state(x, y, z);
        if state.is_some_and(|state| proper_hit(state, face, height)) {
            self.ring_bell(pos, Some(face));
        }
    }

    /// `BellBlock.neighborChanged`: a signal which comes rings it.
    pub(super) fn bell_changed(&mut self, pos: [i32; 3], state: BlockState) {
        let signal = has_neighbor_signal(self, pos);
        if state.get(properties::POWERED) == Some(!signal) {
            if signal {
                self.ring_bell(pos, None);
            }
            if let Some(new) = state.set(properties::POWERED, signal) {
                self.change_block(pos, new, UPDATE_ALL);
            }
        }
    }
}
