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
    /// `causes_periodic_geyser_eruptions` and `causes_continuous_geyser_eruptions`.
    periodic_geysers: &'static [u16],
    continuous_geysers: &'static [u16],
}

impl Shapes {
    /// `PotentSulfurBlock.validBlockState`: what it does follows from the water above and
    /// what heats it from below.
    fn potent_sulfur(&self, region: &Region<'_>, state: BlockState, pos: [i32; 3]) -> BlockState {
        let at = |towards: usize| region.block(offset_by(pos, STEPS[towards].1));
        let (above, below) = (at(UP), at(DOWN));
        // No fluid, or a source of one.
        let still =
            below.fluid_amount() == 0 || (below.fluid_amount() == 8 && !below.fluid_falling());
        let new = if !(above.fluid() == Fluid::WATER
            && above.fluid_amount() == 8
            && !above.fluid_falling())
        {
            "dry"
        } else if still && in_block_tag(self.continuous_geysers, below) {
            "continuous"
        } else if still && in_block_tag(self.periodic_geysers, below) {
            if property(state, "potent_sulfur_state") == "erupting" {
                "erupting"
            } else {
                "dormant"
            }
        } else {
            "wet"
        };
        state
            .with_property("potent_sulfur_state", new)
            .unwrap_or(state)
    }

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
            periodic_geysers: block("minecraft:causes_periodic_geyser_eruptions")?,
            continuous_geysers: block("minecraft:causes_continuous_geyser_eruptions")?,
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
            "SpeleothemBlock" => speleothem(region, state, pos, towards),
            "PotentSulfurBlock" => self.potent_sulfur(region, state, pos),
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

/// `SpeleothemBlock.updateShape`: how thick a piece is follows from what is above and
/// below it. One which lost its hold waits for its tick as it was.
fn speleothem(
    region: &mut Region<'_>,
    state: BlockState,
    pos: [i32; 3],
    towards: usize,
) -> BlockState {
    let block = state.block();
    if property(state, "waterlogged") == "true" {
        region.schedule_fluid_tick(pos, Fluid::WATER);
    }
    if towards > UP {
        return state;
    }
    // The tip direction of a speleothem, numbered as `STEPS` is.
    let tip_of = |state: BlockState| match property(state, "vertical_direction") {
        "up" if state.block().survival() == "SpeleothemBlock" => Some(UP),
        "down" if state.block().survival() == "SpeleothemBlock" => Some(DOWN),
        _ => None,
    };
    let Some(tip) = tip_of(state) else {
        return state;
    };
    // A stalactite about to fall is left as it is.
    if tip == DOWN && region.has_block_tick(pos, block) {
        return state;
    }
    let at = |region: &Region<'_>, towards: usize| region.block(offset_by(pos, STEPS[towards].1));
    if towards == tip ^ 1 {
        let behind = at(region, tip ^ 1);
        let holds =
            sturdy(behind, tip, FULL) || behind.block() == block && tip_of(behind) == Some(tip);
        if !holds {
            region.schedule_block_tick(pos, block);
            return state;
        }
    }
    let front = at(region, tip);
    let thickness = if tip_of(front) == Some(tip ^ 1) && front.block() == block {
        let merged = property(state, "thickness") == "tip_merge"
            || property(front, "thickness") == "tip_merge";
        if merged { "tip_merge" } else { "tip" }
    } else if tip_of(front) != Some(tip) {
        "tip"
    } else if matches!(property(front, "thickness"), "tip" | "tip_merge") {
        "frustum"
    } else if tip_of(at(region, tip ^ 1)) == Some(tip) {
        "middle"
    } else {
        "base"
    };
    state.with_property("thickness", thickness).unwrap_or(state)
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};

    use super::*;
    use crate::region::ProtoChunk;

    fn chunks() -> [ProtoChunk; 9] {
        let air = Block::AIR.default_state().id();
        std::array::from_fn(|i| {
            let sections = (0..4).map(|_| Arc::new(Section::new(air, 1)));
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            ProtoChunk::new(Chunk::new(pos, 0, sections.collect()))
        })
    }

    fn state(name: &str, properties: &[(&str, &str)]) -> BlockState {
        let block = Block::from_name(name).unwrap();
        properties
            .iter()
            .fold(block.default_state(), |state, &(name, value)| {
                state.with_property(name, value).unwrap()
            })
    }

