//! Copper which weathers (`WeatheringCopper`, `ChangeOverTimeBlock`) and is waxed: which stage
//! a block is at, which block is the next, and how two halves of a double chest agree
//! (`CopperChestBlock`).

use blazerod_data::{Block, BlockState, properties};
use blazerod_worldgen::random::RandomSource;

use crate::collision::BlockView;

/// What the names of the four stages begin with, the newest first.
const STAGES: [&str; 4] = ["", "exposed_", "weathered_", "oxidized_"];
/// `changeOverTime`: the chance that a random tick looks around at all.
const LOOK: f32 = 0.056_888_89;
/// `ChangeOverTimeBlock.SCAN_DISTANCE`, in steps along the axes.
const SCAN: i32 = 4;

pub(crate) fn is_chest(block: Block) -> bool {
    matches!(
        block.class(),
        "CopperChestBlock" | "WeatheringCopperChestBlock"
    )
}

/// `shouldChangedStateKeepBlockEntity`: a copper chest or golem statue keeps what it holds
/// while it stays one.
pub(crate) fn keeps_entity(before: Block, after: Block) -> bool {
    let statue = |block: Block| block.class().ends_with("CopperGolemStatueBlock");
    is_chest(before) && is_chest(after) || statue(before) && statue(after)
}

/// The block one stage further on, if `block` weathers and has one (`NEXT_BY_BLOCK`).
fn next(block: Block) -> Option<Block> {
    let (stage, rest) = parts(block);
    // The only name which changes with the stage: `copper_block`, then `exposed_copper`.
    let rest = if rest == "copper_block" {
        "copper"
    } else {
        rest
    };
    let stage = STAGES.get(stage + 1)?;
    Block::from_name(&format!("minecraft:{stage}{rest}"))
}

/// The stage of the block, and what its name says after the wax and the stage.
fn parts(block: Block) -> (usize, &'static str) {
    let name = block.name().trim_start_matches("minecraft:");
    let name = name.strip_prefix("waxed_").unwrap_or(name);
    let staged = (1..STAGES.len()).find_map(|stage| {
        let rest = name.strip_prefix(STAGES[stage])?;
        Some((stage, rest))
    });
    staged.unwrap_or((0, name))
}

fn is_waxed(block: Block) -> bool {
    block.name().starts_with("minecraft:waxed_")
}

fn chest(waxed: bool, stage: usize) -> Option<Block> {
    let wax = if waxed { "waxed_" } else { "" };
    let stage = STAGES.get(stage)?;
    Block::from_name(&format!("minecraft:{wax}{stage}copper_chest"))
}

/// `HoneycombItem.getWaxed`.
pub(crate) fn waxed(block: Block) -> Option<Block> {
    let takes = is_chest(block) && !is_waxed(block);
    takes.then(|| chest(true, parts(block).0))?
}

/// What an axe makes of the block, and whether it takes wax off rather than scrapes.
pub(crate) fn scraped(block: Block) -> Option<(Block, bool)> {
    if !is_chest(block) {
        return None;
    }
    let stage = parts(block).0;
    if is_waxed(block) {
        Some((chest(false, stage)?, true))
    } else {
        Some((chest(false, stage.checked_sub(1)?)?, false))
    }
}

/// The state of `block` with the properties of `state`.
pub(crate) fn as_block(state: BlockState, block: Block) -> BlockState {
    block.default_state().with_properties_of(state)
}

/// `getLeastOxidizedChestOfConnectedBlocks`: what a half placed as `placed` beside the half
/// `other` is. Wax comes off both unless both have it, and the newer of the two wins.
pub(crate) fn agreed(placed: BlockState, other: BlockState) -> BlockState {
    let (mut own, mut theirs) = (placed.block(), other.block());
    if is_waxed(own) != is_waxed(theirs) {
        own = chest(false, parts(own).0).unwrap_or(own);
        theirs = chest(false, parts(theirs).0).unwrap_or(theirs);
    }
    let newer = if parts(own).0 <= parts(theirs).0 {
        own
    } else {
        theirs
    };
    as_block(placed, newer)
}

/// `changeOverTime` of the copper of `state` at `pos`: the next stage, now and then, the sooner
/// the more of the copper around has got further, and never while some has not got as far.
pub(crate) fn weathered<V: BlockView>(
    view: &V,
    pos @ [x, y, z]: [i32; 3],
    state: BlockState,
    random: &mut dyn RandomSource,
) -> Option<BlockState> {
    if random.next_float() >= LOOK {
        return None;
    }
    let own = parts(state.block()).0;
    let (mut same, mut older) = (0u16, 0u16);
    for dx in -SCAN..=SCAN {
        let left = SCAN - dx.abs();
        for dy in -left..=left {
            let deep = left - dy.abs();
            for dz in -deep..=deep {
                let at = [x + dx, y + dy, z + dz];
                let found = view.block_state(at[0], at[1], at[2]);
                let weathers = |found: &BlockState| found.block().class().starts_with("Weathering");
                let Some(found) = found.filter(weathers).filter(|_| at != pos) else {
                    continue;
                };
                match parts(found.block()).0.cmp(&own) {
                    std::cmp::Ordering::Less => return None,
                    std::cmp::Ordering::Equal => same += 1,
                    std::cmp::Ordering::Greater => older += 1,
                }
            }
        }
    }
    let chance = f32::from(older + 1) / f32::from(older + same + 1);
    let slow = if own == 0 { 0.75 } else { 1.0 };
    if random.next_float() >= chance * chance * slow {
        return None;
    }
    Some(as_block(state, next(state.block())?))
}

/// Whether this part of its block leaves the weathering to the other: the right half of a
/// double chest, the upper half of a door.
pub(crate) fn follows(state: BlockState) -> bool {
    match state.block().class() {
        "WeatheringCopperChestBlock" => {
            state.get(properties::TYPE) == Some(properties::Type::Right)
        }
        "WeatheringCopperDoorBlock" => state.get(properties::HALF) == Some(properties::Half::Upper),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
