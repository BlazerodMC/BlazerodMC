//! Vines: the faces they hang by, how they are placed and how they spread (`VineBlock`).

use blazerod_data::{Block, BlockState, Property, properties};
use blazerod_worldgen::feature::can_attach_to;
use blazerod_worldgen::random::RandomSource;

use super::context::{Context, World};
use super::family::with;
use super::random::Write;
use super::{Direction, Refusal};
use crate::collision::BlockView;
use crate::world_change::UPDATE_CLIENTS;

/// `Direction.Plane.HORIZONTAL`, the order of its draws.
const SIDES: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];

/// The six directions in the order a draw names them (`Direction.getRandom`).
const DRAWN: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

/// `canSpread` gives up past this many vines around.
const CROWD: usize = 4;

/// The property of the face towards `towards`; a vine has none below.
fn face(towards: Direction) -> Option<Property<bool>> {
    Some(match towards {
        Direction::Up => properties::UP,
        Direction::North => properties::NORTH,
        Direction::East => properties::EAST,
        Direction::South => properties::SOUTH,
        Direction::West => properties::WEST,
        Direction::Down => return None,
    })
}

fn has(state: BlockState, towards: Direction) -> bool {
    face(towards).and_then(|face| state.get(face)) == Some(true)
}

fn set(state: BlockState, towards: Direction, value: bool) -> Result<BlockState, Refusal> {
    with(state, face(towards).ok_or(Refusal::Unsupported)?, value)
}

fn hangs_sideways(state: BlockState) -> bool {
    SIDES.iter().any(|&side| has(state, side))
}

/// `isAcceptableNeighbour`: the block at `at` offers its face which looks back.
fn offers<V: BlockView>(
    world: &World<V>,
    at: [i32; 3],
    towards: Direction,
) -> Result<bool, Refusal> {
    Ok(can_attach_to(world.state(at)?, towards.opposite() as usize))
}

/// `canSupportAtFace`: a neighbour, or for a side the vine above with the same face.
fn supported<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    towards: Direction,
) -> Result<bool, Refusal> {
    if towards == Direction::Down {
        return Ok(false);
    }
    if offers(world, towards.from(pos), towards)? {
        return Ok(true);
    }
    let above = world.state(Direction::Up.from(pos))?;
    Ok(towards != Direction::Up && above.block() == Block::VINE && has(above, towards))
}

/// `state` without the faces which nothing holds any more (`VineBlock.getUpdatedState`).
pub(super) fn updated<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<BlockState, Refusal> {
    let faces = [Direction::Up].into_iter().chain(SIDES);
    let mut kept = state;
    for towards in faces.filter(|&towards| has(state, towards)) {
        let held = match towards {
            // The face upwards asks the block above for its top, not for the face it touches.
            Direction::Up => offers(world, towards.from(pos), Direction::Down)?,
            side => supported(world, pos, side)?,
        };
        kept = set(kept, towards, held)?;
    }
    Ok(kept)
}

/// `hasFaces`.
pub(super) fn holds(state: BlockState) -> bool {
    has(state, Direction::Up) || hangs_sideways(state)
}

/// What a vine placed by hand makes (`VineBlock.getStateForPlacement`): the first face, in the
/// order the player looks, which would hold and is not there yet.
pub(super) fn placement<V: BlockView>(context: &Context<V>) -> Result<BlockState, Refusal> {
    let there = context.state(context.pos)?;
    let vine = (there.block() == Block::VINE).then_some(there);
    for towards in context.directions() {
        let taken = vine.is_some_and(|vine| has(vine, towards));
        if !taken && supported(context, context.pos, towards)? {
            return set(vine.unwrap_or(Block::VINE.default_state()), towards, true);
        }
    }
    // A vine with nothing to add stays as it is; elsewhere there is nothing to place.
    vine.ok_or(Refusal::Denied)
}

