//! The pale moss carpet (`MossyCarpetBlock`): a carpet which climbs the walls beside it, one
//! or two cells high.

use std::ops::RangeInclusive;

use blazerod_data::{Block, BlockState, Property, properties, properties::Side};
use blazerod_worldgen::feature::can_attach_to;
use blazerod_worldgen::random::RandomSource;

use super::context::{Context, World};
use super::family::with;
use super::{Direction, Refusal};
use crate::collision::BlockView;

/// `Direction.Plane.HORIZONTAL`, the order of its draws.
const SIDES: [(Direction, Property<Side>); 4] = [
    (Direction::North, properties::NORTH_SIDE),
    (Direction::East, properties::EAST_SIDE),
    (Direction::South, properties::SOUTH_SIDE),
    (Direction::West, properties::WEST_SIDE),
];

fn is_base(state: BlockState) -> bool {
    state.get(properties::BOTTOM) == Some(true)
}

fn is_carpet(state: BlockState) -> bool {
    state.block() == Block::PALE_MOSS_CARPET
}

/// Whether `state` has anything of it to show (`hasFaces`).
fn has_faces(state: BlockState) -> bool {
    let climbs = |&(_, side): &_| state.get(side) != Some(Side::None);
    is_base(state) || SIDES.iter().any(climbs)
}

/// `getUpdatedState`: a side climbs where the wall beside holds it, as a new one with `grow` or
/// on the base; it is tall under the side of the carpet above.
fn updated<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    grow: bool,
) -> Result<BlockState, Refusal> {
    let grow = grow || is_base(state);
    let mut state = state;
    for (towards, property) in SIDES {
        let wall = world.state(towards.from(pos))?;
        let mut side = if !can_attach_to(wall, towards.opposite() as usize) {
            Side::None
        } else if grow {
            Side::Low
        } else {
            state.get(property).ok_or(Refusal::Unsupported)?
        };
        if side == Side::Low {
            let above = world.state(Direction::Up.from(pos))?;
            if is_carpet(above) && !is_base(above) && above.get(property) != Some(Side::None) {
                side = Side::Tall;
            }
            if !is_base(state) {
                let below = world.state(Direction::Down.from(pos))?;
                if is_carpet(below) && below.get(property) == Some(Side::None) {
                    side = Side::None;
                }
            }
        }
        state = with(state, property, side)?;
    }
    Ok(state)
}

/// `getStateForPlacement`.
pub(super) fn placement<V: BlockView>(context: &Context<V>) -> Result<BlockState, Refusal> {
    let carpet = Block::PALE_MOSS_CARPET.default_state();
    updated(&context.world, context.pos, carpet, true)
}

/// `canSurvive`: the base on anything, a side on the base.
pub(super) fn survives<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<bool, Refusal> {
    let below = world.state(Direction::Down.from(pos))?;
    Ok(if is_base(state) {
        !below.air()
    } else {
        is_carpet(below) && is_base(below)
    })
}

/// `updateShape`.
pub(super) fn shape<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<BlockState, Refusal> {
    let air = Block::AIR.default_state();
    if !survives(world, pos, state)? {
        return Ok(air);
    }
    let state = updated(world, pos, state, false)?;
    Ok(if has_faces(state) { state } else { air })
}

/// `setPlacedBy`: what a carpet laid by hand grows above itself (`createTopperWithSideChance`),
/// one chance in two for each wall.
pub(crate) fn topper<V: BlockView>(
    view: &V,
    heights: RangeInclusive<i32>,
    pos: [i32; 3],
    random: &mut dyn RandomSource,
) -> Option<BlockState> {
    let world = World { view, heights };
    let above = Direction::Up.from(pos);
    let there = world.state(above).ok()?;
    let fits = if is_carpet(there) {
        !is_base(there)
    } else {
        there.replaceable()
    };
    if !fits {
        return None;
    }
    let side = Block::PALE_MOSS_CARPET.default_state();
    let side = side.set(properties::BOTTOM, false)?;
    let mut grown = updated(&world, above, side, true).ok()?;
    for (_, property) in SIDES {
        if grown.get(property) != Some(Side::None) && !random.next_bool() {
            grown = grown.set(property, Side::None)?;
        }
    }
    (has_faces(grown) && grown != there).then_some(grown)
}
