//! `GrowingPlantBlock`: kelp and the cave, twisting and weeping vines, a head which ages and
//! grows, and the body it leaves behind.

use blazerod_data::{Block, BlockState, properties};
use blazerod_worldgen::random::RandomSource;

use super::context::{Context, FULL, World, has_tag};
use super::family::{full_water, with};
use super::random::Write;
use super::{Direction, Refusal};
use crate::collision::BlockView;
use crate::world_change::UPDATE_ALL;

/// `GrowingPlantHeadBlock.MAX_AGE`.
const MAX_AGE: u8 = 25;

pub(super) struct Strand {
    head: Block,
    body: Block,
    growth: Direction,
    /// `growPerTickProbability`.
    chance: f64,
}

pub(super) fn strand(block: Block) -> Option<Strand> {
    let (head, body, growth, chance) = match block {
        Block::KELP | Block::KELP_PLANT => (Block::KELP, Block::KELP_PLANT, Direction::Up, 0.14),
        Block::TWISTING_VINES | Block::TWISTING_VINES_PLANT => (
            Block::TWISTING_VINES,
            Block::TWISTING_VINES_PLANT,
            Direction::Up,
            0.1,
        ),
        Block::WEEPING_VINES | Block::WEEPING_VINES_PLANT => (
            Block::WEEPING_VINES,
            Block::WEEPING_VINES_PLANT,
            Direction::Down,
            0.1,
        ),
        Block::CAVE_VINES | Block::CAVE_VINES_PLANT => (
            Block::CAVE_VINES,
            Block::CAVE_VINES_PLANT,
            Direction::Down,
            0.1,
        ),
        _ => return None,
    };
    Some(Strand {
        head,
        body,
        growth,
        chance,
    })
}

/// The side from which a block of a strand is held, seen from it.
pub(super) fn holder(block: Block) -> Option<Direction> {
    strand(block).map(|strand| strand.growth.opposite())
}

/// `getStateForPlacement`: a body before more of the strand, else a head, whose age is drawn by
/// the caller ([`placed_age`]). Kelp only goes into full water.
pub(super) fn placement<V: BlockView>(
    context: &Context<V>,
    block: Block,
) -> Result<BlockState, Refusal> {
    let strand = strand(block).ok_or(Refusal::Unsupported)?;
    if strand.head == Block::KELP && !full_water(context.state(context.pos)?) {
        return Err(Refusal::Denied);
    }
    let next = context.state(strand.growth.from(context.pos))?.block();
    Ok(if next == strand.head || next == strand.body {
        strand.body.default_state()
    } else {
        strand.head.default_state()
    })
}

/// `getStateForPlacement(RandomSource)` for a head laid by hand.
pub(crate) fn placed_age(state: BlockState, random: &mut dyn RandomSource) -> BlockState {
    if strand(state.block()).is_none_or(|strand| state.block() != strand.head) {
        return state;
    }
    let age = random.next_int_bounded(i32::from(MAX_AGE)) as u8;
    state.set(properties::AGE, age).unwrap_or(state)
}

/// `GrowingPlantBlock.canSurvive`.
pub(super) fn holds<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
) -> Result<bool, Refusal> {
    let strand = strand(state.block()).ok_or(Refusal::Unsupported)?;
    let at = strand.growth.opposite().from(pos);
    let on = world.state(at)?;
    if strand.head == Block::KELP && has_tag(on.block(), "minecraft:cannot_support_kelp") {
        return Ok(false);
    }
    Ok(on.block() == strand.head
        || on.block() == strand.body
        || world.sturdy(on, at, strand.growth, FULL))
}

