//! The pieces a structure is built of (`StructurePiece`), and how they write their blocks
//! in the chunk being decorated.

mod buried_treasure;
pub(super) mod desert_pyramid;
pub mod fortress;
pub(super) mod igloo;
pub(super) mod jungle_temple;
pub(super) mod mineshaft;
pub(super) mod nether_fossil;
pub(super) mod ocean_ruin;
pub(super) mod ruined_portal;
pub(super) mod shipwreck;
pub(super) mod stronghold;
mod swamp_hut;

use blazerod_data::{Block, BlockState, Fluid};

use self::mineshaft::Shaft;

use super::{jigsaw, pool::Pools};
use crate::{
    feature::{Features, Heightmap, Level},
    random::{Random, RandomSource, WorldgenRandom},
    region::{Loot, Region},
    structure::template::Connect,
    terrain::Terrain,
};

/// Width, height and depth of the two pieces which have them.
pub(super) const HUT_SIZE: [i32; 3] = [7, 7, 9];
pub(super) const PYRAMID_SIZE: [i32; 3] = [21, 15, 21];
pub(super) const TEMPLE_SIZE: [i32; 3] = [12, 10, 15];

/// `Block.UPDATE_CLIENTS`, the flags a piece writes with.
const FLAGS: u32 = 2;

/// A box of blocks, both corners within it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundingBox {
    pub min: [i32; 3],
    pub max: [i32; 3],
}

impl BoundingBox {
    #[must_use]
    pub fn contains(&self, pos: [i32; 3]) -> bool {
        (0..3).all(|a| (self.min[a]..=self.max[a]).contains(&pos[a]))
    }

    #[must_use]
    pub fn intersects(&self, other: &Self) -> bool {
        (0..3).all(|a| self.max[a] >= other.min[a] && self.min[a] <= other.max[a])
    }

    /// The smallest box which holds both.
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: std::array::from_fn(|a| self.min[a].min(other.min[a])),
            max: std::array::from_fn(|a| self.max[a].max(other.max[a])),
        }
    }

    /// Whether some column of it is in `chunk`.
    #[must_use]
    pub fn touches_chunk(&self, chunk: [i32; 2]) -> bool {
        let [x, z] = chunk.map(|c| c.wrapping_mul(16));
        self.max[0] >= x
            && self.min[0] <= x.wrapping_add(15)
            && self.max[2] >= z
            && self.min[2] <= z.wrapping_add(15)
    }
}

/// What a chunk being decorated gives the pieces to write it with.
pub(super) struct Placing<'a, 'r> {
    pub region: &'a mut Region<'r>,
    /// What of the chunk a structure may write.
    pub chunk_box: BoundingBox,
    /// The generator of the decoration, seeded for the structure.
    pub random: &'a mut WorldgenRandom,
    pub terrain: &'a Terrain,
    pub seed: i64,
    /// How the blocks of a template join.
    pub connect: &'a Connect,
    /// The pools whose elements jigsaw pieces are made of.
    pub pools: Option<(&'a Pools, &'a Features)>,
    /// `referencePos`: the middle of the first piece, at its floor.
    pub pivot: [i32; 3],
}

impl Placing<'_, '_> {
    /// `level.getRandom()`: the generator of the region, not of the decoration.
    fn level_random(&mut self) -> &mut Random {
        let factory = self.terrain.region_random();
        self.region.random(&factory)
    }
}

/// The horizontal direction a piece faces, in the order of `Direction.Plane.HORIZONTAL`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    North,
    East,
    South,
    West,
}

