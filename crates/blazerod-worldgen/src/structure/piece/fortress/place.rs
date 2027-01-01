//! `postProcess` of the pieces of a nether fortress. Places are within the piece, `x` along
//! its width and `z` along its depth. Fences are written joined as vanilla writes them; a
//! later box may take the place of part of an earlier one, so the order is vanilla's.

use blazerod_data::{Block, BlockState, Fluid};

use super::{
    super::{BoundingBox, FLAGS, Piece, Placing},
    Part,
};
use crate::{
    random::{LegacyRandom, RandomSource, WorldgenRandom},
    region::Region,
};

const LOOT: &str = "minecraft:chests/nether_bridge";
const BLAZE: &str = "minecraft:blaze";

pub(in crate::structure::piece) fn place(piece: &Piece, part: &mut Part, placing: &mut Placing) {
    let mut work = Work {
        piece,
        chunk_box: placing.chunk_box,
        region: placing.region,
        random: placing.random,
    };
    match part {
        Part::BridgeStraight => work.bridge_straight(),
        Part::BridgeCrossing { .. } => work.bridge_crossing(),
        Part::RoomCrossing => work.room_crossing(),
        Part::StairsRoom => work.stairs_room(),
        Part::MonsterThrone { spawner } => work.throne(spawner),
        Part::CastleEntrance => work.entrance(),
        Part::SmallCorridor => work.corridor(),
        Part::SmallCorridorCrossing => work.corridor_crossing(),
        Part::RightTurn { chest } => work.right_turn(chest),
        Part::LeftTurn { chest } => work.left_turn(chest),
        Part::CorridorStairs => work.corridor_stairs(),
        Part::TBalcony => work.balcony(),
        Part::StalkRoom => work.stalk_room(),
        &mut Part::EndFiller { seed } => work.end_filler(seed),
    }
}

struct Work<'a, 'r> {
    piece: &'a Piece,
    chunk_box: BoundingBox,
    region: &'a mut Region<'r>,
    random: &'a mut WorldgenRandom,
}

/// A nether brick fence joined to the sides of `ways`, by their first letters.
fn fence(ways: &str) -> BlockState {
    let sides = [("n", "north"), ("e", "east"), ("s", "south"), ("w", "west")];
    let mut joined = Block::NETHER_BRICK_FENCE.default_state();
    for (letter, side) in sides {
        if ways.contains(letter) {
            joined = joined.with_property(side, "true").unwrap_or(joined);
        }
    }
    joined
}