/// `updateShape`: a head which is grown past is body, a body with nothing left beyond it is a
/// head. The age of that new head is drawn by the caller ([`aged_head`]).
pub(super) fn shape<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    towards: Direction,
    next: BlockState,
) -> Result<BlockState, Refusal> {
    let strand = strand(state.block()).ok_or(Refusal::Unsupported)?;
    let of_strand = |block: Block| block == strand.head || block == strand.body;
    // The berries stay with the block which changes.
    let keeping = |block: Block| {
        let new = block.default_state();
        match state.get(properties::BERRIES) {
            Some(berries) => with(new, properties::BERRIES, berries),
            None => Ok(new),
        }
    };
    if state.block() == strand.head {
        let held = towards == strand.growth.opposite() && holds(world, pos, state)?;
        let passed = held && of_strand(world.state(strand.growth.from(pos))?.block());
        if passed || towards == strand.growth && of_strand(next.block()) {
            return keeping(strand.body);
        }
    } else if towards == strand.growth && !of_strand(next.block()) {
        return keeping(strand.head);
    }
    Ok(state)
}

/// `canGrowInto`: kelp takes water, a vine takes air.
fn room(strand: &Strand, there: BlockState) -> bool {
    match strand.head {
        Block::KELP => there.block() == Block::WATER,
        _ => there.air(),
    }
}

/// `performBonemeal` of the head and of the body, which looks for its head: kelp grows by one,
/// the nether vines by several. Cave vines have their own, which grows berries. `false` if there
/// is nowhere to grow.
pub(super) fn bonemeal<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<bool, Refusal> {
    let strand = strand(state.block()).ok_or(Refusal::Unsupported)?;
    let (mut tip, mut head) = (pos, state);
    while head.block() == strand.body {
        tip = strand.growth.from(tip);
        head = world.state(tip)?;
    }
    if head.block() != strand.head {
        return Ok(false);
    }
    let free = |at: [i32; 3]| {
        Ok::<_, Refusal>(world.heights.contains(&at[1]) && room(&strand, world.state(at)?))
    };
    let mut at = strand.growth.from(tip);
    if !free(at)? {
        return Ok(false);
    }
    let count = match strand.head {
        Block::KELP => 1,
        // `NetherVines.getBlocksToGrowWhenBonemealed`.
        _ => {
            let (mut chance, mut count) = (1.0, 0);
            while random.next_double() < chance {
                chance *= 0.826;
                count += 1;
            }
            count
        }
    };
    let mut age = head.get(properties::AGE).ok_or(Refusal::Unsupported)?;
    for _ in 0..count {
        if !free(at)? {
            break;
        }
        age = (age + 1).min(MAX_AGE);
        writes.push((at, with(head, properties::AGE, age)?, UPDATE_ALL));
        at = strand.growth.from(at);
    }
    Ok(true)
}

/// `getStateForPlacement(RandomSource)`: a body which has just become a head gets an age.
pub(super) fn aged_head(
    old: BlockState,
    new: BlockState,
    random: &mut dyn RandomSource,
) -> BlockState {
    let became = strand(new.block())
        .is_some_and(|strand| old.block() == strand.body && new.block() == strand.head);
    if !became {
        return new;
    }
    let age = random.next_int_bounded(i32::from(MAX_AGE)) as u8;
    new.set(properties::AGE, age).unwrap_or(new)
}

/// `GrowingPlantHeadBlock.randomTick`.
pub(super) fn grow<V: BlockView>(
    world: &World<V>,
    pos: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
    writes: &mut Vec<Write>,
) -> Result<(), Refusal> {
    let strand = strand(state.block()).ok_or(Refusal::Unsupported)?;
    let age = state.get(properties::AGE).ok_or(Refusal::Unsupported)?;
    if age >= MAX_AGE || random.next_double() >= strand.chance {
        return Ok(());
    }
    let at = strand.growth.from(pos);
    let there = world.state(at)?;
    if !room(&strand, there) || !world.heights.contains(&at[1]) {
        return Ok(());
    }
    let mut grown = with(state, properties::AGE, age + 1)?;
    if strand.head == Block::CAVE_VINES {
        let berries = random.next_float() < 0.11;
        grown = with(grown, properties::BERRIES, berries)?;
    }
    writes.push((at, grown, UPDATE_ALL));
    Ok(())
}