impl Facing {
    const ALL: [Self; 4] = [Self::North, Self::East, Self::South, Self::West];
    const NAMES: [&'static str; 4] = ["north", "east", "south", "west"];

    /// `Direction.Plane.HORIZONTAL.getRandomDirection`.
    fn random(random: &mut impl RandomSource) -> Self {
        Self::ALL[random.next_int_bounded(4) as usize]
    }

    /// The extents along `x` and `z` of a piece of this width and depth
    /// (`makeBoundingBox`): the width goes along the other axis than the one faced.
    pub(super) fn across(self, [width, depth]: [i32; 2]) -> [i32; 2] {
        match self {
            Self::North | Self::South => [width, depth],
            Self::East | Self::West => [depth, width],
        }
    }

    /// `Direction.get2DDataValue`, which the file of a chunk holds.
    #[must_use]
    pub fn data_2d(self) -> i32 {
        match self {
            Self::South => 0,
            Self::West => 1,
            Self::North => 2,
            Self::East => 3,
        }
    }
}

/// What a piece is, with what it remembers besides its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PieceKind {
    /// `tesh`. Its witch and cat are not made, this server has no mobs: what a file
    /// says of them is kept.
    SwampHut { witch: bool, cat: bool },
    /// `btp`: one block, where the chest is or is to be looked for from.
    BuriedTreasure,
    /// `tedp`, with the chests already made, by `Direction.get2DDataValue`.
    DesertPyramid { chests: [bool; 4] },
    /// `tejp`, with the chests and dispensers already made.
    JungleTemple(jungle_temple::Made),
    /// A part of a mineshaft, `mesa` for the dark wood one of badlands.
    Mineshaft { mesa: bool, part: Shaft },
    /// `nefos`.
    NetherFossil(nether_fossil::Fossil),
    /// `shipwreck`.
    Shipwreck(shipwreck::Wreck),
    /// `orp`.
    OceanRuin(ocean_ruin::Ruin),
    /// `iglu`.
    Igloo(igloo::Igloo),
    /// `rupo`.
    RuinedPortal(ruined_portal::Portal),
    /// `minecraft:jigsaw`: an element of a template pool.
    Jigsaw(Box<jigsaw::Part>),
    /// A part of a stronghold.
    Stronghold(stronghold::Room),
    /// `Ne...`, one part of a nether fortress.
    Fortress(fortress::Part),
}

/// One piece of a structure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub kind: PieceKind,
    pub bounds: BoundingBox,
    /// None for the buried treasure, whose positions are not turned.
    pub facing: Option<Facing>,
    /// `GD`: how far from the first piece.
    pub gen_depth: i32,
    /// `HPos`: the height the ground gave, negative until a chunk of it is placed.
    pub height_position: i32,
}

impl Piece {
    pub(super) fn jigsaw(part: jigsaw::Part, bounds: BoundingBox) -> Self {
        Self {
            kind: PieceKind::Jigsaw(Box::new(part)),
            bounds,
            facing: None,
            gen_depth: 0,
            height_position: -1,
        }
    }

    /// `ScatteredFeaturePiece`: a piece of `size` (width, height, depth) at the corner of
    /// a chunk, facing a direction drawn from `random`, its floor at 64 until placed.
    fn scattered(
        kind: PieceKind,
        [width, height, depth]: [i32; 3],
        [x, z]: [i32; 2],
        random: &mut WorldgenRandom,
    ) -> Self {
        let facing = Facing::random(random);
        let [along_x, along_z] = facing.across([width, depth]);
        let min = [x, 64, z];
        let size = [along_x, height, along_z];
        Self {
            kind,
            bounds: BoundingBox {
                min,
                max: std::array::from_fn(|a| min[a].wrapping_add(size[a] - 1)),
            },
            facing: Some(facing),
            gen_depth: 0,
            height_position: -1,
        }
    }

    /// The piece of a swamp hut which starts in `chunk`.
    #[must_use]
    pub fn swamp_hut(chunk: [i32; 2], random: &mut WorldgenRandom) -> Self {
        let corner = chunk.map(|c| c.wrapping_mul(16));
        let kind = PieceKind::SwampHut {
            witch: false,
            cat: false,
        };
        Self::scattered(kind, HUT_SIZE, corner, random)
    }

    /// The piece of a desert pyramid which starts in `chunk`.
    #[must_use]
    pub fn desert_pyramid(chunk: [i32; 2], random: &mut WorldgenRandom) -> Self {
        let corner = chunk.map(|c| c.wrapping_mul(16));
        let kind = PieceKind::DesertPyramid { chests: [false; 4] };
        Self::scattered(kind, PYRAMID_SIZE, corner, random)
    }

    /// The piece of a jungle temple which starts in `chunk`.
    #[must_use]
    pub fn jungle_temple(chunk: [i32; 2], random: &mut WorldgenRandom) -> Self {
        let corner = chunk.map(|c| c.wrapping_mul(16));
        let kind = PieceKind::JungleTemple(jungle_temple::Made::default());
        Self::scattered(kind, TEMPLE_SIZE, corner, random)
    }

