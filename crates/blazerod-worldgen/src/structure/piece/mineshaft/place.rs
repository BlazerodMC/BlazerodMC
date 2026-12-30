//! `postProcess` of the four pieces of a mineshaft. Places are within the piece: those
//! of a corridor and of stairs have `x` along their width and `z` along their depth,
//! those of a room and of a crossing, which face no way, are of the world.

use blazerod_data::{Block, BlockState, synced::TAGS};

use super::super::{BoundingBox, FLAGS, Piece, Placing, replaceable};
use super::Shaft;
use crate::{
    feature::{Heightmap, Level, sturdy},
    random::{RandomSource, WorldgenRandom},
    region::{Loot, Region},
};

const LOOT: &str = "minecraft:chests/abandoned_mineshaft";
/// What the spawner of a spider corridor spawns.
const SPIDER: &str = "minecraft:cave_spider";
/// How far down a support looks for ground, and how far up for a ceiling.
const DEEPEST_PILLAR: i32 = 20;
const HIGHEST_CHAIN: i32 = 50;
/// `Direction.values()`: down, up, north, south, west, east.
const AROUND: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];
/// `SupportType`: the whole face, or its middle.
const FULL: usize = 0;
const CENTER: usize = 1;

/// The wood of a mineshaft.
#[derive(Clone, Copy)]
struct Wood {
    log: Block,
    planks: Block,
    fence: Block,
}

fn wood(mesa: bool) -> Wood {
    if mesa {
        Wood {
            log: Block::DARK_OAK_LOG,
            planks: Block::DARK_OAK_PLANKS,
            fence: Block::DARK_OAK_FENCE,
        }
    } else {
        Wood {
            log: Block::OAK_LOG,
            planks: Block::OAK_PLANKS,
            fence: Block::OAK_FENCE,
        }
    }
}

/// Whether a piece leaves a block as it is.
pub(in crate::structure::piece) fn kept(mesa: bool, block: Block) -> bool {
    let wood = wood(mesa);
    [wood.planks, wood.log, wood.fence, Block::IRON_CHAIN].contains(&block)
}

/// `state` with a property, as it is if it has none such.
fn with(block: Block, name: &str, value: &str) -> BlockState {
    let state = block.default_state();
    state.with_property(name, value).unwrap_or(state)
}

/// Whether the block is in a tag.
fn tagged(registry: &str, name: &str, id: u16) -> bool {
    let tags = TAGS.iter().find(|tags| tags.registry == registry);
    let tag = tags.and_then(|tags| tags.tags.iter().find(|tag| tag.0 == name));
    tag.is_some_and(|tag| tag.1.contains(&id))
}

/// `liquid`, a property of these blocks.
fn liquid(state: BlockState) -> bool {
    [Block::WATER, Block::LAVA, Block::BUBBLE_COLUMN].contains(&state.block())
}

/// `Block.canSupportCenter` from below, and nothing which falls.
fn holds_a_chain(state: BlockState) -> bool {
    let falling = [
        "SandBlock",
        "ColoredFallingBlock",
        "ConcretePowderBlock",
        "AnvilBlock",
        "DragonEggBlock",
    ];
    let block = state.block();
    !tagged(
        "minecraft:block",
        "minecraft:unstable_bottom_center",
        block.id(),
    ) && sturdy(state, 0, CENTER)
        && !falling.contains(&block.class())
}

/// `postProcess`: nothing in the deep dark, nor where a liquid touches what of the piece
/// the chunk holds.
pub(in crate::structure::piece) fn place(
    piece: &Piece,
    mesa: bool,
    part: &mut Shaft,
    placing: &mut Placing,
) {
    let mut work = Work {
        piece,
        wood: wood(mesa),
        chunk_box: placing.chunk_box,
        region: placing.region,
        random: placing.random,
    };
    if work.blocked() {
        return;
    }
    match part {
        Shaft::Room { entrances } => work.room(entrances),
        &mut Shaft::Corridor {
            rails,
            spiders,
            ref mut spawner,
            sections,
        } => work.corridor(rails, spiders.then_some(spawner), sections),
        &mut Shaft::Crossing { two_floored, .. } => work.crossing(two_floored),
        Shaft::Stairs => work.stairs(),
    }
}

