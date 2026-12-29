//! Stalactites and stalagmites of dripstone, sulfur and ice: what holds them, how thick each
//! piece is and how they grow (`SpeleothemBlock` and its three kinds).

use blazerod_data::{Block, BlockState, Fluid, properties};
use blazerod_worldgen::random::RandomSource;

use super::context::{FULL, World, has_fluid_tag, has_tag};
use super::family::with;
use super::random::Write;
use super::{Direction, Refusal};
use crate::collision::BlockView;
use crate::fluid::left_by;
use crate::world_change::UPDATE_ALL;

/// `GROWTH_PROBABILITY_PER_RANDOM_TICK`.
const GROWTH: f32 = 0.011_377_778;

/// How far under a tip a stalagmite is looked for.
const REACH: i32 = 10;

/// Above this block light an icicle melts.
const MELTING_LIGHT: u8 = 4;

/// Which way the tip of `state` points, `None` for another block.
pub(super) fn tip_direction(state: BlockState) -> Option<Direction> {
    if state.block().survival() != "SpeleothemBlock" {
        return None;
    }
    Some(match state.get(properties::VERTICAL_DIRECTION)? {
        properties::VerticalDirection::Up => Direction::Up,
        properties::VerticalDirection::Down => Direction::Down,
    })
}

fn is_tip(state: BlockState, merged_too: bool) -> bool {
    use properties::Thickness;
    tip_direction(state).is_some()
        && match state.get(properties::THICKNESS) {
            Some(Thickness::Tip) => true,
            Some(Thickness::TipMerge) => merged_too,
            _ => false,
        }
}

/// Whether a piece of `block` pointing `tip` holds at `pos`: on a sturdy face behind it, or on
/// more of the same.
pub(super) fn holds<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    block: Block,
    tip: Direction,
) -> Result<bool, Refusal> {
    let at = tip.opposite().from(pos);
    let behind = world.state(at)?;
    Ok(world.sturdy(behind, at, tip, FULL)
        || behind.block() == block && tip_direction(behind) == Some(tip))
}

/// `calculateSpeleothemThickness`. `merge`: opposing tips join.
pub(super) fn thickness<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    block: Block,
    tip: Direction,
    merge: bool,
) -> Result<properties::Thickness, Refusal> {
    use properties::Thickness;
    let front = world.state(tip.from(pos))?;
    let pointing = tip_direction(front);
    if pointing == Some(tip.opposite()) && front.block() == block {
        let merged = front.get(properties::THICKNESS) == Some(Thickness::TipMerge);
        return Ok(match merge || merged {
            true => Thickness::TipMerge,
            false => Thickness::Tip,
        });
    }
    if pointing != Some(tip) {
        return Ok(Thickness::Tip);
    }
    if is_tip(front, true) {
        return Ok(Thickness::Frustum);
    }
    let behind = world.state(tip.opposite().from(pos))?;
    Ok(match tip_direction(behind) == Some(tip) {
        true => Thickness::Middle,
        false => Thickness::Base,
    })
}

/// Whether the piece at `pos` is the one its column starts from.
pub(super) fn starts<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    block: Block,
    tip: Direction,
) -> Result<bool, Refusal> {
    Ok(world.state(tip.opposite().from(pos))?.block() != block)
}

/// What `IcicleBlock.wouldMelt` asks of the place.
fn would_melt<V: BlockView>(world: &World<V>, [x, y, z]: [i32; 3]) -> Result<bool, Refusal> {
    let melts = |dy| {
        let below = world.state([x, y - dy, z])?;
        Ok::<_, Refusal>(has_tag(below.block(), "minecraft:melts_icicle_above"))
    };
    Ok(world.view.water_evaporates()
        || world.view.block_light(x, y, z) > MELTING_LIGHT
        || melts(1)?
        || melts(2)?)
}

/// `randomTick`: an icicle melts where it is warm, else a stalactite may grow.
pub(super) fn random_tick<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    let tip = tip_direction(state).ok_or(Refusal::Unsupported)?;
    let block = state.block();
    let start = starts(world, pos, block, tip)?;
    match block {
        Block::ICICLE if !start && would_melt(world, pos)? => {
            writes.push((pos, left_by(state), UPDATE_ALL));
            return Ok(());
        }
        // The draw of `maybeTransferFluid`, which is not there yet.
        Block::POINTED_DRIPSTONE => {
            random.next_float();
        }
        _ => {}
    }
    if random.next_float() < GROWTH && tip == Direction::Down && start {
        grow(world, pos, block, random, writes)?;
    }
    Ok(())
}

/// The block a stalactite must hang from to grow, its longest column and whether it feeds
/// stalagmites below.
fn kind(block: Block) -> (Block, i32, bool) {
    match block {
        Block::ICICLE => (Block::PACKED_ICE, 4, false),
        Block::SULFUR_SPIKE => (Block::SULFUR, 2, true),
        _ => (Block::DRIPSTONE_BLOCK, 7, true),
    }
}

