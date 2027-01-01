//! `postProcess` of the pieces of a stronghold. Places are within the piece, `x` along
//! its width and `z` along its depth.

use blazerod_data::{Block, BlockState};

use super::{
    super::{BoundingBox, FLAGS, Piece, Placing},
    Door, Room,
};
use crate::{
    feature::Level,
    random::{RandomSource, WorldgenRandom},
    region::Region,
};

const CORRIDOR_LOOT: &str = "minecraft:chests/stronghold_corridor";
const CROSSING_LOOT: &str = "minecraft:chests/stronghold_crossing";
const LIBRARY_LOOT: &str = "minecraft:chests/stronghold_library";
const SILVERFISH: &str = "minecraft:silverfish";

/// The frames of the portal, in the order their eyes are drawn: the way they face and
/// their places, three to a side.
const FRAMES: [(&str, [[i32; 2]; 3]); 4] = [
    ("north", [[4, 8], [5, 8], [6, 8]]),
    ("south", [[4, 12], [5, 12], [6, 12]]),
    ("east", [[3, 9], [3, 10], [3, 11]]),
    ("west", [[7, 9], [7, 10], [7, 11]]),
];

/// The steps of the winding stairs: stone bricks, then the slabs.
const BRICKS: [[i32; 3]; 11] = [
    [2, 6, 1],
    [1, 5, 1],
    [1, 5, 2],
    [1, 4, 3],
    [2, 4, 3],
    [3, 3, 3],
    [3, 3, 2],
    [3, 2, 1],
    [2, 2, 1],
    [1, 1, 1],
    [1, 1, 2],
];

pub(in crate::structure::piece) fn place(piece: &Piece, room: &mut Room, placing: &mut Placing) {
    let mut work = Work {
        piece,
        chunk_box: placing.chunk_box,
        region: placing.region,
        random: placing.random,
    };
    match room {
        Room::Stairs { door, .. } => work.stairs(*door),
        &mut Room::Straight { door, left, right } => work.straight(door, left, right),
        Room::PrisonHall { door } => work.prison(*door),
        Room::LeftTurn { door } => work.turn(*door, true),
        Room::RightTurn { door } => work.turn(*door, false),
        &mut Room::Crossing { door, kind } => work.crossing(door, kind),
        Room::StraightStairs { door } => work.straight_stairs(*door),
        &mut Room::FiveCrossing {
            door,
            left_low,
            left_high,
            right_low,
            right_high,
        } => work.five_crossing(door, [left_low, left_high, right_low, right_high]),
        &mut Room::ChestCorridor {
            door,
            ref mut chest,
        } => work.chest_corridor(door, chest),
        &mut Room::Library { door, tall } => work.library(door, tall),
        Room::PortalRoom { spawner } => work.portal_room(spawner),
        &mut Room::Filler { steps } => work.filler(steps),
    }
}

struct Work<'a, 'r> {
    piece: &'a Piece,
    chunk_box: BoundingBox,
    region: &'a mut Region<'r>,
    random: &'a mut WorldgenRandom,
}

fn state(block: Block) -> BlockState {
    block.default_state()
}

fn with(state: BlockState, name: &str, value: &str) -> BlockState {
    state.with_property(name, value).unwrap_or(state)
}

fn facing(block: Block, way: &str) -> BlockState {
    with(state(block), "facing", way)
}

/// A fence or bars joined to the sides of `ways`, by their first letters.
fn joined(block: Block, ways: &str) -> BlockState {
    let sides = [("n", "north"), ("e", "east"), ("s", "south"), ("w", "west")];
    let mut joined = state(block);
    for (letter, side) in sides {
        if ways.contains(letter) {
            joined = with(joined, side, "true");
        }
    }
    joined
}

impl Work<'_, '_> {
    fn set(&mut self, state: BlockState, local: [i32; 3]) {
        self.piece.block(self.region, self.chunk_box, state, local);
    }

