//! `DesertPyramidPiece.postProcess` and `DesertPyramidStructure.afterPlace`. Places are
//! within the piece, 21 wide and 21 deep: `x` along its width, `z` along its depth.

use blazerod_data::{Block, BlockState};

use super::{BoundingBox, Piece, Placing};
use crate::{
    random::{LegacyRandom, RandomSource},
    region::Loot,
};

const CHEST_LOOT: &str = "minecraft:chests/desert_pyramid";
const ARCHAEOLOGY_LOOT: &str = "minecraft:archaeology/desert_pyramid";

/// What `afterPlace` needs of the piece just written.
pub(in crate::structure) struct Sands {
    /// Where sand of the cellar may be suspicious, in the world.
    potential: Vec<[i32; 3]>,
    /// The one of the roof which is.
    roof: [i32; 3],
}

#[derive(Clone, Copy)]
struct States {
    sandstone: BlockState,
    cut: BlockState,
    chiseled: BlockState,
    orange: BlockState,
    blue: BlockState,
    sand: BlockState,
    air: BlockState,
    /// Stairs facing north, south, east and west, before the piece turns them.
    stairs: [BlockState; 4],
}

impl States {
    fn new() -> Self {
        let of = |block: Block| block.default_state();
        let stairs = of(Block::SANDSTONE_STAIRS);
        Self {
            sandstone: of(Block::SANDSTONE),
            cut: of(Block::CUT_SANDSTONE),
            chiseled: of(Block::CHISELED_SANDSTONE),
            orange: of(Block::ORANGE_TERRACOTTA),
            blue: of(Block::BLUE_TERRACOTTA),
            sand: of(Block::SAND),
            air: of(Block::AIR),
            stairs: ["north", "south", "east", "west"]
                .map(|facing| stairs.with_property("facing", facing).unwrap_or(stairs)),
        }
    }
}

pub(super) fn place(
    piece: &mut Piece,
    chests: &mut [bool; 4],
    placing: &mut Placing,
) -> Option<Sands> {
    // Drawn for every chunk, even once the height is found.
    let offset = -placing.random.next_int_bounded(3);
    piece.settle_on_lowest(placing.region, offset);
    let s = States::new();
    let mut pen = Pen { piece, placing };
    pyramid(&mut pen, s);
    towers(&mut pen, s);
    inside(&mut pen, s);
    facades(&mut pen, s);
    treasure(&mut pen, s, chests);
    Some(cellar(&mut pen, s))
}

/// The piece and the chunk it is written in.
struct Pen<'a, 'b, 'r> {
    piece: &'a Piece,
    placing: &'a mut Placing<'b, 'r>,
}

impl Pen<'_, '_, '_> {
    fn set(&mut self, state: BlockState, x: i32, y: i32, z: i32) {
        let chunk_box = self.placing.chunk_box;
        self.piece
            .block(self.placing.region, chunk_box, state, [x, y, z]);
    }

    fn fill(&mut self, state: BlockState, from: [i32; 3], to: [i32; 3]) {
        self.shell(state, state, from, to);
    }

    /// `generateBox`: `edge` on the faces of the box and `inside` within.
    fn shell(&mut self, edge: BlockState, inside: BlockState, from: [i32; 3], to: [i32; 3]) {
        let chunk_box = self.placing.chunk_box;
        self.piece
            .shell(self.placing.region, chunk_box, [edge, inside], from, to);
    }
}

/// The base, the steps and the sandstone down to the ground.
fn pyramid(pen: &mut Pen, s: States) {
    pen.fill(s.sandstone, [0, -4, 0], [20, 0, 20]);
    for i in 1..=9 {
        pen.fill(s.sandstone, [i, i, i], [20 - i, i, 20 - i]);
        pen.fill(s.air, [i + 1, i, i + 1], [19 - i, i, 19 - i]);
    }
    for x in 0..21 {
        for z in 0..21 {
            let chunk_box = pen.placing.chunk_box;
            pen.piece
                .fill_column_down(pen.placing.region, chunk_box, s.sandstone, [x, -5, z]);
        }
    }
}