    /// The piece of a buried treasure which starts in `chunk`: one block, high above the
    /// ground it is sunk into when placed.
    #[must_use]
    pub fn buried_treasure(chunk: [i32; 2]) -> Self {
        let [x, z] = chunk.map(|c| c.wrapping_mul(16).wrapping_add(9));
        let pos = [x, 90, z];
        Self {
            kind: PieceKind::BuriedTreasure,
            bounds: BoundingBox { min: pos, max: pos },
            facing: None,
            gen_depth: 0,
            height_position: -1,
        }
    }

    /// `postProcess`: writes what of the piece is within the chunk. What a pyramid wrote
    /// is given to what follows its pieces.
    pub(super) fn place(&mut self, placing: &mut Placing) -> Option<desert_pyramid::Sands> {
        match &mut self.kind {
            PieceKind::Mineshaft { mesa, part } => {
                let (mesa, mut part) = (*mesa, part.clone());
                mineshaft::place(self, mesa, &mut part, placing);
                self.kind = PieceKind::Mineshaft { mesa, part };
                None
            }
            PieceKind::SwampHut { .. } => {
                swamp_hut::place(self, placing.region, placing.chunk_box);
                None
            }
            PieceKind::JungleTemple(made) => {
                let mut made = *made;
                jungle_temple::place(self, &mut made, placing);
                self.kind = PieceKind::JungleTemple(made);
                None
            }
            PieceKind::BuriedTreasure => {
                buried_treasure::place(self, placing);
                None
            }
            PieceKind::Igloo(part) => {
                let part = *part;
                igloo::place(self, part, placing);
                None
            }
            PieceKind::OceanRuin(ruin) => {
                let mut ruin = *ruin;
                ocean_ruin::place(self, &mut ruin, placing);
                self.kind = PieceKind::OceanRuin(ruin);
                None
            }
            PieceKind::RuinedPortal(portal) => {
                let portal = *portal;
                ruined_portal::place(self, &portal, placing);
                None
            }
            PieceKind::NetherFossil(fossil) => {
                let fossil = *fossil;
                nether_fossil::place(self, &fossil, placing);
                None
            }
            PieceKind::Shipwreck(wreck) => {
                let mut wreck = *wreck;
                shipwreck::place(self, &mut wreck, placing);
                self.kind = PieceKind::Shipwreck(wreck);
                None
            }
            PieceKind::DesertPyramid { chests } => {
                let mut chests = *chests;
                let sands = desert_pyramid::place(self, &mut chests, placing);
                self.kind = PieceKind::DesertPyramid { chests };
                sands
            }
            PieceKind::Jigsaw(part) => {
                jigsaw::place(part, placing);
                None
            }
            PieceKind::Fortress(part) => {
                let mut part = *part;
                fortress::place(self, &mut part, placing);
                self.kind = PieceKind::Fortress(part);
                None
            }
            PieceKind::Stronghold(room) => {
                let mut room = *room;
                stronghold::place(self, &mut room, placing);
                self.kind = PieceKind::Stronghold(room);
                None
            }
        }
    }

    /// `updateAverageGroundHeight`: moves the piece to the mean height of the ground under
    /// the columns of it within `chunk_box`, if none did it before. False if it has no
    /// column there.
    fn settle_on_average(&mut self, region: &Region, chunk_box: BoundingBox) -> bool {
        if self.height_position >= 0 {
            return true;
        }
        let BoundingBox { min, max } = self.bounds;
        let columns = (min[2]..=max[2]).flat_map(|z| (min[0]..=max[0]).map(move |x| [x, z]));
        let (total, count) = columns
            .filter(|&[x, z]| chunk_box.contains([x, 64, z]))
            .map(|[x, z]| region.height(Heightmap::MotionBlockingNoLeaves, x, z))
            .fold((0_i32, 0_i32), |(total, count), height| {
                (total + height, count + 1)
            });
        let Some(mean) = total.checked_div(count) else {
            return false;
        };
        self.set_height(mean, 0);
        true
    }

    /// `updateHeightPositionToLowestGroundHeight`: moves the piece to `offset` from the
    /// lowest ground under all of it, if none did it before.
    fn settle_on_lowest(&mut self, region: &Region, offset: i32) {
        if self.height_position >= 0 {
            return;
        }
        let mut lowest = region.max_y() + 1;
        for z in self.bounds.min[2]..=self.bounds.max[2] {
            for x in self.bounds.min[0]..=self.bounds.max[0] {
                lowest = lowest.min(region.height(Heightmap::MotionBlockingNoLeaves, x, z));
            }
        }
        self.set_height(lowest, offset);
    }