struct Work<'a, 'r> {
    piece: &'a Piece,
    wood: Wood,
    chunk_box: BoundingBox,
    region: &'a mut Region<'r>,
    random: &'a mut WorldgenRandom,
}

impl Work<'_, '_> {
    /// `isInInvalidLocation`: the piece and a block around it, cut to the chunk.
    fn blocked(&self) -> bool {
        let (piece, chunk) = (self.piece.bounds, self.chunk_box);
        let low: [i32; 3] = std::array::from_fn(|a| (piece.min[a] - 1).max(chunk.min[a]));
        let high: [i32; 3] = std::array::from_fn(|a| (piece.max[a] + 1).min(chunk.max[a]));
        let middle = std::array::from_fn(|a| (low[a] + high[a]) / 2);
        let biome = self.region.biome(middle);
        if tagged(
            "minecraft:worldgen/biome",
            "minecraft:mineshaft_blocking",
            biome,
        ) {
            return true;
        }
        // The six faces of that box.
        (0..3).any(|axis| {
            let [u, v] = [(axis + 1) % 3, (axis + 2) % 3];
            (low[u]..=high[u]).any(|a| {
                (low[v]..=high[v]).any(|b| {
                    [low[axis], high[axis]].into_iter().any(|end| {
                        let mut pos = [0; 3];
                        (pos[axis], pos[u], pos[v]) = (end, a, b);
                        liquid(self.region.block(pos))
                    })
                })
            })
        })
    }

    fn at(&self, [x, y, z]: [i32; 3]) -> [i32; 3] {
        self.piece.world_pos(x, y, z)
    }

    /// `getBlock`: air outside the chunk.
    fn get(&self, local: [i32; 3]) -> BlockState {
        let pos = self.at(local);
        if self.chunk_box.contains(pos) {
            self.region.block(pos)
        } else {
            Block::AIR.default_state()
        }
    }

    /// `isInterior`: the block above is in the chunk, and under the floor the terrain
    /// left.
    fn interior(&self, [x, y, z]: [i32; 3]) -> bool {
        let [x, y, z] = self.at([x, y + 1, z]);
        self.chunk_box.contains([x, y, z]) && y < self.region.height(Heightmap::OceanFloorWg, x, z)
    }

    fn block(&mut self, state: BlockState, local: [i32; 3]) {
        self.piece.block(self.region, self.chunk_box, state, local);
    }

    fn fill(&mut self, state: BlockState, from: [i32; 3], to: [i32; 3]) {
        self.piece
            .fill(self.region, self.chunk_box, state, from, to);
    }

    fn clear(&mut self, from: [i32; 3], to: [i32; 3]) {
        self.fill(Block::CAVE_AIR.default_state(), from, to);
    }