/// The two towers at the front, and the entrance between them.
fn towers(pen: &mut Pen, s: States) {
    let [north, south, east, west] = s.stairs;
    for x in [0, 16] {
        pen.shell(s.sandstone, s.air, [x, 0, 0], [x + 4, 9, 4]);
        pen.fill(s.sandstone, [x + 1, 10, 1], [x + 3, 10, 3]);
        pen.set(north, x + 2, 10, 0);
        pen.set(south, x + 2, 10, 4);
        pen.set(east, x, 10, 2);
        pen.set(west, x + 4, 10, 2);
    }
    pen.shell(s.sandstone, s.air, [8, 0, 0], [12, 4, 4]);
    pen.fill(s.air, [9, 1, 0], [11, 3, 4]);
    for [x, y] in [[9, 1], [9, 2], [9, 3], [10, 3], [11, 3], [11, 2], [11, 1]] {
        pen.set(s.cut, x, y, 1);
    }
}

/// The halls and the great room.
fn inside(pen: &mut Pen, s: States) {
    let [north, _, east, west] = s.stairs;
    pen.shell(s.sandstone, s.air, [4, 1, 1], [8, 3, 3]);
    pen.fill(s.air, [4, 1, 2], [8, 2, 2]);
    pen.shell(s.sandstone, s.air, [12, 1, 1], [16, 3, 3]);
    pen.fill(s.air, [12, 1, 2], [16, 2, 2]);
    pen.fill(s.sandstone, [5, 4, 5], [15, 4, 15]);
    pen.fill(s.air, [9, 4, 9], [11, 4, 11]);
    for [x, z] in [[8, 8], [12, 8], [8, 12], [12, 12]] {
        pen.fill(s.cut, [x, 1, z], [x, 3, z]);
    }
    pen.fill(s.sandstone, [1, 1, 5], [4, 4, 11]);
    pen.fill(s.sandstone, [16, 1, 5], [19, 4, 11]);
    pen.fill(s.sandstone, [6, 7, 9], [6, 7, 11]);
    pen.fill(s.sandstone, [14, 7, 9], [14, 7, 11]);
    pen.fill(s.cut, [5, 5, 9], [5, 7, 11]);
    pen.fill(s.cut, [15, 5, 9], [15, 7, 11]);
    for [x, y] in [[5, 5], [5, 6], [6, 6], [15, 5], [15, 6], [14, 6]] {
        pen.set(s.air, x, y, 10);
    }
    pen.fill(s.air, [2, 4, 4], [2, 6, 4]);
    pen.fill(s.air, [18, 4, 4], [18, 6, 4]);
    for x in [2, 18] {
        pen.set(north, x, 4, 5);
        pen.set(north, x, 3, 4);
    }
    pen.fill(s.sandstone, [1, 1, 3], [2, 2, 3]);
    pen.fill(s.sandstone, [18, 1, 3], [19, 2, 3]);
    let slab = Block::SANDSTONE_SLAB.default_state();
    pen.set(s.sandstone, 1, 1, 2);
    pen.set(s.sandstone, 19, 1, 2);
    pen.set(slab, 1, 2, 2);
    pen.set(slab, 19, 2, 2);
    pen.set(west, 2, 1, 2);
    pen.set(east, 18, 1, 2);
    pen.fill(s.sandstone, [4, 3, 5], [4, 3, 17]);
    pen.fill(s.sandstone, [16, 3, 5], [16, 3, 17]);
    pen.fill(s.air, [3, 1, 5], [4, 2, 16]);
    pen.fill(s.air, [15, 1, 5], [16, 2, 16]);
    for z in (5..=17).step_by(2) {
        for x in [4, 16] {
            pen.set(s.cut, x, 1, z);
            pen.set(s.chiseled, x, 2, z);
        }
    }
    for [x, z] in [
        [10, 7],
        [10, 8],
        [9, 9],
        [11, 9],
        [8, 10],
        [12, 10],
        [7, 10],
        [13, 10],
        [9, 11],
        [11, 11],
        [10, 12],
        [10, 13],
    ] {
        pen.set(s.orange, x, 0, z);
    }
    pen.set(s.blue, 10, 0, 10);
}