/// `growStalactiteOrStalagmiteIfPossible`, from the start of a stalactite.
fn grow<V: BlockView>(
    world: &World<V>,
    pos @ [x, y, z]: [i32; 3],
    block: Block,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    let (soil, longest, both) = kind(block);
    let fed = match block {
        // Dripstone asks for a source of water on the block it hangs from.
        Block::POINTED_DRIPSTONE => is_source(world.state([x, y + 2, z])?),
        Block::ICICLE => !would_melt(world, pos)?,
        _ => true,
    };
    if world.state(Direction::Up.from(pos))?.block() != soil || !fed {
        return Ok(());
    }
    let mut at = pos;
    let mut state = world.state(pos)?;
    let mut down = 0;
    while !is_tip(state, false) {
        down += 1;
        at = [x, y - down, z];
        state = world.state(at)?;
        let on = state.block() == block && tip_direction(state) == Some(Direction::Down);
        // `findBlockVertical` looks less far than the longest column.
        if down >= longest || !is_tip(state, false) && !on {
            return Ok(());
        }
    }
    // `isFreeHangingStalactite` and `canTipGrow`.
    let hanging = tip_direction(state) == Some(Direction::Down)
        && state.get(properties::WATERLOGGED) != Some(true);
    if !hanging || !can_grow_on(world, at, block, Direction::Down)? {
        return Ok(());
    }
    // `getNaturalGrowthDirections`: up then down, ice only down.
    let downwards = if both {
        random.next_int_bounded(2) == 1
    } else {
        random.next_int_bounded(1) == 0
    };
    match downwards {
        true => extend(world, at, block, Direction::Down, writes),
        false => stalagmite_under(world, at, block, writes),
    }
}

/// `isSourceOfType(Fluids.WATER)`.
fn is_source(state: BlockState) -> bool {
    state.fluid() == Fluid::WATER && state.fluid_amount() == 8 && !state.fluid_falling()
}

/// `canTipGrow` of a tip at `pos` pointing `tip`: into air, or towards a tip which faces it.
fn can_grow_on<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    block: Block,
    tip: Direction,
) -> Result<bool, Refusal> {
    let front = world.state(tip.from(pos))?;
    Ok(front.fluid() == Fluid::EMPTY && (front.air() || faces(front, block, tip.opposite())))
}

/// `isUnmergedTipWithDirection`.
fn faces(state: BlockState, block: Block, tip: Direction) -> bool {
    is_tip(state, false) && tip_direction(state) == Some(tip) && state.block() == block
}

/// `grow`: one more piece past the tip at `from`, or two tips joined.
fn extend<V: BlockView>(
    world: &World<V>,
    from: [i32; 3],
    block: Block,
    towards: Direction,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    use properties::Thickness;
    let at = towards.from(from);
    let there = world.state(at)?;
    let piece = |at, tip, thickness| -> Result<Write, Refusal> {
        let vertical = match tip {
            Direction::Up => properties::VerticalDirection::Up,
            _ => properties::VerticalDirection::Down,
        };
        let there = world.state(at)?;
        let state = block.default_state();
        let state = with(state, properties::VERTICAL_DIRECTION, vertical)?;
        let state = with(state, properties::THICKNESS, thickness)?;
        let wet = with(state, properties::WATERLOGGED, is_source(there))?;
        Ok((at, wet, UPDATE_ALL))
    };
    if faces(there, block, towards.opposite()) && block != Block::ICICLE {
        let upper = match towards {
            Direction::Down => from,
            _ => at,
        };
        let lower = Direction::Down.from(upper);
        writes.push(piece(upper, Direction::Down, Thickness::TipMerge)?);
        writes.push(piece(lower, Direction::Up, Thickness::TipMerge)?);
    } else if there.air() || there.block() == Block::WATER {
        writes.push(piece(at, towards, Thickness::Tip)?);
    }
    Ok(())
}

/// `growStalagmiteBelow`: the stalagmite or the floor under the tip at `above`.
fn stalagmite_under<V: BlockView>(
    world: &World<V>,
    above: [i32; 3],
    block: Block,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    let [x, y, z] = above;
    for down in 1..=REACH {
        let pos = [x, y - down, z];
        let state = world.state(pos)?;
        if state.fluid() != Fluid::EMPTY {
            break;
        }
        if faces(state, block, Direction::Up) && can_grow_on(world, pos, block, Direction::Up)? {
            return extend(world, pos, block, Direction::Up, writes);
        }
        let floor = Direction::Down.from(pos);
        let wet = has_fluid_tag(world.state(floor)?.fluid(), "minecraft:water");
        if holds(world, pos, block, Direction::Up)? && !wet {
            return extend(world, floor, block, Direction::Up, writes);
        }
        if block == Block::POINTED_DRIPSTONE && !drips_through(state) {
            break;
        }
    }
    Ok(())
}

/// `PointedDripstoneBlock.canDripThrough`: nothing in the middle four pixels of the cell.
fn drips_through(state: BlockState) -> bool {
    let solid = state.occlusion_shape() == [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]];
    let middle = |min: f64, max: f64| min < 10.0 / 16.0 && max > 6.0 / 16.0;
    let blocks = state
        .collision_shape()
        .iter()
        .any(|&[x0, _, z0, x1, _, z1]| middle(x0, x1) && middle(z0, z1));
    state.air() || !solid && state.fluid() == Fluid::EMPTY && !blocks
}
