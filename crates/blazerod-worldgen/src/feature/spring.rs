//! `spring_feature` (`SpringFeature`): a source of water or lava in a wall of rock.

use blazerod_data::{Block, BlockState, Fluid};
use serde_json::Value;

use super::{Level, Loader, invalid, offset_by, predicate};
use crate::{density::LoadError, region::Region};

/// West, east, north, south and below: what is counted as rock and as holes.
const AROUND: [[i32; 3]; 5] = [[-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1], [0, -1, 0]];

#[derive(Debug)]
pub struct Spring {
    /// The block of the fluid, and the fluid which is to flow.
    block: BlockState,
    fluid: Fluid,
    requires_block_below: bool,
    rock_count: i64,
    hole_count: i64,
    /// Sorted.
    valid: Vec<u16>,
}

impl Spring {
    pub(super) fn from_json(json: &Value, _: &Loader) -> Result<Self, LoadError> {
        let (block, fluid) = fluid(&json["state"])?;
        let count = |key: &str, or: i64| match json.get(key) {
            None => Ok(or),
            Some(value) => value
                .as_i64()
                .map_or_else(|| invalid(format!("spring_feature: invalid {key}")), Ok),
        };
        let below = match json.get("requires_block_below") {
            None => true,
            Some(Value::Bool(below)) => *below,
            Some(_) => return invalid("spring_feature: invalid requires_block_below"),
        };
        let block_id = |name: &str| Block::from_name(name).map(Block::id);
        let mut valid = predicate::holders(&json["valid_blocks"], "minecraft:block", block_id)?;
        valid.sort_unstable();
        valid.dedup();
        Ok(Self {
            block,
            fluid,
            requires_block_below: below,
            rock_count: count("rock_count", 4)?,
            hole_count: count("hole_count", 1)?,
            valid,
        })
    }

    pub(super) fn place(&self, region: &mut Region<'_>, origin: [i32; 3]) -> bool {
        let at = |offset: [i32; 3]| region.block(offset_by(origin, offset));
        let rock = |state: BlockState| self.valid.binary_search(&state.block().id()).is_ok();
        if !rock(at([0, 1, 0])) || (self.requires_block_below && !rock(at([0, -1, 0]))) {
            return false;
        }
        let here = at([0, 0, 0]);
        if !here.air() && !rock(here) {
            return false;
        }
        let around = AROUND.map(at);
        let rocks = around.iter().filter(|&&state| rock(state)).count();
        let holes = around.iter().filter(|state| state.air()).count();
        if rocks as i64 != self.rock_count || holes as i64 != self.hole_count {
            return false;
        }
        region.set_block(origin, self.block, 2);
        region.schedule_fluid_tick(origin, self.fluid);
        true
    }

    /// The blocks around.
    pub(super) fn cost() -> u64 {
        16
    }
}

/// A fluid state (`FluidState.CODEC`) as its block: `source` and `level`, a full source
/// where they are left out (`FlowingFluid.makeDefaultState`). An empty fluid is refused.
fn fluid(json: &Value) -> Result<(BlockState, Fluid), LoadError> {
    let name = json["id"].as_str().map(super::qualified);
    let (block, fluid) = match name.as_deref() {
        Some("minecraft:water") => (Block::WATER, Fluid::WATER),
        Some("minecraft:lava") => (Block::LAVA, Fluid::LAVA),
        _ => return invalid(format!("spring_feature: invalid state {json}")),
    };
    let property = |name: &str| json["properties"][name].as_str();
    let level = property("level").and_then(|level| level.parse().ok());
    let level: u8 = level.filter(|level| (1..=8).contains(level)).unwrap_or(8);
    // `getLegacyLevel`: 8 is a full fluid which falls.
    let legacy = match property("source") {
        Some("false") if level == 8 => 8,
        Some("false") => 8 - level,
        _ => 0,
    };
    let state = block.default_state();
    let state = state.with_property("level", &legacy.to_string());
    state.map_or_else(
        || invalid("spring_feature: no level of the fluid"),
        |state| Ok((state, fluid)),
    )
}