    fn set_height(&mut self, height: i32, offset: i32) {
        self.height_position = height;
        let up = height - self.bounds.min[1] + offset;
        self.bounds.min[1] += up;
        self.bounds.max[1] += up;
    }

    /// `getWorldPos`: a position within the piece, `x` along its width and `z` along its
    /// depth, in the world.
    fn world_pos(&self, x: i32, y: i32, z: i32) -> [i32; 3] {
        let BoundingBox { min, max } = self.bounds;
        let Some(facing) = self.facing else {
            return [x, y, z];
        };
        let [world_x, world_z] = match facing {
            Facing::North => [min[0] + x, max[2] - z],
            Facing::South => [min[0] + x, min[2] + z],
            Facing::West => [max[0] - z, min[2] + x],
            Facing::East => [min[0] + z, min[2] + x],
        };
        [world_x, y + min[1], world_z]
    }

    /// A state as written for a piece which faces north, turned the way of this one
    /// (`BlockState.mirror` then `rotate`). Only a horizontal `facing`, the shape of
    /// stairs, the sides of fences and a straight rail turn: the pieces written so far
    /// hold nothing else which does.
    fn turned(&self, state: BlockState) -> BlockState {
        let mirrored = matches!(self.facing, Some(Facing::South | Facing::West));
        let clockwise = matches!(self.facing, Some(Facing::West | Facing::East));
        let value = |state: BlockState, name: &str| {
            let found = state.properties().find(|property| property.0 == name);
            found.map(|property| property.1)
        };
        if state.block() == Block::RAIL {
            let turned = match value(state, "shape") {
                Some("north_south") if clockwise => Some("east_west"),
                Some("east_west") if clockwise => Some("north_south"),
                _ => None,
            };
            let turned = turned.and_then(|shape| state.with_property("shape", shape));
            return turned.unwrap_or(state);
        }
        // The sides of a fence, of bars, of a wire or of a vine go round with the piece.
        let sides = Facing::NAMES.map(|name| value(state, name));
        if let [Some(north), Some(east), Some(south), Some(west)] = sides {
            let mut turned = state;
            for (side, joined) in [north, east, south, west].into_iter().enumerate() {
                let side = if mirrored && side % 2 == 0 {
                    side + 2
                } else {
                    side
                };
                let side = Facing::NAMES[(side + usize::from(clockwise)) % 4];
                turned = turned.with_property(side, joined).unwrap_or(turned);
            }
            return turned;
        }
        let facing = value(state, "facing");
        let facing = facing.and_then(|f| Facing::NAMES.iter().position(|&name| name == f));
        let Some(mut facing) = facing else {
            return state;
        };
        let mut state = state;
        // A mirrored door hangs from its other side.
        if mirrored && let Some(hinge) = value(state, "hinge") {
            let other = if hinge == "left" { "right" } else { "left" };
            state = state.with_property("hinge", other).unwrap_or(state);
        }
        // `LEFT_RIGHT` turns what faces along `z` around, and swaps left with right.
        if mirrored && facing % 2 == 0 {
            facing += 2;
            let shape = match value(state, "shape") {
                Some("outer_left") => Some("outer_right"),
                Some("outer_right") => Some("outer_left"),
                Some("inner_left") => Some("inner_right"),
                Some("inner_right") => Some("inner_left"),
                _ => None,
            };
            if let Some(shape) = shape {
                state = state.with_property("shape", shape).unwrap_or(state);
            }
        }
        if clockwise {
            facing += 1;
        }
        state
            .with_property("facing", Facing::NAMES[facing % 4])
            .unwrap_or(state)
    }

    /// `placeBlock`: nothing outside `chunk_box`.
    fn block(
        &self,
        region: &mut Region,
        chunk_box: BoundingBox,
        state: BlockState,
        [x, y, z]: [i32; 3],
    ) {
        let pos = self.world_pos(x, y, z);
        if !chunk_box.contains(pos) {
            return;
        }
        // `canBeReplaced`: a mineshaft leaves its own wood and chains.
        if let PieceKind::Mineshaft { mesa, .. } = self.kind
            && mineshaft::kept(mesa, region.block(pos).block())
        {
            return;
        }
        let state = self.turned(state);
        region.set_block(pos, state, FLAGS);
        let fluid = region.block(pos).fluid();
        if fluid != Fluid::EMPTY {
            region.schedule_fluid_tick(pos, fluid);
        }
        if checks_shape(state.block()) {
            region.mark_for_post_processing(pos);
        }
    }

