//! What a block does when its neighbour changes (`updateShape`), for the blocks which
//! can touch a feature as the world is made, and `StructureTemplate.updateShapeAtEdge`,
//! which asks it of every face of what was built. Any other block stays as it is, apart
//! from the tick of the water it holds.

use blazerod_data::{Block, BlockState, Fluid};

use super::{
    offset_by, plant,
    predicate::{in_block_tag, tag},
    survival::{FULL, STEPS, Survival, can_attach_to, property, sturdy},
};
use crate::{density::LoadError, feature::Level, region::Region, structure::template::Connect};

const DOWN: usize = 0;
const UP: usize = 1;

/// Some positions of a box, which is what was built (`DiscreteVoxelShape`).
#[derive(Debug)]
pub(crate) struct Voxels {
    min: [i32; 3],
    size: [usize; 3],
    full: Vec<bool>,
}

impl Voxels {
    /// The smallest box around `positions`, none of them full; none if there is none.
    pub(crate) fn around(positions: impl Iterator<Item = [i32; 3]> + Clone) -> Option<Self> {
        let mut min = positions.clone().next()?;
        let mut max = min;
        for pos in positions {
            min = [0, 1, 2].map(|a| min[a].min(pos[a]));
            max = [0, 1, 2].map(|a| max[a].max(pos[a]));
        }
        let size = [0, 1, 2].map(|a| max[a].abs_diff(min[a]) as usize + 1);
        let full = vec![false; size.iter().product()];
        Some(Self { min, size, full })
    }

    fn index(&self, pos: [i32; 3]) -> Option<usize> {
        let mut index = 0;
        for a in 0..3 {
            let at = usize::try_from(pos[a].checked_sub(self.min[a])?).ok()?;
            if at >= self.size[a] {
                return None;
            }
            index = index * self.size[a] + at;
        }
        Some(index)
    }

    /// Whether `pos` is in the box and not yet full.
    pub(super) fn free(&self, pos: [i32; 3]) -> bool {
        self.index(pos).is_some_and(|i| !self.full[i])
    }

    pub(crate) fn fill(&mut self, pos: [i32; 3]) {
        if let Some(i) = self.index(pos) {
            self.full[i] = true;
        }
    }