    /// `generateMaybeBox`: a draw for every place of the box.
    fn maybe_fill(
        &mut self,
        chance: f32,
        state: BlockState,
        [x0, y0, z0]: [i32; 3],
        [x1, y1, z1]: [i32; 3],
        inside: bool,
    ) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if self.random.next_float() <= chance && (!inside || self.interior([x, y, z])) {
                        self.block(state, [x, y, z]);
                    }
                }
            }
        }
    }

    fn maybe_block(&mut self, chance: f32, state: BlockState, local: [i32; 3]) {
        if self.random.next_float() < chance {
            self.block(state, local);
        }
    }

    /// Planks where there is no floor to walk on, under the ground.
    fn floor(&mut self, local: [i32; 3]) {
        if !self.interior(local) {
            return;
        }
        let pos = self.at(local);
        if !sturdy(self.region.block(pos), 1, FULL) {
            let planks = self.wood.planks.default_state();
            self.region.set_block(pos, planks, FLAGS);
        }
    }

    /// The room: its floor left, its doorways, then the dome above.
    fn room(&mut self, entrances: &[BoundingBox]) {
        let BoundingBox { min, max } = self.piece.bounds;
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        self.clear([x0, y0 + 1, z0], [x1, (y0 + 3).min(y1), z1]);
        for door in entrances {
            let BoundingBox { min, max } = *door;
            self.clear([min[0], max[1] - 2, min[2]], max);
        }
        self.dome([x0, y0 + 4, z0], max);
    }

    /// `generateUpperHalfSphere`.
    fn dome(&mut self, [x0, y0, z0]: [i32; 3], [x1, y1, z1]: [i32; 3]) {
        let [across_x, across_y, across_z] = [x1 - x0, y1 - y0, z1 - z0].map(|d| (d + 1) as f32);
        let [middle_x, middle_z] = [x0 as f32 + across_x / 2.0, z0 as f32 + across_z / 2.0];
        for y in y0..=y1 {
            let up = (y - y0) as f32 / across_y;
            for x in x0..=x1 {
                let east = (x as f32 - middle_x) / (across_x * 0.5);
                for z in z0..=z1 {
                    let south = (z as f32 - middle_z) / (across_z * 0.5);
                    if east * east + up * up + south * south <= 1.05 {
                        self.block(Block::CAVE_AIR.default_state(), [x, y, z]);
                    }
                }
            }
        }
    }

    /// A corridor: `spawner` for a spider one, whether it has its spawner.
    fn corridor(&mut self, rails: bool, mut spawner: Option<&mut bool>, sections: i32) {
        let end = sections * 5 - 1;
        let air = Block::CAVE_AIR.default_state();
        self.clear([0, 0, 0], [2, 1, end]);
        self.maybe_fill(0.8, air, [0, 2, 0], [2, 2, end], false);
        let web = Block::COBWEB.default_state();
        if spawner.is_some() {
            self.maybe_fill(0.6, web, [0, 0, 0], [2, 1, end], true);
        }
        for section in 0..sections {
            let z = 2 + section * 5;
            self.support(z);
            for (chance, away) in [(0.1, 1), (0.05, 2)] {
                for z in [z - away, z + away] {
                    self.cobweb(chance, [0, 2, z]);
                    self.cobweb(chance, [2, 2, z]);
                }
            }
            for [x, z] in [[2, z - 1], [0, z + 1]] {
                if self.random.next_int_bounded(100) == 0 {
                    self.chest_minecart([x, 0, z]);
                }
            }
            if let Some(placed) = spawner.as_deref_mut().filter(|placed| !**placed) {
                let at = z - 1 + self.random.next_int_bounded(3);
                let pos = self.at([1, 0, at]);
                if self.chunk_box.contains(pos) && self.interior([1, 0, at]) {
                    *placed = true;
                    let state = Block::SPAWNER.default_state();
                    self.region.set_block(pos, state, FLAGS);
                    self.region.set_spawner(pos, SPIDER);
                }
            }
        }
        for x in 0..=2 {
            for z in 0..=end {
                self.floor([x, -1, z]);
            }
        }
        self.pillars(2);
        if sections > 1 {
            self.pillars(end - 2);
        }
        if rails {
            let rail = with(Block::RAIL, "shape", "north_south");
            for z in 0..=end {
                let under = self.get([1, -1, z]);
                if !under.air() && under.solid_render() {
                    let chance = if self.interior([1, 0, z]) { 0.7 } else { 0.9 };
                    self.maybe_block(chance, rail, [1, 0, z]);
                }
            }
        }
    }

    /// `placeSupport`: two posts and a beam, under a ceiling across the whole corridor.
    fn support(&mut self, z: i32) {
        if (0..=2).any(|x| self.get([x, 3, z]).air()) {
            return;
        }
        let Wood { planks, fence, .. } = self.wood;
        let planks = planks.default_state();
        self.fill(with(fence, "west", "true"), [0, 0, z], [0, 1, z]);
        self.fill(with(fence, "east", "true"), [2, 0, z], [2, 1, z]);
        if self.random.next_int_bounded(4) == 0 {
            self.block(planks, [0, 2, z]);
            self.block(planks, [2, 2, z]);
        } else {
            self.fill(planks, [0, 2, z], [2, 2, z]);
            for (facing, z) in [("south", z - 1), ("north", z + 1)] {
                let torch = with(Block::WALL_TORCH, "facing", facing);
                self.maybe_block(0.05, torch, [1, 2, z]);
            }
        }
    }

    /// A cobweb under the ground, between two faces which can hold it.
    fn cobweb(&mut self, chance: f32, local: [i32; 3]) {
        if !self.interior(local) || self.random.next_float() >= chance {
            return;
        }
        let pos = self.at(local);
        let held = AROUND.iter().enumerate().filter(|&(face, offset)| {
            let beside = std::array::from_fn(|a| pos[a] + offset[a]);
            // The face towards the cobweb is the opposite one.
            self.chunk_box.contains(beside) && sturdy(self.region.block(beside), face ^ 1, FULL)
        });
        if held.count() >= 2 {
            self.block(Block::COBWEB.default_state(), local);
        }
    }

    /// `createChest` of a corridor: a rail on the floor, and a minecart with a chest.
    fn chest_minecart(&mut self, local: [i32; 3]) {
        let pos = self.at(local);
        let [x, y, z] = pos;
        if !self.chunk_box.contains(pos)
            || !self.region.block(pos).air()
            || self.region.block([x, y - 1, z]).air()
        {
            return;
        }
        let shape = if self.random.next_bool() {
            "north_south"
        } else {
            "east_west"
        };
        self.block(with(Block::RAIL, "shape", shape), local);
        let loot = Loot {
            table: LOOT,
            seed: self.random.next_long(),
        };
        self.region.add_chest_minecart(pos, loot);
    }

    /// A post under each side of the floor at `z` which is of planks.
    fn pillars(&mut self, z: i32) {
        for x in [0, 2] {
            if self.get([x, -1, z]).block() == self.wood.planks {
                self.pillar(self.at([x, -1, z]));
            }
        }
    }

    /// `fillPillarDownOrChainUp`: logs down to the first ground close enough, or else a
    /// chain up to the first ceiling which holds one, whichever is met first.
    fn pillar(&mut self, [x, y, z]: [i32; 3]) {
        if !self.chunk_box.contains([x, y, z]) {
            return;
        }
        let [mut down, mut up] = [true, true];
        let mut away = 1;
        while down || up {
            if down {
                let below = self.region.block([x, y - away, z]);
                let empty = replaceable(below) && below.block() != Block::LAVA;
                if !empty && sturdy(below, 1, FULL) {
                    let log = self.wood.log.default_state();
                    for y in y - away + 1..y {
                        self.region.set_block([x, y, z], log, FLAGS);
                    }
                    return;
                }
                down = away <= DEEPEST_PILLAR && empty && y - away > self.region.min_y() + 1;
            }
            if up {
                let above = self.region.block([x, y + away, z]);
                let empty = replaceable(above);
                if !empty && holds_a_chain(above) {
                    let fence = self.wood.fence.default_state();
                    self.region.set_block([x, y + 1, z], fence, FLAGS);
                    let chain = Block::IRON_CHAIN.default_state();
                    for y in y + 2..y + away {
                        self.region.set_block([x, y, z], chain, FLAGS);
                    }
                    return;
                }
                up = away <= HIGHEST_CHAIN && empty && y + away < self.region.max_y();
            }
            away += 1;
        }
    }

    /// A crossing: the air of its arms, a post in each corner, then its floor.
    fn crossing(&mut self, two_floored: bool) {
        let BoundingBox { min, max } = self.piece.bounds;
        let [x0, y0, z0] = min;
        let [x1, y1, z1] = max;
        let floors = if two_floored {
            vec![[y0, y0 + 2], [y1 - 2, y1]]
        } else {
            vec![[y0, y1]]
        };
        for [low, high] in floors {
            self.clear([x0 + 1, low, z0], [x1 - 1, high, z1]);
            self.clear([x0, low, z0 + 1], [x1, high, z1 - 1]);
        }
        if two_floored {
            self.clear([x0 + 1, y0 + 3, z0 + 1], [x1 - 1, y0 + 3, z1 - 1]);
        }
        let planks = self.wood.planks.default_state();
        for x in [x0 + 1, x1 - 1] {
            for z in [z0 + 1, z1 - 1] {
                if !self.get([x, y1 + 1, z]).air() {
                    self.fill(planks, [x, y0, z], [x, y1, z]);
                }
            }
        }
        for x in x0..=x1 {
            for z in z0..=z1 {
                self.floor([x, y0 - 1, z]);
            }
        }
    }

    /// Stairs: the two landings and the five steps between, all air.
    fn stairs(&mut self) {
        self.clear([0, 5, 0], [2, 7, 1]);
        self.clear([0, 0, 7], [2, 2, 8]);
        for i in 0..5 {
            self.clear([0, 5 - i - i32::from(i < 4), 2 + i], [2, 7 - i, 2 + i]);
        }
    }
}

#[cfg(test)]
mod tests;