    /// `generateBox` of one state, from a corner to the other, both within it.
    fn fill(
        &self,
        region: &mut Region,
        chunk_box: BoundingBox,
        state: BlockState,
        from: [i32; 3],
        to: [i32; 3],
    ) {
        self.shell(region, chunk_box, [state; 2], from, to);
    }

    /// `generateBox`: the first state on the faces of the box, the second within.
    fn shell(
        &self,
        region: &mut Region,
        chunk_box: BoundingBox,
        [edge, inside]: [BlockState; 2],
        [x0, y0, z0]: [i32; 3],
        [x1, y1, z1]: [i32; 3],
    ) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    let face = y == y0 || y == y1 || x == x0 || x == x1 || z == z0 || z == z1;
                    let state = if face { edge } else { inside };
                    self.block(region, chunk_box, state, [x, y, z]);
                }
            }
        }
    }

    /// `createChest`: a chest which faces away from the one wall it has, with the loot
    /// to roll when opened. False outside `chunk_box` and where a chest already is.
    fn chest(
        &self,
        region: &mut Region,
        chunk_box: BoundingBox,
        random: &mut WorldgenRandom,
        [x, y, z]: [i32; 3],
        table: &'static str,
    ) -> bool {
        let pos = self.world_pos(x, y, z);
        self.chest_at(region, chunk_box, random, pos, table)
    }

    /// `createChest` at a position of the world.
    fn chest_at(
        &self,
        region: &mut Region,
        chunk_box: BoundingBox,
        random: &mut WorldgenRandom,
        pos: [i32; 3],
        table: &'static str,
    ) -> bool {
        if !chunk_box.contains(pos) || region.block(pos).block() == Block::CHEST {
            return false;
        }
        let state = reoriented(region, pos);
        region.set_block(pos, state, FLAGS);
        let seed = random.next_long();
        region.set_loot(pos, Loot { table, seed });
        true
    }

    /// `fillColumnDown`: from a position down, through all which a structure replaces,
    /// as the state is written: not turned.
    fn fill_column_down(
        &self,
        region: &mut Region,
        chunk_box: BoundingBox,
        state: BlockState,
        [x, y, z]: [i32; 3],
    ) {
        let [x, mut y, z] = self.world_pos(x, y, z);
        if !chunk_box.contains([x, y, z]) {
            return;
        }
        while replaceable(region.block([x, y, z])) && y > region.min_y() + 1 {
            region.set_block([x, y, z], state, FLAGS);
            y -= 1;
        }
    }
}

/// `StructurePiece.reorient` of a chest of the default state: it turns its back to the
/// one full block beside it, if there is one alone and no chest.
pub(crate) fn reoriented(region: &Region, [x, y, z]: [i32; 3]) -> BlockState {
    let chest = Block::CHEST.default_state();
    let facing = |facing: usize| {
        let name = Facing::NAMES[facing % 4];
        chest.with_property("facing", name).unwrap_or(chest)
    };
    // North, east, south, west, as `Direction.Plane.HORIZONTAL`.
    let beside =
        [[0, -1], [1, 0], [0, 1], [-1, 0]].map(|[dx, dz]| region.block([x + dx, y, z + dz]));
    let solid = beside.map(BlockState::solid_render);
    let mut walls = (0..4).filter(|&side| solid[side]);
    let [wall, second] = [walls.next(), walls.next()];
    // A chest beside keeps the default, unless it comes after a second wall.
    let looked_at = &beside[..=second.unwrap_or(3)];
    if looked_at.iter().any(|state| state.block() == Block::CHEST) {
        return chest;
    }
    if let (Some(wall), None) = (wall, second) {
        return facing(wall + 2);
    }
    // From north, where the default faces, turn while what is ahead is solid: about,
    // then a quarter, then about again.
    let ahead = [2, 1, 2].into_iter().fold(0, |ahead, turn| {
        if solid[ahead % 4] {
            ahead + turn
        } else {
            ahead
        }
    });
    facing(ahead)
}

