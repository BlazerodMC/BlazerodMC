//! `simple_block` and `block_column` (`SimpleBlockFeature`, `BlockColumnFeature`): the
//! plants of the ground.

use blazerod_data::{Block, BlockState, Fluid};
use serde_json::Value;

use super::{
    Level, Loader, invalid, offset_by,
    predicate::{Predicate, tag},
    state::StateProvider,
    survival::{Survival, can_attach_to, property},
};
use crate::{
    density::LoadError,
    provider::IntProvider,
    random::{PositionalFactory, RandomSource},
    region::Region,
};

/// The horizontal directions in the order of `Direction.Plane.HORIZONTAL`: the property
/// of a carpet, the step and the face of the neighbour which looks back.
const SIDES: [(&str, [i32; 3], usize); 4] = [
    ("north", [0, 0, -1], 3),
    ("east", [1, 0, 0], 4),
    ("south", [0, 0, 1], 2),
    ("west", [-1, 0, 0], 5),
];
const UP: [i32; 3] = [0, 1, 0];
const DOWN: [i32; 3] = [0, -1, 0];

#[derive(Debug)]
pub struct SimpleBlock {
    provider: StateProvider,
    schedule_tick: bool,
    /// The rule of each block the provider can give, by block ID.
    survival: Vec<(u16, Survival)>,
    water: &'static [u16],
    /// `worldgen_region_random`, which the pale moss carpet draws its top from.
    region_random: PositionalFactory,
}

impl SimpleBlock {
    /// `None` if the provider gives a block whose survival rule is not written.
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Option<Self>, LoadError> {
        let provider = StateProvider::from_json(&json["to_place"], loader)?;
        let schedule_tick = match json.get("schedule_tick") {
            None => false,
            Some(value) => match value.as_bool() {
                Some(value) => value,
                None => return invalid("simple_block: invalid schedule_tick"),
            },
        };
        let mut blocks = Vec::new();
        provider.blocks(&mut blocks);
        blocks.sort_unstable_by_key(|block| block.id());
        blocks.dedup();
        let mut survival = Vec::new();
        for block in blocks {
            let Some(rule) = Survival::of(block)? else {
                return Ok(None);
            };
            survival.push((block.id(), rule));
        }
        Ok(Some(Self {
            provider,
            schedule_tick,
            survival,
            water: tag("minecraft:fluid", "minecraft:water")?,
            region_random: loader.region_random,
        }))
    }

    pub(super) fn cost(&self) -> u64 {
        self.provider.cost().saturating_add(16)
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let Some(state) = self.provider.optional(region, random, origin) else {
            return false;
        };
        let id = state.block().id();
        // A block the provider kept from the world (`rule_based`) is one of no list: its
        // rule is asked for here, and one which is not written refuses it.
        let kept;
        let rule = match self.survival.binary_search_by_key(&id, |rule| rule.0) {
            Ok(i) => Some(&self.survival[i].1),
            Err(_) => {
                kept = Survival::of(state.block()).ok().flatten();
                kept.as_ref()
            }
        };
        if !rule.is_some_and(|rule| rule.survives(region, state, origin)) {
            return false;
        }
        match state.block().class() {
            "DoublePlantBlock" | "TallFlowerBlock" | "TallSeagrassBlock" | "SmallDripleafBlock" => {
                let above = region.block(offset_by(origin, UP));
                if !above.air() && (fluid(state) != fluid(above) || !above.replaceable()) {
                    return false;
                }
                for (half, pos) in [("lower", origin), ("upper", offset_by(origin, UP))] {
                    let mut half_state = state.with_property("half", half).unwrap_or(state);
                    // `copyWaterloggedFrom`, for the halves which may hold water.
                    let water = self.water.contains(&region.block(pos).fluid().id());
                    if let Some(wet) = half_state.with_property("waterlogged", bool_name(water)) {
                        half_state = wet;
                    }
                    region.set_block(pos, half_state, 2);
                }
            }
            "MossyCarpetBlock" => self.carpet(region, origin),
            _ => {
                region.set_block(origin, state, 2);
            }
        }
        if self.schedule_tick {
            let block = region.block(origin).block();
            region.schedule_block_tick(origin, block);
        }
        true
    }

    /// `MossyCarpetBlock.placeAt`: the carpet, then perhaps a topper on its walls.
    fn carpet(&self, region: &mut Region<'_>, pos: [i32; 3]) {
        let carpet = Block::PALE_MOSS_CARPET.default_state();
        let bottom = walls(region, carpet, pos, true);
        region.set_block(pos, bottom, 2);
        let above = offset_by(pos, UP);
        let there = region.block(above);
        let is_carpet = there.block() == carpet.block();
        let free = if is_carpet {
            property(there, "bottom") != "true"
        } else {
            there.replaceable()
        };
        if !free {
            return;
        }
        let topper = carpet.with_property("bottom", "false").unwrap_or(carpet);
        let mut topper = walls(region, topper, above, true);
        let random = region.random(&self.region_random);
        for (side, _, _) in SIDES {
            if property(topper, side) != "none" && !random.next_bool() {
                topper = topper.with_property(side, "none").unwrap_or(topper);
            }
        }
        if SIDES.iter().any(|side| property(topper, side.0) != "none") && topper != there {
            region.set_block(above, topper, 2);
            let bottom = walls(region, bottom, pos, true);
            region.set_block(pos, bottom, 2);
        }
    }
}