    /// `generateBox` of one state.
    fn fill(&mut self, state: BlockState, from: [i32; 3], to: [i32; 3]) {
        self.piece
            .fill(self.region, self.chunk_box, state, from, to);
    }

    fn block_box(&mut self, block: Block, from: [i32; 3], to: [i32; 3]) {
        self.fill(state(block), from, to);
    }

    fn hollow(&mut self, from: [i32; 3], to: [i32; 3]) {
        self.block_box(Block::CAVE_AIR, from, to);
    }

    /// `generateBox` with the stones of a stronghold (`SmoothStoneSelector`): old stone
    /// bricks on its faces, air within. With `only_solid`, what is air already is left,
    /// and draws nothing.
    fn walls(&mut self, [x0, y0, z0]: [i32; 3], [x1, y1, z1]: [i32; 3], only_solid: bool) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    if only_solid {
                        let pos = self.piece.world_pos(x, y, z);
                        // What the chunk does not hold reads as air.
                        if !self.chunk_box.contains(pos) || self.region.block(pos).air() {
                            continue;
                        }
                    }
                    let face = y == y0 || y == y1 || x == x0 || x == x1 || z == z0 || z == z1;
                    let block = if !face {
                        Block::CAVE_AIR
                    } else {
                        match self.random.next_float() {
                            drawn if drawn < 0.2 => Block::CRACKED_STONE_BRICKS,
                            drawn if drawn < 0.5 => Block::MOSSY_STONE_BRICKS,
                            drawn if drawn < 0.55 => Block::INFESTED_STONE_BRICKS,
                            _ => Block::STONE_BRICKS,
                        }
                    };
                    self.set(state(block), [x, y, z]);
                }
            }
        }
    }

    /// The shell of a piece from its corner, which leaves the air there is.
    fn shell_of(&mut self, to: [i32; 3]) {
        self.walls([0; 3], to, true);
    }

    fn stones(&mut self, from: [i32; 3], to: [i32; 3]) {
        self.walls(from, to, false);
    }

    fn chest(&mut self, local: [i32; 3], table: &'static str) {
        self.piece
            .chest(self.region, self.chunk_box, self.random, local, table);
    }

    /// `generateSmallDoor`: the way in or out at `[x, y, z]`, three wide and high.
    fn door(&mut self, door: Door, [x, y, z]: [i32; 3]) {
        let door_block = match door {
            Door::Opening => return self.hollow([x, y, z], [x + 2, y + 2, z]),
            Door::Grates => {
                self.hollow([x + 1, y, z], [x + 1, y + 1, z]);
                let bars = [
                    ([0, 0], "w"),
                    ([0, 1], "w"),
                    ([0, 2], "ew"),
                    ([1, 2], "ew"),
                    ([2, 2], "ew"),
                    ([2, 1], "e"),
                    ([2, 0], "e"),
                ];
                for ([dx, dy], ways) in bars {
                    self.set(joined(Block::IRON_BARS, ways), [x + dx, y + dy, z]);
                }
                return;
            }
            Door::Wood => Block::OAK_DOOR,
            Door::Iron => Block::IRON_DOOR,
        };
        for [dx, dy] in [[0, 0], [0, 1], [0, 2], [1, 2], [2, 2], [2, 1], [2, 0]] {
            self.set(state(Block::STONE_BRICKS), [x + dx, y + dy, z]);
        }
        self.set(state(door_block), [x + 1, y, z]);
        self.set(with(state(door_block), "half", "upper"), [x + 1, y + 1, z]);
        if door == Door::Iron {
            let button = Block::STONE_BUTTON;
            self.set(facing(button, "north"), [x + 2, y + 1, z + 1]);
            self.set(facing(button, "south"), [x + 2, y + 1, z - 1]);
        }
    }

    fn filler(&mut self, steps: i32) {
        for z in 0..steps {
            for x in 0..=4 {
                self.set(state(Block::STONE_BRICKS), [x, 0, z]);
            }
            for y in 1..=3 {
                self.set(state(Block::STONE_BRICKS), [0, y, z]);
                for x in 1..=3 {
                    self.set(state(Block::CAVE_AIR), [x, y, z]);
                }
                self.set(state(Block::STONE_BRICKS), [4, y, z]);
            }
            for x in 0..=4 {
                self.set(state(Block::STONE_BRICKS), [x, 4, z]);
            }
        }
    }

    fn chest_corridor(&mut self, door: Door, chest: &mut bool) {
        self.shell_of([4, 4, 6]);
        self.door(door, [1, 1, 0]);
        self.door(Door::Opening, [1, 1, 6]);
        self.block_box(Block::STONE_BRICKS, [3, 1, 2], [3, 1, 4]);
        let slab = state(Block::STONE_BRICK_SLAB);
        for local in [[3, 1, 1], [3, 1, 5], [3, 2, 2], [3, 2, 4]] {
            self.set(slab, local);
        }
        for z in 2..=4 {
            self.set(slab, [2, 1, z]);
        }
        if !*chest && self.chunk_box.contains(self.piece.world_pos(3, 2, 3)) {
            *chest = true;
            self.chest([3, 2, 3], CORRIDOR_LOOT);
        }
    }

    fn five_crossing(
        &mut self,
        door: Door,
        [left_low, left_high, right_low, right_high]: [bool; 4],
    ) {
        self.shell_of([9, 8, 10]);
        self.door(door, [4, 3, 0]);
        let ways = [
            (left_low, [0, 3, 1], [0, 5, 3]),
            (right_low, [9, 3, 1], [9, 5, 3]),
            (left_high, [0, 5, 7], [0, 7, 9]),
            (right_high, [9, 5, 7], [9, 7, 9]),
        ];
        for (open, from, to) in ways {
            if open {
                self.hollow(from, to);
            }
        }
        self.hollow([5, 1, 10], [7, 3, 10]);
        self.stones([1, 2, 1], [8, 2, 6]);
        self.stones([4, 1, 5], [4, 4, 9]);
        self.stones([8, 1, 5], [8, 4, 9]);
        self.stones([1, 4, 7], [3, 4, 9]);
        self.stones([1, 3, 5], [3, 3, 6]);
        let slab = Block::SMOOTH_STONE_SLAB;
        self.block_box(slab, [1, 3, 4], [3, 3, 4]);
        self.block_box(slab, [1, 4, 6], [3, 4, 6]);
        self.stones([5, 1, 7], [7, 1, 8]);
        self.block_box(slab, [5, 1, 9], [7, 1, 9]);
        self.block_box(slab, [5, 2, 7], [7, 2, 7]);
        self.block_box(slab, [4, 5, 7], [4, 5, 9]);
        self.block_box(slab, [8, 5, 7], [8, 5, 9]);
        self.fill(with(state(slab), "type", "double"), [5, 5, 7], [7, 5, 9]);
        self.set(facing(Block::WALL_TORCH, "south"), [6, 5, 6]);
    }

    fn turn(&mut self, door: Door, left: bool) {
        self.shell_of([4, 4, 4]);
        self.door(door, [1, 1, 0]);
        // A turn facing south or west goes to the other side.
        let low_end = matches!(
            self.piece.facing,
            Some(super::Facing::North | super::Facing::East)
        );
        let x = if left == low_end { 0 } else { 4 };
        self.hollow([x, 1, 1], [x, 3, 3]);
    }

    fn library(&mut self, door: Door, tall: bool) {
        let height = if tall { 11 } else { 6 };
        self.shell_of([13, height - 1, 14]);
        self.door(door, [4, 1, 0]);
        for y in 1..=4 {
            for x in 2..=11 {
                for z in 1..=13 {
                    if self.random.next_float() <= 0.07 {
                        self.set(state(Block::COBWEB), [x, y, z]);
                    }
                }
            }
        }
        for z in 1..=13 {
            let column = if (z - 1) % 4 == 0 {
                Block::OAK_PLANKS
            } else {
                Block::BOOKSHELF
            };
            for x in [1, 12] {
                self.block_box(column, [x, 1, z], [x, 4, z]);
            }
            if (z - 1) % 4 == 0 {
                self.set(facing(Block::WALL_TORCH, "east"), [2, 3, z]);
                self.set(facing(Block::WALL_TORCH, "west"), [11, 3, z]);
            }
            if tall {
                for x in [1, 12] {
                    self.block_box(column, [x, 6, z], [x, 9, z]);
                }
            }
        }
        for z in (3..12).step_by(2) {
            for x in [3, 6, 9] {
                self.block_box(Block::BOOKSHELF, [x, 1, z], [x + 1, 3, z]);
            }
        }
        if tall {
            self.gallery();
        }
        self.chest([3, 3, 5], LIBRARY_LOOT);
        if tall {
            self.set(state(Block::CAVE_AIR), [12, 9, 1]);
            self.chest([12, 8, 1], LIBRARY_LOOT);
        }
    }

    /// The upper floor of a tall library, its rail, its ladder and its chandelier.
    fn gallery(&mut self) {
        let planks = Block::OAK_PLANKS;
        self.block_box(planks, [1, 5, 1], [3, 5, 13]);
        self.block_box(planks, [10, 5, 1], [12, 5, 13]);
        self.block_box(planks, [4, 5, 1], [9, 5, 2]);
        self.block_box(planks, [4, 5, 12], [9, 5, 13]);
        for local in [[9, 5, 11], [8, 5, 11], [9, 5, 10]] {
            self.set(state(planks), local);
        }
        let fence = |ways| joined(Block::OAK_FENCE, ways);
        self.fill(fence("ns"), [3, 6, 3], [3, 6, 11]);
        self.fill(fence("ns"), [10, 6, 3], [10, 6, 9]);
        self.fill(fence("ew"), [4, 6, 2], [9, 6, 2]);
        self.fill(fence("ew"), [4, 6, 12], [7, 6, 12]);
        self.set(fence("ne"), [3, 6, 2]);
        self.set(fence("se"), [3, 6, 12]);
        self.set(fence("nw"), [10, 6, 2]);
        for i in 0..=2 {
            self.set(fence("sw"), [8 + i, 6, 12 - i]);
            if i != 2 {
                self.set(fence("ne"), [8 + i, 6, 11 - i]);
            }
        }
        for y in 1..=7 {
            self.set(facing(Block::LADDER, "south"), [10, y, 13]);
        }
        let hung = [
            ([6, 9, 7], "e"),
            ([7, 9, 7], "w"),
            ([6, 8, 7], "e"),
            ([7, 8, 7], "w"),
            ([6, 7, 7], "nsew"),
            ([7, 7, 7], "nsew"),
            ([5, 7, 7], "e"),
            ([8, 7, 7], "w"),
            ([6, 7, 6], "ne"),
            ([6, 7, 8], "se"),
            ([7, 7, 6], "nw"),
            ([7, 7, 8], "sw"),
        ];
        for (local, ways) in hung {
            self.set(fence(ways), local);
        }
        let torches = [
            [5, 8, 7],
            [8, 8, 7],
            [6, 8, 6],
            [6, 8, 8],
            [7, 8, 6],
            [7, 8, 8],
        ];
        for local in torches {
            self.set(state(Block::TORCH), local);
        }
    }

    fn portal_room(&mut self, spawner: &mut bool) {
        self.walls([0; 3], [10, 7, 15], false);
        self.door(Door::Grates, [4, 1, 0]);
        self.stones([1, 6, 1], [1, 6, 14]);
        self.stones([9, 6, 1], [9, 6, 14]);
        self.stones([2, 6, 1], [8, 6, 2]);
        self.stones([2, 6, 14], [8, 6, 14]);
        self.stones([1, 1, 1], [2, 1, 4]);
        self.stones([8, 1, 1], [9, 1, 4]);
        self.block_box(Block::LAVA, [1, 1, 1], [1, 1, 3]);
        self.block_box(Block::LAVA, [9, 1, 1], [9, 1, 3]);
        self.stones([3, 1, 8], [7, 1, 12]);
        self.block_box(Block::LAVA, [4, 1, 9], [6, 1, 11]);
        for z in (3..14).step_by(2) {
            self.fill(joined(Block::IRON_BARS, "ns"), [0, 3, z], [0, 4, z]);
            self.fill(joined(Block::IRON_BARS, "ns"), [10, 3, z], [10, 4, z]);
        }
        for x in (2..9).step_by(2) {
            self.fill(joined(Block::IRON_BARS, "ew"), [x, 3, 15], [x, 4, 15]);
        }
        self.stones([4, 1, 5], [6, 1, 7]);
        self.stones([4, 2, 6], [6, 2, 7]);
        self.stones([4, 3, 7], [6, 3, 7]);
        let step = facing(Block::STONE_BRICK_STAIRS, "north");
        for x in 4..=6 {
            for [y, z] in [[1, 4], [2, 5], [3, 6]] {
                self.set(step, [x, y, z]);
            }
        }
        // Drawn all twelve first, for every chunk the room is in.
        let eyes: [bool; 12] = std::array::from_fn(|_| self.random.next_float() > 0.9);
        self.frames(eyes);
        let pos = self.piece.world_pos(5, 3, 6);
        if !*spawner && self.chunk_box.contains(pos) {
            *spawner = true;
            // As the room says, not turned with it, and over whatever is there.
            self.region.set_block(pos, state(Block::SPAWNER), FLAGS);
            self.region.set_spawner(pos, SILVERFISH);
        }
    }

    /// The twelve frames, and the portal within them if every one has its eye.
    fn frames(&mut self, eyes: [bool; 12]) {
        let frames = FRAMES.iter().flat_map(|(way, at)| at.map(|at| (*way, at)));
        for ((way, [x, z]), eye) in frames.zip(eyes) {
            let frame = facing(Block::END_PORTAL_FRAME, way);
            let frame = with(frame, "eye", if eye { "true" } else { "false" });
            self.set(frame, [x, 3, z]);
        }
        if eyes.iter().all(|&eye| eye) {
            for z in 9..=11 {
                for x in 4..=6 {
                    self.set(state(Block::END_PORTAL), [x, 3, z]);
                }
            }
        }
    }

    fn prison(&mut self, door: Door) {
        self.shell_of([8, 4, 10]);
        self.door(door, [1, 1, 0]);
        self.hollow([1, 1, 10], [3, 3, 10]);
        for z in [1, 3, 7, 9] {
            self.stones([4, 1, z], [4, 3, z]);
        }
        let bars = |ways| joined(Block::IRON_BARS, ways);
        for y in 1..=3 {
            self.set(bars("ns"), [4, y, 4]);
            self.set(bars("nse"), [4, y, 5]);
            self.set(bars("ns"), [4, y, 6]);
            for x in 5..=7 {
                self.set(bars("ew"), [x, y, 5]);
            }
        }
        self.set(bars("ns"), [4, 3, 2]);
        self.set(bars("ns"), [4, 3, 8]);
        let cell_door = facing(Block::IRON_DOOR, "west");
        for z in [2, 8] {
            self.set(cell_door, [4, 1, z]);
            self.set(with(cell_door, "half", "upper"), [4, 2, z]);
        }
    }

    fn crossing(&mut self, door: Door, kind: u8) {
        self.shell_of([10, 6, 10]);
        self.door(door, [4, 1, 0]);
        self.hollow([4, 1, 10], [6, 3, 10]);
        self.hollow([0, 1, 4], [0, 3, 6]);
        self.hollow([10, 1, 4], [10, 3, 6]);
        match kind {
            0 => self.pillar(),
            1 => self.fountain(),
            2 => self.store(),
            _ => {}
        }
    }

    /// A pillar with a torch on each side, in a ring of slabs.
    fn pillar(&mut self) {
        for y in 1..=3 {
            self.set(state(Block::STONE_BRICKS), [5, y, 5]);
        }
        let torches = [
            ("west", [4, 3, 5]),
            ("east", [6, 3, 5]),
            ("south", [5, 3, 4]),
        ];
        for (way, local) in torches.into_iter().chain([("north", [5, 3, 6])]) {
            self.set(facing(Block::WALL_TORCH, way), local);
        }
        for x in [4, 6] {
            for z in 4..=6 {
                self.set(state(Block::SMOOTH_STONE_SLAB), [x, 1, z]);
            }
        }
        self.set(state(Block::SMOOTH_STONE_SLAB), [5, 1, 4]);
        self.set(state(Block::SMOOTH_STONE_SLAB), [5, 1, 6]);
    }

    fn fountain(&mut self) {
        let brick = state(Block::STONE_BRICKS);
        for i in 0..5 {
            for local in [[3, 1, 3 + i], [7, 1, 3 + i], [3 + i, 1, 3], [3 + i, 1, 7]] {
                self.set(brick, local);
            }
        }
        for y in 1..=3 {
            self.set(brick, [5, y, 5]);
        }
        self.set(state(Block::WATER), [5, 4, 5]);
    }

    /// A loft with a chest, up a ladder.
    fn store(&mut self) {
        let cobble = state(Block::COBBLESTONE);
        for z in 1..=9 {
            self.set(cobble, [1, 3, z]);
            self.set(cobble, [9, 3, z]);
        }
        for x in 1..=9 {
            self.set(cobble, [x, 3, 1]);
            self.set(cobble, [x, 3, 9]);
        }
        for [x, y, z] in [[5, 1, 4], [5, 1, 6], [5, 3, 4], [5, 3, 6]] {
            self.set(cobble, [x, y, z]);
        }
        for [x, y, z] in [[4, 1, 5], [6, 1, 5], [4, 3, 5], [6, 3, 5]] {
            self.set(cobble, [x, y, z]);
        }
        for y in 1..=3 {
            for [x, z] in [[4, 4], [6, 4], [4, 6], [6, 6]] {
                self.set(cobble, [x, y, z]);
            }
        }
        self.set(state(Block::WALL_TORCH), [5, 3, 5]);
        let plank = state(Block::OAK_PLANKS);
        for z in 2..=8 {
            self.set(plank, [2, 3, z]);
            self.set(plank, [3, 3, z]);
            if z <= 3 || z >= 7 {
                for x in 4..=6 {
                    self.set(plank, [x, 3, z]);
                }
            }
            self.set(plank, [7, 3, z]);
            self.set(plank, [8, 3, z]);
        }
        for y in 1..=3 {
            self.set(facing(Block::LADDER, "west"), [9, y, 3]);
        }
        self.chest([3, 4, 8], CROSSING_LOOT);
    }

    fn stairs(&mut self, door: Door) {
        self.shell_of([4, 10, 4]);
        self.door(door, [1, 7, 0]);
        self.door(Door::Opening, [1, 1, 4]);
        let brick = state(Block::STONE_BRICKS);
        let slab = state(Block::SMOOTH_STONE_SLAB);
        for local in BRICKS {
            self.set(brick, local);
        }
        for local in [
            [1, 6, 1],
            [1, 5, 3],
            [3, 4, 3],
            [3, 3, 1],
            [1, 2, 1],
            [1, 1, 3],
        ] {
            self.set(slab, local);
        }
    }

    fn straight(&mut self, door: Door, left: bool, right: bool) {
        self.shell_of([4, 4, 6]);
        self.door(door, [1, 1, 0]);
        self.door(Door::Opening, [1, 1, 6]);
        for z in [1, 5] {
            for (way, x) in [("east", 1), ("west", 3)] {
                if self.random.next_float() < 0.1 {
                    self.set(facing(Block::WALL_TORCH, way), [x, 2, z]);
                }
            }
        }
        if left {
            self.hollow([0, 1, 2], [0, 3, 4]);
        }
        if right {
            self.hollow([4, 1, 2], [4, 3, 4]);
        }
    }

    fn straight_stairs(&mut self, door: Door) {
        self.shell_of([4, 10, 7]);
        self.door(door, [1, 7, 0]);
        self.door(Door::Opening, [1, 1, 7]);
        let step = facing(Block::COBBLESTONE_STAIRS, "south");
        for i in 0..6 {
            for x in 1..=3 {
                self.set(step, [x, 6 - i, 1 + i]);
            }
            if i < 5 {
                for x in 1..=3 {
                    self.set(state(Block::STONE_BRICKS), [x, 5 - i, 1 + i]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};

    use super::*;
    use crate::{
        random::{LegacyRandom, Random},
        region::ProtoChunk,
        structure::Facing,
    };

    /// A piece at the origin of nine empty chunks, and what `then` does with it.
    fn in_a_room<R>(room: Room, max: [i32; 3], then: impl FnOnce(&mut Work) -> R) -> R {
        let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            let sections = (0..24).map(|_| Arc::new(Section::new(0, 1)));
            ProtoChunk::new(Chunk::new(pos, -64, sections.collect()))
        });
        let mut region = Region::new(&mut protos);
        let piece = Piece {
            kind: super::super::super::PieceKind::Stronghold(room),
            bounds: BoundingBox {
                min: [0, 0, 0],
                max,
            },
            facing: Some(Facing::South),
            gen_depth: 0,
            height_position: -1,
        };
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
        then(&mut Work {
            piece: &piece,
            chunk_box: region.writable_box(),
            region: &mut region,
            random: &mut random,
        })
    }

    /// A piece read from a file which says its chest or its spawner is made makes none:
    /// no seed of a test writes a piece twice over the same block.
    #[test]
    fn a_piece_makes_its_chest_and_its_spawner_once() {
        for made in [false, true] {
            let room = Room::PortalRoom { spawner: made };
            let placed = in_a_room(room, [10, 7, 15], |work| {
                let mut spawner = made;
                work.portal_room(&mut spawner);
                assert!(spawner);
                let inside = (3..=7).flat_map(|x| (3..=9).map(move |z| [x, 3, z]));
                inside
                    .filter(|&pos| work.region.block(pos).block() == Block::SPAWNER)
                    .count()
            });
            assert_eq!(placed, usize::from(!made), "spawner {made}");

            let door = Door::Opening;
            let room = Room::ChestCorridor { door, chest: made };
            let placed = in_a_room(room, [4, 4, 6], |work| {
                let mut chest = made;
                work.chest_corridor(door, &mut chest);
                assert!(chest);
                let at = work.piece.world_pos(3, 2, 3);
                work.region.block(at).block() == Block::CHEST
            });
            assert_eq!(placed, !made, "chest {made}");
        }
    }

    /// No seed of a test draws twelve eyes: the portal they hold is asked for here.
    #[test]
    fn a_portal_room_with_twelve_eyes_holds_the_portal() {
        let portals = |eyes: [bool; 12]| {
            let room = Room::PortalRoom { spawner: false };
            in_a_room(room, [10, 7, 15], |work| {
                work.frames(eyes);
                let inside = (4..=6).flat_map(|x| (9..=11).map(move |z| [x, 3, z]));
                inside
                    .filter(|&pos| work.region.block(pos).block() == Block::END_PORTAL)
                    .count()
            })
        };
        assert_eq!(portals([true; 12]), 9);
        for missing in 0..12 {
            let mut eyes = [true; 12];
            eyes[missing] = false;
            assert_eq!(portals(eyes), 0, "{missing}");
        }
    }
}