/// `isReplaceableByStructures`: air, a liquid, or a plant of the water and of caves.
fn replaceable(state: BlockState) -> bool {
    let block = state.block();
    state.air()
        || [
            Block::WATER,
            Block::LAVA,
            Block::BUBBLE_COLUMN,
            Block::GLOW_LICHEN,
            Block::SEAGRASS,
            Block::TALL_SEAGRASS,
        ]
        .contains(&block)
}

/// `StructurePiece.SHAPE_CHECK_BLOCKS`: their shape is made again once the chunk is
/// loaded, from the blocks around.
fn checks_shape(block: Block) -> bool {
    [
        Block::NETHER_BRICK_FENCE,
        Block::TORCH,
        Block::WALL_TORCH,
        Block::OAK_FENCE,
        Block::SPRUCE_FENCE,
        Block::DARK_OAK_FENCE,
        Block::PALE_OAK_FENCE,
        Block::ACACIA_FENCE,
        Block::BIRCH_FENCE,
        Block::JUNGLE_FENCE,
        Block::LADDER,
        Block::IRON_BARS,
    ]
    .contains(&block)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};

    use super::*;
    use crate::{
        random::{LegacyRandom, Random},
        region::ProtoChunk,
    };

    /// The way a chest faces for each of the 81 ways its four neighbours may be air,
    /// stone or a chest, against `StructurePiece.reorient` of vanilla.
    #[test]
    fn a_chest_faces_as_vanillas_does() {
        let cases = include_str!("../../tests/data/structure_pieces.json");
        let cases: serde_json::Value = serde_json::from_str(cases).unwrap();
        let cases = cases["reorient"].as_array().unwrap();
        assert_eq!(cases.len(), 81);
        for (code, expected) in cases.iter().enumerate() {
            let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
                let pos = ChunkPos {
                    x: i as i32 % 3 - 1,
                    z: i as i32 / 3 - 1,
                };
                let air = Block::AIR.default_state().id();
                let sections = (0..24).map(|_| Arc::new(Section::new(air, 1)));
                ProtoChunk::new(Chunk::new(pos, -64, sections.collect()))
            });
            let mut region = Region::new(&mut protos);
            let mut rest = code;
            for [x, z] in [[8, 7], [9, 8], [8, 9], [7, 8]] {
                let block = [Block::AIR, Block::STONE, Block::CHEST][rest % 3];
                region.set_block([x, 100, z], block.default_state(), FLAGS);
                rest /= 3;
            }
            let state = reoriented(&region, [8, 100, 8]);
            assert_eq!(u64::from(state.id()), expected.as_u64().unwrap(), "{code}");
        }
    }

    /// `updateAverageGroundHeight`: only the columns within the box are in the mean.
    #[test]
    fn a_piece_settles_on_the_mean_of_the_columns_within_the_box() {
        let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            let air = Block::AIR.default_state().id();
            let sections = (0..24).map(|_| Arc::new(Section::new(air, 1)));
            ProtoChunk::new(Chunk::new(pos, -64, sections.collect()))
        });
        let mut region = Region::new(&mut protos);
        let random = LegacyRandom::new(1);
        let mut piece = Piece::swamp_hut([0, 0], &mut WorldgenRandom::new(Random::Legacy(random)));
        let BoundingBox { min, max } = piece.bounds;
        let within = BoundingBox {
            min: [min[0], -64, min[2]],
            max: [min[0] + 1, 319, max[2]],
        };
        for z in min[2]..=max[2] {
            for x in min[0]..=max[0] {
                let top = match x - min[0] {
                    0 => 90,
                    1 => 93,
                    _ => 200,
                };
                region.set_block([x, top, z], Block::STONE.default_state(), FLAGS);
            }
        }
        assert!(piece.settle_on_average(&region, within));
        // A height is that of the block above: 91 and 94, whose mean rounds down.
        assert_eq!(piece.bounds.min[1], 92);
    }

    #[test]
    fn loot_goes_with_its_block() {
        let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            let air = Block::AIR.default_state().id();
            let sections = (0..24).map(|_| Arc::new(Section::new(air, 1)));
            ProtoChunk::new(Chunk::new(pos, -64, sections.collect()))
        });
        let mut region = Region::new(&mut protos);
        let pos = [8, 100, 8];
        region.set_block(pos, Block::CHEST.default_state(), FLAGS);
        let loot = Loot {
            table: "test:loot",
            seed: 1,
        };
        region.set_loot(pos, loot);
        region.set_block(pos, Block::SAND.default_state(), FLAGS);
        assert!(protos[4].loot.is_empty());
    }
}