/// A stair of nether brick which rises to `way`.
fn stairs(way: &str) -> BlockState {
    let state = Block::NETHER_BRICK_STAIRS.default_state();
    state.with_property("facing", way).unwrap_or(state)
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

    /// Boxes of nether bricks, each from a corner to the other.
    fn bricks(&mut self, boxes: &[[i32; 6]]) {
        let state = Block::NETHER_BRICKS.default_state();
        for &[x0, y0, z0, x1, y1, z1] in boxes {
            self.fill(state, [x0, y0, z0], [x1, y1, z1]);
        }
    }

    fn air(&mut self, from: [i32; 3], to: [i32; 3]) {
        self.fill(Block::AIR.default_state(), from, to);
    }

    /// Boxes of one fence.
    fn fences(&mut self, ways: &str, boxes: &[[i32; 6]]) {
        let state = fence(ways);
        for &[x0, y0, z0, x1, y1, z1] in boxes {
            self.fill(state, [x0, y0, z0], [x1, y1, z1]);
        }
    }

    /// `fillColumnDown` of nether bricks under the floor at each place of the rectangle.
    fn pillars(&mut self, [x0, x1]: [i32; 2], [z0, z1]: [i32; 2]) {
        let state = Block::NETHER_BRICKS.default_state();
        for x in x0..=x1 {
            for z in z0..=z1 {
                self.piece
                    .fill_column_down(self.region, self.chunk_box, state, [x, -1, z]);
            }
        }
    }

    /// The chest of a turn, once, by the chunk which holds its place.
    fn chest(&mut self, [x, y, z]: [i32; 3], needed: &mut bool) {
        if *needed && self.chunk_box.contains(self.piece.world_pos(x, y, z)) {
            *needed = false;
            self.piece
                .chest(self.region, self.chunk_box, self.random, [x, y, z], LOOT);
        }
    }

    fn bridge_straight(&mut self) {
        self.bricks(&[[0, 3, 0, 4, 4, 18]]);
        self.air([1, 5, 0], [3, 7, 18]);
        self.bricks(&[
            [0, 5, 0, 0, 5, 18],
            [4, 5, 0, 4, 5, 18],
            [0, 2, 0, 4, 2, 5],
            [0, 2, 13, 4, 2, 18],
            [0, 0, 0, 4, 1, 3],
            [0, 0, 15, 4, 1, 18],
        ]);
        self.pillars([0, 4], [0, 2]);
        self.pillars([0, 4], [16, 18]);
        self.fences(
            "nse",
            &[
                [0, 1, 1, 0, 4, 1],
                [0, 3, 4, 0, 4, 4],
                [0, 3, 14, 0, 4, 14],
                [0, 1, 17, 0, 4, 17],
            ],
        );
        self.fences(
            "nsw",
            &[
                [4, 1, 1, 4, 4, 1],
                [4, 3, 4, 4, 4, 4],
                [4, 3, 14, 4, 4, 14],
                [4, 1, 17, 4, 4, 17],
            ],
        );
    }

    fn bridge_crossing(&mut self) {
        self.bricks(&[[7, 3, 0, 11, 4, 18], [0, 3, 7, 18, 4, 11]]);
        self.air([8, 5, 0], [10, 7, 18]);
        self.air([0, 5, 8], [18, 7, 10]);
        self.bricks(&[
            [7, 5, 0, 7, 5, 7],
            [7, 5, 11, 7, 5, 18],
            [11, 5, 0, 11, 5, 7],
            [11, 5, 11, 11, 5, 18],
            [0, 5, 7, 7, 5, 7],
            [11, 5, 7, 18, 5, 7],
            [0, 5, 11, 7, 5, 11],
            [11, 5, 11, 18, 5, 11],
            [7, 2, 0, 11, 2, 5],
            [7, 2, 13, 11, 2, 18],
            [7, 0, 0, 11, 1, 3],
            [7, 0, 15, 11, 1, 18],
        ]);
        self.pillars([7, 11], [0, 2]);
        self.pillars([7, 11], [16, 18]);
        self.bricks(&[
            [0, 2, 7, 5, 2, 11],
            [13, 2, 7, 18, 2, 11],
            [0, 0, 7, 3, 1, 11],
            [15, 0, 7, 18, 1, 11],
        ]);
        self.pillars([0, 2], [7, 11]);
        self.pillars([16, 18], [7, 11]);
    }

    fn room_crossing(&mut self) {
        self.bricks(&[[0, 0, 0, 6, 1, 6]]);
        self.air([0, 2, 0], [6, 7, 6]);
        self.bricks(&[
            [0, 2, 0, 1, 6, 0],
            [0, 2, 6, 1, 6, 6],
            [5, 2, 0, 6, 6, 0],
            [5, 2, 6, 6, 6, 6],
            [0, 2, 0, 0, 6, 1],
            [0, 2, 5, 0, 6, 6],
            [6, 2, 0, 6, 6, 1],
            [6, 2, 5, 6, 6, 6],
            [2, 6, 0, 4, 6, 0],
        ]);
        self.fences("we", &[[2, 5, 0, 4, 5, 0]]);
        self.bricks(&[[2, 6, 6, 4, 6, 6]]);
        self.fences("we", &[[2, 5, 6, 4, 5, 6]]);
        self.bricks(&[[0, 6, 2, 0, 6, 4]]);
        self.fences("ns", &[[0, 5, 2, 0, 5, 4]]);
        self.bricks(&[[6, 6, 2, 6, 6, 4]]);
        self.fences("ns", &[[6, 5, 2, 6, 5, 4]]);
        self.pillars([0, 6], [0, 6]);
    }

    fn stairs_room(&mut self) {
        self.bricks(&[[0, 0, 0, 6, 1, 6]]);
        self.air([0, 2, 0], [6, 10, 6]);
        self.bricks(&[
            [0, 2, 0, 1, 8, 0],
            [5, 2, 0, 6, 8, 0],
            [0, 2, 1, 0, 8, 6],
            [6, 2, 1, 6, 8, 6],
            [1, 2, 6, 5, 8, 6],
        ]);
        self.fences("ns", &[[0, 3, 2, 0, 5, 4], [6, 3, 2, 6, 5, 2]]);
        self.fences("ns", &[[6, 3, 4, 6, 5, 4]]);
        self.bricks(&[
            [5, 2, 5, 5, 2, 5],
            [4, 2, 5, 4, 3, 5],
            [3, 2, 5, 3, 4, 5],
            [2, 2, 5, 2, 5, 5],
            [1, 2, 5, 1, 6, 5],
            [1, 7, 1, 5, 7, 4],
        ]);
        self.air([6, 8, 2], [6, 8, 4]);
        self.bricks(&[[2, 6, 0, 4, 8, 0]]);
        self.fences("we", &[[2, 5, 0, 4, 5, 0]]);
        self.pillars([0, 6], [0, 6]);
    }

    fn throne(&mut self, placed: &mut bool) {
        self.air([0, 2, 0], [6, 7, 7]);
        self.bricks(&[
            [1, 0, 0, 5, 1, 7],
            [1, 2, 1, 5, 2, 7],
            [1, 3, 2, 5, 3, 7],
            [1, 4, 3, 5, 4, 7],
            [1, 2, 0, 1, 4, 2],
            [5, 2, 0, 5, 4, 2],
            [1, 5, 2, 1, 5, 3],
            [5, 5, 2, 5, 5, 3],
            [0, 5, 3, 0, 5, 8],
            [6, 5, 3, 6, 5, 8],
            [1, 5, 8, 5, 5, 8],
        ]);
        self.set(fence("w"), [1, 6, 3]);
        self.set(fence("e"), [5, 6, 3]);
        self.set(fence("en"), [0, 6, 3]);
        self.set(fence("wn"), [6, 6, 3]);
        self.fences("ns", &[[0, 6, 4, 0, 6, 7], [6, 6, 4, 6, 6, 7]]);
        self.set(fence("es"), [0, 6, 8]);
        self.set(fence("ws"), [6, 6, 8]);
        self.fences("we", &[[1, 6, 8, 5, 6, 8]]);
        self.set(fence("e"), [1, 7, 8]);
        self.fences("we", &[[2, 7, 8, 4, 7, 8]]);
        self.set(fence("w"), [5, 7, 8]);
        self.set(fence("e"), [2, 8, 8]);
        self.set(fence("we"), [3, 8, 8]);
        self.set(fence("w"), [4, 8, 8]);
        let pos = self.piece.world_pos(3, 5, 5);
        if !*placed && self.chunk_box.contains(pos) {
            *placed = true;
            let spawner = Block::SPAWNER.default_state();
            self.region.set_block(pos, spawner, FLAGS);
            self.region.set_spawner(pos, BLAZE);
        }
        self.pillars([0, 6], [0, 6]);
    }

    /// The battlements of the two great halls, above their windows.
    fn battlements(&mut self) {
        let bricks = Block::NETHER_BRICKS.default_state();
        for i in (1..=11).step_by(2) {
            self.fences("we", &[[i, 10, 0, i, 11, 0], [i, 10, 12, i, 11, 12]]);
            self.fences("ns", &[[0, 10, i, 0, 11, i], [12, 10, i, 12, 11, i]]);
            for at in [[i, 13, 0], [i, 13, 12], [0, 13, i], [12, 13, i]] {
                self.set(bricks, at);
            }
            if i != 11 {
                self.set(fence("we"), [i + 1, 13, 0]);
                self.set(fence("we"), [i + 1, 13, 12]);
                self.set(fence("ns"), [0, 13, i + 1]);
                self.set(fence("ns"), [12, 13, i + 1]);
            }
        }
        self.set(fence("ne"), [0, 13, 0]);
        self.set(fence("se"), [0, 13, 12]);
        self.set(fence("sw"), [12, 13, 12]);
        self.set(fence("nw"), [12, 13, 0]);
    }

    /// The shell of the entrance and of the room of the wart.
    fn hall(&mut self) {
        self.bricks(&[[0, 3, 0, 12, 4, 12]]);
        self.air([0, 5, 0], [12, 13, 12]);
        self.bricks(&[
            [0, 5, 0, 1, 12, 12],
            [11, 5, 0, 12, 12, 12],
            [2, 5, 11, 4, 12, 12],
            [8, 5, 11, 10, 12, 12],
            [5, 9, 11, 7, 12, 12],
            [2, 5, 0, 4, 12, 1],
            [8, 5, 0, 10, 12, 1],
            [5, 9, 0, 7, 12, 1],
            [2, 11, 2, 10, 12, 10],
        ]);
    }

    /// The floor of the two halls, and what holds it up.
    fn hall_floor(&mut self) {
        self.bricks(&[
            [4, 2, 0, 8, 2, 12],
            [0, 2, 4, 12, 2, 8],
            [4, 0, 0, 8, 1, 3],
            [4, 0, 9, 8, 1, 12],
            [0, 0, 4, 3, 1, 8],
            [9, 0, 4, 12, 1, 8],
        ]);
        self.pillars([4, 8], [0, 2]);
        self.pillars([4, 8], [10, 12]);
        self.pillars([0, 2], [4, 8]);
        self.pillars([10, 12], [4, 8]);
    }

    fn entrance(&mut self) {
        self.hall();
        self.fill(fence(""), [5, 8, 0], [7, 8, 0]);
        self.battlements();
        for z in (3..=9).step_by(2) {
            self.fill(fence("nsw"), [1, 7, z], [1, 8, z]);
            self.fill(fence("nse"), [11, 7, z], [11, 8, z]);
        }
        self.hall_floor();
        self.bricks(&[[5, 5, 5, 7, 5, 7]]);
        self.air([6, 1, 6], [6, 4, 6]);
        self.set(Block::NETHER_BRICKS.default_state(), [6, 0, 6]);
        self.set(Block::LAVA.default_state(), [6, 5, 6]);
        // The well of lava is to flow at once.
        let pos = self.piece.world_pos(6, 5, 6);
        if self.chunk_box.contains(pos) {
            self.region.schedule_fluid_tick(pos, Fluid::LAVA);
        }
    }

    fn stalk_room(&mut self) {
        self.hall();
        self.battlements();
        for z in (3..=9).step_by(2) {
            self.fill(fence("nsw"), [1, 7, z], [1, 8, z]);
            self.fill(fence("nse"), [11, 7, z], [11, 8, z]);
        }
        // The stairs which climb to the south.
        for i in 0..=6 {
            let z = i + 4;
            for x in 5..=7 {
                self.set(stairs("north"), [x, 5 + i, z]);
            }
            match z {
                5..=8 => self.bricks(&[[5, 5, z, 7, i + 4, z]]),
                9..=10 => self.bricks(&[[5, 8, z, 7, i + 4, z]]),
                _ => {}
            }
            if i >= 1 {
                self.air([5, 6 + i, z], [7, 9 + i, z]);
            }
        }
        for x in 5..=7 {
            self.set(stairs("north"), [x, 12, 11]);
        }
        self.fences("nse", &[[5, 6, 7, 5, 7, 7]]);
        self.fences("nsw", &[[7, 6, 7, 7, 7, 7]]);
        self.air([5, 13, 12], [7, 13, 12]);
        self.bricks(&[
            [2, 5, 2, 3, 5, 3],
            [2, 5, 9, 3, 5, 10],
            [2, 5, 4, 2, 5, 8],
            [9, 5, 2, 10, 5, 3],
            [9, 5, 9, 10, 5, 10],
            [10, 5, 4, 10, 5, 8],
        ]);
        for z in [2, 3, 9, 10] {
            self.set(stairs("west"), [4, 5, z]);
        }
        for z in [2, 3, 9, 10] {
            self.set(stairs("east"), [8, 5, z]);
        }
        let soil = Block::SOUL_SAND.default_state();
        let wart = Block::NETHER_WART.default_state();
        self.fill(soil, [3, 4, 4], [4, 4, 8]);
        self.fill(soil, [8, 4, 4], [9, 4, 8]);
        self.fill(wart, [3, 5, 4], [4, 5, 8]);
        self.fill(wart, [8, 5, 4], [9, 5, 8]);
        self.hall_floor();
    }

    /// The floor and the walled hollow of the small corridors.
    fn passage(&mut self) {
        self.bricks(&[[0, 0, 0, 4, 1, 4]]);
        self.air([0, 2, 0], [4, 5, 4]);
    }

    fn passage_end(&mut self) {
        self.bricks(&[[0, 6, 0, 4, 6, 4]]);
        self.pillars([0, 4], [0, 4]);
    }

    fn corridor(&mut self) {
        self.passage();
        self.bricks(&[[0, 2, 0, 0, 5, 4], [4, 2, 0, 4, 5, 4]]);
        self.fences("ns", &[[0, 3, 1, 0, 4, 1], [0, 3, 3, 0, 4, 3]]);
        self.fences("ns", &[[4, 3, 1, 4, 4, 1], [4, 3, 3, 4, 4, 3]]);
        self.passage_end();
    }

    fn corridor_crossing(&mut self) {
        self.passage();
        self.bricks(&[
            [0, 2, 0, 0, 5, 0],
            [4, 2, 0, 4, 5, 0],
            [0, 2, 4, 0, 5, 4],
            [4, 2, 4, 4, 5, 4],
        ]);
        self.passage_end();
    }

    fn left_turn(&mut self, chest: &mut bool) {
        self.passage();
        self.bricks(&[[4, 2, 0, 4, 5, 4]]);
        self.fences("ns", &[[4, 3, 1, 4, 4, 1], [4, 3, 3, 4, 4, 3]]);
        self.bricks(&[[0, 2, 0, 0, 5, 0], [0, 2, 4, 3, 5, 4]]);
        self.fences("we", &[[1, 3, 4, 1, 4, 4], [3, 3, 4, 3, 4, 4]]);
        self.chest([3, 2, 3], chest);
        self.passage_end();
    }

    fn right_turn(&mut self, chest: &mut bool) {
        self.passage();
        self.bricks(&[[0, 2, 0, 0, 5, 4]]);
        self.fences("ns", &[[0, 3, 1, 0, 4, 1], [0, 3, 3, 0, 4, 3]]);
        self.bricks(&[[4, 2, 0, 4, 5, 0], [1, 2, 4, 4, 5, 4]]);
        self.fences("we", &[[1, 3, 4, 1, 4, 4], [3, 3, 4, 3, 4, 4]]);
        self.chest([1, 2, 3], chest);
        self.passage_end();
    }

    fn corridor_stairs(&mut self) {
        let step_of = stairs("south");
        for step in 0..=9 {
            let floor = (7 - step).max(1);
            let roof = (floor + 5).max(14 - step).min(13);
            let z = step;
            self.bricks(&[[0, 0, z, 4, floor, z]]);
            self.air([1, floor + 1, z], [3, roof - 1, z]);
            if step <= 6 {
                for x in 1..=3 {
                    self.set(step_of, [x, floor + 1, z]);
                }
            }
            self.bricks(&[
                [0, roof, z, 4, roof, z],
                [0, floor + 1, z, 0, roof - 1, z],
                [4, floor + 1, z, 4, roof - 1, z],
            ]);
            if step % 2 == 0 {
                self.fences(
                    "ns",
                    &[
                        [0, floor + 2, z, 0, floor + 3, z],
                        [4, floor + 2, z, 4, floor + 3, z],
                    ],
                );
            }
            self.pillars([0, 4], [z, z]);
        }
    }

    fn balcony(&mut self) {
        self.bricks(&[[0, 0, 0, 8, 1, 8]]);
        self.air([0, 2, 0], [8, 5, 8]);
        self.bricks(&[[0, 6, 0, 8, 6, 5], [0, 2, 0, 2, 5, 0], [6, 2, 0, 8, 5, 0]]);
        self.fences("we", &[[1, 3, 0, 1, 4, 0], [7, 3, 0, 7, 4, 0]]);
        self.bricks(&[[0, 2, 4, 8, 2, 8]]);
        self.air([1, 1, 4], [2, 2, 4]);
        self.air([6, 1, 4], [7, 2, 4]);
        self.fences("we", &[[1, 3, 8, 7, 3, 8]]);
        self.set(fence("es"), [0, 3, 8]);
        self.set(fence("ws"), [8, 3, 8]);
        self.fences("ns", &[[0, 3, 6, 0, 3, 7], [8, 3, 6, 8, 3, 7]]);
        self.bricks(&[
            [0, 3, 4, 0, 5, 5],
            [8, 3, 4, 8, 5, 5],
            [1, 3, 5, 2, 5, 5],
            [6, 3, 5, 7, 5, 5],
        ]);
        self.fences("we", &[[1, 4, 5, 1, 5, 5], [7, 4, 5, 7, 5, 5]]);
        self.pillars([0, 8], [0, 5]);
    }

    /// The broken end of a bridge: each plank of bricks is cut off at a length drawn from the
    /// seed of the piece, the same for every chunk it lies in.
    fn end_filler(&mut self, seed: i32) {
        let mut own = LegacyRandom::new(i64::from(seed));
        for x in 0..=4 {
            for y in 3..=4 {
                let z = own.next_int_bounded(8);
                self.bricks(&[[x, y, 0, x, y, z]]);
            }
        }
        let z = own.next_int_bounded(8);
        self.bricks(&[[0, 5, 0, 0, 5, z]]);
        let z = own.next_int_bounded(8);
        self.bricks(&[[4, 5, 0, 4, 5, z]]);
        for x in 0..=4 {
            let z = own.next_int_bounded(5);
            self.bricks(&[[x, 2, 0, x, 2, z]]);
        }
        for x in 0..=4 {
            for y in 0..=1 {
                let z = own.next_int_bounded(3);
                self.bricks(&[[x, y, 0, x, y, z]]);
            }
        }
    }
}