/// The ornaments of the towers and of the front.
fn facades(pen: &mut Pen, s: States) {
    let States {
        cut: c,
        orange: o,
        chiseled: h,
        ..
    } = s;
    // Three columns of blocks each, from the height 2 to 8.
    let sides = [
        [c, o, c],
        [c, o, c],
        [o, h, o],
        [c, o, c],
        [o, h, o],
        [o, o, o],
        [c, c, c],
    ];
    for x in [0, 20] {
        for (y, row) in (2..).zip(sides) {
            for (z, state) in (1..).zip(row) {
                pen.set(state, x, y, z);
            }
        }
    }
    for x in [2, 18] {
        for (y, row) in (2..).zip(sides) {
            for (dx, state) in (-1..).zip(row) {
                pen.set(state, x + dx, y, 0);
            }
        }
    }
    pen.fill(c, [8, 4, 0], [12, 6, 0]);
    pen.set(s.air, 8, 6, 0);
    pen.set(s.air, 12, 6, 0);
    pen.set(o, 9, 5, 0);
    pen.set(h, 10, 5, 0);
    pen.set(o, 11, 5, 0);
}

/// The room under the middle: its TNT, its pressure plate and its four chests.
fn treasure(pen: &mut Pen, s: States, chests: &mut [bool; 4]) {
    pen.fill(s.cut, [8, -14, 8], [12, -11, 12]);
    pen.fill(s.chiseled, [8, -10, 8], [12, -10, 12]);
    pen.fill(s.cut, [8, -9, 8], [12, -9, 12]);
    pen.fill(s.sandstone, [8, -8, 8], [12, -1, 12]);
    pen.fill(s.air, [9, -11, 9], [11, -1, 11]);
    pen.set(Block::STONE_PRESSURE_PLATE.default_state(), 10, -11, 10);
    let tnt = Block::TNT.default_state();
    pen.shell(tnt, s.air, [9, -13, 9], [11, -13, 11]);
    // A niche on each side: two blocks of air, and two of stone behind.
    for [dx, dz] in [[-1, 0], [1, 0], [0, -1], [0, 1]] {
        let at = |far| [10 + dx * far, 10 + dz * far];
        let [x, z] = at(2);
        pen.set(s.air, x, -11, z);
        pen.set(s.air, x, -10, z);
        let [x, z] = at(3);
        pen.set(s.chiseled, x, -10, z);
        pen.set(s.cut, x, -11, z);
    }
    // In the order of `Direction.Plane.HORIZONTAL`, which the seeds of the loot follow.
    for (index, [dx, dz]) in [(2, [0, -1]), (3, [1, 0]), (0, [0, 1]), (1, [-1, 0])] {
        if !chests[index] {
            let pos = [10 + dx * 2, -11, 10 + dz * 2];
            let chunk_box = pen.placing.chunk_box;
            chests[index] = pen.piece.chest(
                pen.placing.region,
                chunk_box,
                pen.placing.random,
                pos,
                CHEST_LOOT,
            );
        }
    }
}