/// `getUpdatedState` of a carpet, with the walls its neighbours hold; `create` raises a
/// wall where there was none, which the carpet on the ground always does.
pub(super) fn walls(
    region: &Region<'_>,
    mut state: BlockState,
    pos: [i32; 3],
    create: bool,
) -> BlockState {
    let base = property(state, "bottom") == "true";
    for (side, step, back) in SIDES {
        let neighbour = region.block(offset_by(pos, step));
        let mut wall = match can_attach_to(neighbour, back) {
            false => "none",
            true if create || base => "low",
            true => property(state, side),
        };
        if wall == "low" {
            let above = region.block(offset_by(pos, UP));
            if above.block() == state.block()
                && property(above, side) != "none"
                && property(above, "bottom") != "true"
            {
                wall = "tall";
            }
            if !base {
                let below = region.block(offset_by(pos, DOWN));
                if below.block() == state.block() && property(below, side) == "none" {
                    wall = "none";
                }
            }
        }
        state = state.with_property(side, wall).unwrap_or(state);
    }
    state
}

/// What `getFluidState` compares equal.
fn fluid(state: BlockState) -> (Fluid, u8, bool) {
    (state.fluid(), state.fluid_amount(), state.fluid_falling())
}

fn bool_name(value: bool) -> &'static str {
    if value { "true" } else { "false" }
}

#[derive(Debug)]
pub struct BlockColumn {
    layers: Vec<(IntProvider, StateProvider)>,
    step: [i32; 3],
    allowed: Predicate,
    prioritize_tip: bool,
}

impl BlockColumn {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        let Some(layers) = json["layers"].as_array() else {
            return invalid("block_column: no layers");
        };
        let layers = layers
            .iter()
            .map(|layer| {
                let height = IntProvider::from_json(&layer["height"]);
                let Some(height) = height.filter(|h| h.bounds()[0] >= 0) else {
                    return invalid("block_column: invalid height");
                };
                Ok((
                    height,
                    StateProvider::from_json(&layer["provider"], loader)?,
                ))
            })
            .collect::<Result<_, _>>()?;
        let step = match json["direction"].as_str() {
            Some("down") => DOWN,
            Some("up") => UP,
            Some("north") => SIDES[0].1,
            Some("east") => SIDES[1].1,
            Some("south") => SIDES[2].1,
            Some("west") => SIDES[3].1,
            _ => return invalid("block_column: invalid direction"),
        };
        let Some(prioritize_tip) = json["prioritize_tip"].as_bool() else {
            return invalid("block_column: invalid prioritize_tip");
        };
        Ok(Self {
            layers,
            step,
            allowed: Predicate::from_json(&json["allowed_placement"], loader)?,
            prioritize_tip,
        })
    }

    pub(super) fn cost(&self) -> u64 {
        let test = self.allowed.cost();
        self.layers.iter().fold(1, |sum, (height, provider)| {
            let most = height.most().max(0) as u64;
            let each = test.saturating_add(provider.cost());
            sum.saturating_add(1)
                .saturating_add(most.saturating_mul(each))
        })
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let mut heights: Vec<u64> = self
            .layers
            .iter()
            .map(|(height, _)| height.sample(random).max(0) as u64)
            .collect();
        let total: u64 = heights.iter().sum();
        if total == 0 {
            return false;
        }
        // The first block is at the origin; each one after it must be allowed.
        let mut next = offset_by(origin, self.step);
        for height in 0..total {
            if !self.allowed.test(region, next) {
                truncate(&mut heights, total - height, self.prioritize_tip);
                break;
            }
            next = offset_by(next, self.step);
        }
        let mut pos = origin;
        for (height, (_, provider)) in heights.into_iter().zip(&self.layers) {
            for _ in 0..height {
                let state = provider.state(region, random, pos);
                region.set_block(pos, state, 2);
                pos = offset_by(pos, self.step);
            }
        }
        true
    }
}

/// Takes `excess` blocks off the layers: from the last one back, or from the first one
/// where the tip matters more.
fn truncate(heights: &mut [u64], mut excess: u64, from_first: bool) {
    let mut cut = |height: &mut u64| {
        let taken = excess.min(*height);
        excess -= taken;
        *height -= taken;
    };
    if from_first {
        heights.iter_mut().for_each(&mut cut);
    } else {
        heights.iter_mut().rev().for_each(&mut cut);
    }
}