    /// What `at` becomes when asked about what is above it.
    fn updated(region: &mut Region<'_>, at: [i32; 3]) -> BlockState {
        let shapes = Shapes::load().unwrap();
        let (held, above) = (region.block(at), region.block(offset_by(at, STEPS[UP].1)));
        shapes.update(region, at, held, UP, above)
    }

    /// The water above and what is below say what potent sulfur does.
    #[test]
    fn potent_sulfur_follows_its_surroundings() {
        let flowing = |name| state(name, &[("level", "1")]);
        let water = state("minecraft:water", &[]);
        let magma = state("minecraft:magma_block", &[]);
        let lava = state("minecraft:lava", &[]);
        let cases = [
            (Block::AIR.default_state(), magma, "dry"),
            (flowing("minecraft:water"), magma, "dry"),
            (water, state("minecraft:stone", &[]), "wet"),
            (water, magma, "dormant"),
            (water, lava, "continuous"),
            (water, flowing("minecraft:lava"), "wet"),
        ];
        for (above, below, expected) in cases {
            let mut chunks = chunks();
            let mut region = Region::new(&mut chunks);
            region.set_block([1, 9, 1], below, 2);
            let held = state("minecraft:potent_sulfur", &[]);
            region.set_block([1, 10, 1], held, 2);
            region.set_block([1, 11, 1], above, 2);
            let new = updated(&mut region, [1, 10, 1]);
            assert_eq!(property(new, "potent_sulfur_state"), expected, "{above:?}");
        }
    }

    /// `CropBlock.canSurvive`: a crop whose neighbour changes its shape stays on farmland
    /// with a light of 8, so none does while chunks are made.
    #[test]
    fn a_crop_stays_only_lit_and_on_farmland() {
        for name in [
            "wheat",
            "carrots",
            "potatoes",
            "beetroots",
            "torchflower_crop",
        ] {
            for (below, light, stays) in [
                ("farmland", None, false),
                ("farmland", Some(8), true),
                ("farmland", Some(7), false),
                ("stone", Some(15), false),
            ] {
                let mut chunks = chunks();
                let lit = move |_| light.unwrap_or(0);
                let mut region = Region::new(&mut chunks);
                if light.is_some() {
                    region.light_with(&lit);
                }
                let below = state(&format!("minecraft:{below}"), &[]);
                region.set_block([1, 9, 1], below, 2);
                region.set_block([1, 10, 1], state(&format!("minecraft:{name}"), &[]), 2);
                let gone = updated(&mut region, [1, 10, 1]).air();
                assert_eq!(!gone, stays, "{name} {below:?} {light:?}");
            }
        }
    }

    /// A piece is as thick as what is above and below it asks; one without its hold
    /// only asks for its tick.
    #[test]
    fn a_speleothem_takes_its_thickness() {
        let piece = |tip: &str, thickness: &str| {
            let properties = [("vertical_direction", tip), ("thickness", thickness)];
            state("minecraft:sulfur_spike", &properties)
        };
        let stone = state("minecraft:stone", &[]);
        let (tip, frustum) = (piece("up", "tip"), piece("up", "frustum"));
        let cases: [(BlockState, &[BlockState], &str); 6] = [
            (stone, &[], "tip"),
            (stone, &[tip], "frustum"),
            (stone, &[frustum, tip], "base"),
            (frustum, &[frustum, tip], "middle"),
            (stone, &[piece("down", "tip")], "tip"),
            (stone, &[piece("down", "tip_merge")], "tip_merge"),
        ];
        for (below, above, expected) in cases {
            let mut chunks = chunks();
            let mut region = Region::new(&mut chunks);
            region.set_block([1, 9, 1], below, 2);
            region.set_block([1, 10, 1], piece("up", "tip"), 2);
            for (y, &next) in (11..).zip(above) {
                region.set_block([1, y, 1], next, 2);
            }
            let new = updated(&mut region, [1, 10, 1]);
            assert_eq!(property(new, "thickness"), expected, "{above:?}");
        }
        let mut chunks = chunks();
        let mut region = Region::new(&mut chunks);
        region.set_block([1, 10, 1], piece("up", "base"), 2);
        let shapes = Shapes::load().unwrap();
        let air = Block::AIR.default_state();
        let new = shapes.update(&mut region, [1, 10, 1], piece("up", "base"), DOWN, air);
        assert_eq!(new, piece("up", "base"));
        // A neighbour beside it says nothing of its thickness.
        let new = shapes.update(&mut region, [1, 10, 1], piece("up", "base"), 2, air);
        assert_eq!(new, piece("up", "base"));
        assert_eq!(chunks[4].block_ticks.len(), 1);
    }
}