/// The room to the side, half full of sand, under a fallen roof.
fn cellar(pen: &mut Pen, s: States) -> Sands {
    let States {
        sandstone,
        sand,
        cut,
        chiseled,
        orange,
        blue,
        ..
    } = s;
    let [x, y, z] = [16, -4, 13];
    let west = s.stairs[3];
    pen.set(west, 13, -1, 17);
    pen.set(west, 14, -2, 17);
    pen.set(west, 15, -3, 17);
    let variant = pen.placing.level_random().next_bool();
    for dx in -4..=0 {
        pen.set(sand, x + dx, y + 4, z + 4);
    }
    pen.set(sand, x - 2, y + 3, z + 4);
    pen.set(if variant { sand } else { sandstone }, x - 1, y + 3, z + 4);
    pen.set(if variant { sandstone } else { sand }, x, y + 3, z + 4);
    pen.set(sand, x - 1, y + 2, z + 4);
    pen.set(sandstone, x, y + 2, z + 4);
    pen.set(sand, x, y + 1, z + 4);

    // The walls, then the band at the height -1. Vanilla writes them over what is not
    // air: all of it is in the sandstone of the base.
    for (state, height) in [(cut, y + 1), (chiseled, y + 2), (cut, -1)] {
        pen.fill(state, [x - 3, height, z - 3], [x - 3, height, z + 2]);
        pen.fill(state, [x + 3, height, z - 3], [x + 3, height, z + 2]);
        pen.fill(state, [x - 3, height, z - 3], [x + 3, height, z - 2]);
        pen.fill(state, [x - 3, height, z + 3], [x + 3, height, z + 3]);
    }

    let mut potential = Vec::new();
    for dy in 1..=3 {
        for dx in -2..=2 {
            for dz in -2..=2 {
                potential.push(pen.piece.world_pos(x + dx, y + dy, z + dz));
            }
        }
    }
    for dx in -2..=2 {
        for dz in -2..=2 {
            let fallen = pen.placing.level_random().next_float() < 0.33;
            let state = if fallen { sandstone } else { sand };
            pen.set(state, x + dx, y + 4, z + dz);
        }
    }
    let corner = pen.piece.world_pos(x - 2, y + 4, z - 2);
    let mut random = LegacyRandom::new(pen.placing.seed)
        .fork_positional()
        .at(corner[0], corner[1], corner[2]);
    let roof_x = random.next_int_between(x - 2, x + 2);
    let roof_z = random.next_int_between(z - 2, z + 2);
    let roof = pen.piece.world_pos(roof_x, y + 4, roof_z);

    pen.set(blue, x, y, z);
    for [dx, dz] in [[1, -1], [1, 1], [-1, -1], [-1, 1]] {
        pen.set(orange, x + dx, y, z + dz);
    }
    for [dx, dz] in [[2, 0], [-2, 0], [0, 2], [0, -2]] {
        pen.set(orange, x + dx, y, z + dz);
    }
    let mut sands = |dx: i32, dz: i32| {
        for dy in 1..=2 {
            potential.push(pen.piece.world_pos(x + dx, y + dy, z + dz));
        }
    };
    for (dx, dz) in [(3, 0), (-3, 0), (0, 3), (0, -3)] {
        sands(dx, dz);
    }
    for side in [1, -1] {
        pen.set(orange, x + 3 * side, y, z);
        pen.set(cut, x + 4 * side, y + 1, z);
        pen.set(chiseled, x + 4 * side, y + 2, z);
    }
    pen.set(orange, x, y, z + 3);
    pen.set(orange, x, y, z - 3);
    pen.set(cut, x, y + 1, z - 4);
    pen.set(chiseled, x, -2, z - 4);
    Sands { potential, roof }
}

/// `afterPlace`: the suspicious sand, one block of the roof and five to seven of those
/// of the cellar, the rest of which is sand.
pub(in crate::structure) fn after_place(
    placing: &mut Placing,
    bounds: BoundingBox,
    mut sands: Sands,
) {
    suspicious(placing, sands.roof);
    // `Vec3i.compareTo`: by height, then `z`, then `x`. No place is listed twice.
    sands.potential.sort_unstable_by_key(|&[x, y, z]| (y, z, x));
    let center: [i32; 3] =
        std::array::from_fn(|a| bounds.min[a] + (bounds.max[a] - bounds.min[a] + 1) / 2);
    let mut random = LegacyRandom::new(placing.seed)
        .fork_positional()
        .at(center[0], center[1], center[2]);
    // `Util.shuffle`.
    for size in (2..=sands.potential.len()).rev() {
        let with = random.next_int_bounded(size as i32) as usize;
        sands.potential.swap(size - 1, with);
    }
    let chosen = random.next_int_in(5, 8) as usize;
    for (i, pos) in sands.potential.into_iter().enumerate() {
        if i < chosen {
            suspicious(placing, pos);
        } else if placing.chunk_box.contains(pos) {
            placing
                .region
                .set_block(pos, Block::SAND.default_state(), super::FLAGS);
        }
    }
}

fn suspicious(placing: &mut Placing, pos: [i32; 3]) {
    if !placing.chunk_box.contains(pos) {
        return;
    }
    let state = Block::SUSPICIOUS_SAND.default_state();
    placing.region.set_block(pos, state, super::FLAGS);
    // `BlockPos.asLong`.
    let [x, y, z] = pos.map(i64::from);
    let seed = (x & 0x3ff_ffff) << 38 | (z & 0x3ff_ffff) << 12 | (y & 0xfff);
    let loot = Loot {
        table: ARCHAEOLOGY_LOOT,
        seed,
    };
    placing.region.set_loot(pos, loot);
}