/// `canSpread`: at most four vines in the box of 9 by 3 by 9 around, itself included.
fn roomy<V: BlockView>(world: &World<V>, [x, y, z]: [i32; 3]) -> Result<bool, Refusal> {
    let mut vines = 0;
    for dy in -1..=1 {
        for dz in -4..=4 {
            for dx in -4..=4 {
                let state = world.state([x + dx, y + dy, z + dz])?;
                vines += usize::from(state.block() == Block::VINE);
                if vines > CROWD {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

/// One vine in four ticks spreads, to a direction drawn among the six (`VineBlock.randomTick`,
/// behind the game rule `spread_vines`).
pub(super) fn random_tick<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    if random.next_int_bounded(4) != 0 {
        return Ok(());
    }
    let towards = DRAWN[random.next_int_bounded(6) as usize];
    let used = match towards {
        Direction::Down => false,
        Direction::Up => upwards(world, pos, state, random, writes)?,
        side if has(state, side) => false,
        side => {
            if roomy(world, pos)? {
                aside(world, pos, state, side, random, writes)?;
            }
            true
        }
    };
    // A direction which leaves nothing to do upwards or aside spreads the vine downwards.
    if !used {
        downwards(world, pos, state, random, writes)?;
    }
    Ok(())
}

/// The spread upwards: a face on the block above, or a vine in the air there. False if neither
/// is possible.
fn upwards<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<bool, Refusal> {
    let above = Direction::Up.from(pos);
    if !world.heights.contains(&above[1]) {
        return Ok(false);
    }
    if supported(world, pos, Direction::Up)? {
        writes.push((pos, set(state, Direction::Up, true)?, UPDATE_CLIENTS));
        return Ok(true);
    }
    if !world.state(above)?.air() {
        return Ok(false);
    }
    if roomy(world, pos)? {
        let mut grown = state;
        for side in SIDES {
            // The coin comes first, tossed whether or not the face could hold up there.
            let stays = !random.next_bool() && offers(world, side.from(above), side)?;
            if !stays {
                grown = set(grown, side, false)?;
            }
        }
        if hangs_sideways(grown) {
            writes.push((above, grown, UPDATE_CLIENTS));
        }
    }
    Ok(true)
}

/// The spread downwards, into air or the vine below: each side face of this one passes on the
/// toss of a coin.
fn downwards<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    let below = Direction::Down.from(pos);
    if !world.heights.contains(&below[1]) {
        return Ok(());
    }
    let there = world.state(below)?;
    let before = if there.air() {
        Block::VINE.default_state()
    } else if there.block() == Block::VINE {
        there
    } else {
        return Ok(());
    };
    let mut after = before;
    for side in SIDES {
        // A coin for every side, whether this vine has the face or not.
        if random.next_bool() && has(state, side) {
            after = set(after, side, true)?;
        }
    }
    if after != before && hangs_sideways(after) {
        writes.push((below, after, UPDATE_CLIENTS));
    }
    Ok(())
}

/// The spread to the side `towards`, where the vine has no face.
fn aside<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    let beside = towards.from(pos);
    if !world.state(beside)?.air() {
        if offers(world, beside, towards)? {
            writes.push((pos, set(state, towards, true)?, UPDATE_CLIENTS));
        }
        return Ok(());
    }
    let mut write = |at, face| -> Result<(), Refusal> {
        let vine = set(Block::VINE.default_state(), face, true)?;
        writes.push((at, vine, UPDATE_CLIENTS));
        Ok(())
    };
    let turns = [towards.clockwise(), towards.clockwise().opposite()];
    // Along the wall the vine already hangs on, else around the corner.
    for turn in turns {
        if has(state, turn) && offers(world, turn.from(beside), turn)? {
            return write(beside, turn);
        }
    }
    let back = towards.opposite();
    for turn in turns {
        let corner = turn.from(beside);
        if has(state, turn) && world.state(corner)?.air() && offers(world, turn.from(pos), back)? {
            return write(corner, back);
        }
    }
    if f64::from(random.next_float()) < 0.05
        && offers(world, Direction::Up.from(beside), Direction::Up)?
    {
        write(beside, Direction::Up)?;
    }
    Ok(())
}