    /// The faces between a full position and one which is not, in the order of
    /// `forAllFaces`: along z, then y, then x.
    fn faces(&self, mut face: impl FnMut([i32; 3], usize)) {
        // The axis of the faces, the two which run over it, and its two directions.
        const PASSES: [(usize, usize, usize, [usize; 2]); 3] =
            [(2, 0, 1, [2, 3]), (1, 2, 0, [0, 1]), (0, 1, 2, [4, 5])];
        for (c, a, b, [negative, positive]) in PASSES {
            for i in 0..self.size[a] {
                for j in 0..self.size[b] {
                    let mut last = false;
                    for k in 0..=self.size[c] {
                        let mut pos = self.min;
                        pos[a] += i as i32;
                        pos[b] += j as i32;
                        pos[c] += k as i32;
                        let full = self.index(pos).is_some_and(|i| self.full[i]);
                        if !last && full {
                            face(pos, negative);
                        }
                        if last && !full {
                            pos[c] -= 1;
                            face(pos, positive);
                        }
                        last = full;
                    }
                }
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct Shapes {
    snow: &'static [u16],
    /// `maintains_farmland`.
    farmland_keepers: &'static [u16],
    bubble_water: &'static [u16],
    bubble_down: &'static [u16],
    bubble_up: &'static [u16],
    /// What leaves are one block away from (`prevents_nearby_leaf_decay`).
    logs: &'static [u16],
    /// `supports_cocoa`.
    cocoa: &'static [u16],
}

impl Shapes {
    pub(crate) fn load() -> Result<Self, LoadError> {
        let block = |name| tag("minecraft:block", name);
        Ok(Self {
            snow: block("minecraft:snow")?,
            farmland_keepers: block("minecraft:maintains_farmland")?,
            bubble_water: tag("minecraft:fluid", "minecraft:bubble_column_can_occupy")?,
            bubble_down: block("minecraft:enables_bubble_column_drag_down")?,
            bubble_up: block("minecraft:enables_bubble_column_push_up")?,
            logs: block("minecraft:prevents_nearby_leaf_decay")?,
            cocoa: block("minecraft:supports_cocoa")?,
        })
    }

    /// `getOptionalDistanceAt`: how far from a log a neighbour is counted.
    pub(super) fn leaf_distance(&self, state: BlockState) -> Option<u8> {
        if in_block_tag(self.logs, state) {
            return Some(0);
        }
        // Scaffolding has a distance of its own, which is not that of leaves.
        if state.block() == Block::SCAFFOLDING {
            return None;
        }
        property(state, "distance").parse().ok()
    }

    /// Updates both sides of every face of what is full (`updateShapeAtEdge`).
    pub(crate) fn at_edge(&self, region: &mut Region<'_>, voxels: &Voxels, connect: &Connect) {
        voxels.faces(|pos, towards| {
            let next = offset_by(pos, STEPS[towards].1);
            region.record_edge(next, towards ^ 1);
            let (state, neighbour) = (region.block(pos), region.block(next));
            let new = self.updated(region, pos, state, towards, neighbour, connect);
            if new != state {
                region.set_block(pos, new, 2);
            }
            // The opposite of a direction is the other of its pair.
            let new_neighbour = self.updated(region, next, neighbour, towards ^ 1, new, connect);
            if new_neighbour != neighbour {
                region.set_block(next, new_neighbour, 2);
            }
        });
    }

    /// What `update` says, then the connections `connect` knows.
    pub(crate) fn updated(
        &self,
        region: &mut Region<'_>,
        pos: [i32; 3],
        state: BlockState,
        towards: usize,
        neighbour: BlockState,
        connect: &Connect,
    ) -> BlockState {
        let state = self.update(region, pos, state, towards, neighbour);
        connect(region, pos, state, towards, neighbour)
    }

    /// The state `state` at `pos` takes, its neighbour towards `towards` being
    /// `neighbour`, with the ticks it asks for.
    fn update(
        &self,
        region: &mut Region<'_>,
        pos: [i32; 3],
        state: BlockState,
        towards: usize,
        neighbour: BlockState,
    ) -> BlockState {
        let block = state.block();
        let air = Block::AIR.default_state();
        let survives = |region: &Region<'_>| match Survival::of(block) {
            Ok(Some(rule)) => rule.survives(region, state, pos),
            // A block without a rule is left alone.
            _ => true,
        };
        let tick_water = |region: &mut Region<'_>| region.schedule_fluid_tick(pos, Fluid::WATER);
        match block.shape_update() {
            "LiquidBlock" => {
                let source = |s: BlockState| s.fluid_amount() == 8 && !s.fluid_falling();
                if source(state) || source(neighbour) {
                    region.schedule_fluid_tick(pos, state.fluid());
                }
                if towards == DOWN
                    && source(state)
                    && self.bubble_water.contains(&state.fluid().id())
                    && (in_block_tag(self.bubble_down, neighbour)
                        || in_block_tag(self.bubble_up, neighbour))
                {
                    region.schedule_block_tick(pos, block);
                }
                state
            }
            "DoublePlantBlock" | "SmallDripleafBlock" => {
                let lower = property(state, "half") == "lower";
                let other_half = neighbour.block() == block
                    && property(neighbour, "half") != property(state, "half");
                let alone = towards <= UP && lower == (towards == UP) && !other_half;
                // A small dripleaf asks for its tick before anything else.
                if property(state, "waterlogged") == "true" {
                    tick_water(region);
                }
                // The rest is a plant's: it goes once its support does not hold it.
                if alone || !survives(region) {
                    return air;
                }
                state
            }
            "VegetationBlock" | "CarpetBlock" | "SnowLayerBlock" | "SeaPickleBlock" => {
                if !survives(region) {
                    return air;
                }
                if property(state, "waterlogged") == "true" {
                    tick_water(region);
                }
                state
            }
            // A hanging one goes without its leaves; it ticks its water first.
            "MangrovePropaguleBlock" => {
                if property(state, "waterlogged") == "true" {
                    tick_water(region);
                }
                if !survives(region) {
                    return air;
                }
                state
            }
            "SeagrassBlock" => {
                if !survives(region) {
                    return air;
                }
                tick_water(region);
                state
            }
            "SnowyBlock" if towards == UP => {
                let snowy = if in_block_tag(self.snow, neighbour) {
                    "true"
                } else {
                    "false"
                };
                state.with_property("snowy", snowy).unwrap_or(state)
            }
            "VineBlock" if towards != DOWN => vine(region, state, pos),
            // A lichen or a vein loses the face whose support is gone, and goes with
            // its last one.
            "MultifaceBlock" => {
                if property(state, "waterlogged") == "true" {
                    tick_water(region);
                }
                let has =
                    |s: BlockState| STEPS.iter().any(|&(side, _)| property(s, side) == "true");
                let side = STEPS[towards].0;
                let mut state = state;
                if property(state, side) == "true" && !can_attach_to(neighbour, towards ^ 1) {
                    state = state.with_property(side, "false").unwrap_or(state);
                }
                if has(state) { state } else { air }
            }
            "MossyCarpetBlock" => {
                if !survives(region) {
                    return air;
                }
                let new = plant::walls(region, state, pos, false);
                let sides = ["north", "east", "south", "west"];
                let held = property(new, "bottom") == "true"
                    || sides.iter().any(|side| property(new, side) != "none");
                if held { new } else { air }
            }
            // A string of moss which lost its support goes at its tick.
            "HangingMossBlock" => {
                let at = |towards: usize| region.block(offset_by(pos, STEPS[towards].1));
                let (above, below) = (at(UP), at(DOWN));
                if above.block() != block && !can_attach_to(above, DOWN) {
                    region.schedule_block_tick(pos, block);
                }
                let tip = if below.block() == block {
                    "false"
                } else {
                    "true"
                };
                state.with_property("tip", tip).unwrap_or(state)
            }
            "CreakingHeartBlock" => {
                region.schedule_block_tick(pos, block);
                state
            }
            // `FarmlandBlock.canSurvive`: nothing solid on it.
            "FarmlandBlock" if towards == UP => {
                if neighbour.legacy_solid() && !in_block_tag(self.farmland_keepers, neighbour) {
                    region.schedule_block_tick(pos, block);
                }
                state
            }
            "ScaffoldingBlock" => {
                if property(state, "waterlogged") == "true" {
                    tick_water(region);
                }
                region.schedule_block_tick(pos, block);
                state
            }
            // A block to brush falls as sand does.
            "FallingBlock" | "BrushableBlock" => {
                region.schedule_block_tick(pos, block);
                state
            }
            "CactusBlock" | "SugarCaneBlock" => {
                if !survives(region) {
                    region.schedule_block_tick(pos, block);
                }
                state
            }
            // A pod goes with the log it hangs on.
            "CocoaBlock"
                if property(state, "facing") == STEPS[towards].0
                    && !in_block_tag(self.cocoa, neighbour) =>
            {
                air
            }
            // It goes once the block behind it has no face to hold it.
            "ShelfMushroomBlock"
                if property(state, "facing") == STEPS[towards ^ 1].0
                    && !sturdy(neighbour, towards ^ 1, FULL) =>
            {
                air
            }
            "HangingRootsBlock" | "SporeBlossomBlock" if towards == UP && !survives(region) => air,
            name => {
                if property(state, "waterlogged") == "true" {
                    tick_water(region);
                }
                if name == "LeavesBlock" {
                    let distance = self.leaf_distance(neighbour).unwrap_or(7) + 1;
                    if property(state, "distance").parse() != Ok(distance) {
                        region.schedule_block_tick(pos, block);
                    }
                }
                state
            }
        }
    }
}

/// `VineBlock.getUpdatedState`: the faces which still hang on something.
fn vine(region: &Region<'_>, mut state: BlockState, pos: [i32; 3]) -> BlockState {
    // `MultifaceBlock.canAttachTo`, from the face of the neighbour which looks back.
    let holds = |towards: usize| {
        let next = region.block(offset_by(pos, STEPS[towards].1));
        can_attach_to(next, towards ^ 1)
    };
    let above = region.block(offset_by(pos, STEPS[UP].1));
    let mut held = false;
    // Vanilla asks the block above for a full top face, not the face the vine touches
    // (`getUpdatedState` gives `isAcceptableNeighbour` the direction down).
    if property(state, "up") == "true" {
        held |= can_attach_to(above, UP);
        let up = if held { "true" } else { "false" };
        state = state.with_property("up", up).unwrap_or(state);
    }
    for (towards, &(side, _)) in STEPS.iter().enumerate().skip(2) {
        if property(state, side) != "true" {
            continue;
        }
        if holds(towards) || above.block() == state.block() && property(above, side) == "true" {
            held = true;
        } else {
            state = state.with_property(side, "false").unwrap_or(state);
        }
    }
    if held {
        state
    } else {
        Block::AIR.default_state()
    }
}
