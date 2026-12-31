//! `JungleTemplePiece.postProcess`. Places are within the piece, 12 wide and 15 deep: `x`
//! along its width, `z` along its depth.

use blazerod_data::{Block, BlockState};

use super::{Piece, Placing};
use crate::{feature::Level, random::RandomSource, region::Loot};

const CHEST_LOOT: &str = "minecraft:chests/jungle_temple";
const DISPENSER_LOOT: &str = "minecraft:chests/jungle_temple_dispenser";

/// The boxes of old cobblestone of the walls and floors above the cellar.
const WALLS: [[[i32; 3]; 2]; 13] = [
    [[0, -4, 0], [11, 0, 14]],
    [[2, 1, 2], [9, 2, 2]],
    [[2, 1, 12], [9, 2, 12]],
    [[2, 1, 3], [2, 2, 11]],
    [[9, 1, 3], [9, 2, 11]],
    [[1, 3, 1], [10, 6, 1]],
    [[1, 3, 13], [10, 6, 13]],
    [[1, 3, 2], [1, 6, 12]],
    [[10, 3, 2], [10, 6, 12]],
    [[2, 3, 2], [9, 3, 12]],
    [[2, 6, 2], [9, 6, 12]],
    [[3, 7, 3], [8, 7, 11]],
    [[4, 8, 4], [7, 8, 10]],
];

/// What is emptied within them.
const ROOMS: [[[i32; 3]; 2]; 13] = [
    [[3, 1, 3], [8, 2, 11]],
    [[4, 3, 6], [7, 3, 9]],
    [[2, 4, 2], [9, 5, 12]],
    [[4, 6, 5], [7, 6, 9]],
    [[5, 7, 6], [6, 7, 8]],
    [[5, 1, 2], [6, 2, 2]],
    [[5, 2, 12], [6, 2, 12]],
    [[5, 5, 1], [6, 5, 1]],
    [[5, 5, 13], [6, 5, 13]],
    [[1, 5, 5], [1, 5, 5]],
    [[10, 5, 5], [10, 5, 5]],
    [[1, 5, 9], [1, 5, 9]],
    [[10, 5, 9], [10, 5, 9]],
];

/// The posts of the roof.
const POSTS: [[[i32; 3]; 2]; 9] = [
    [[2, 7, 2], [2, 9, 2]],
    [[9, 7, 2], [9, 9, 2]],
    [[2, 7, 12], [2, 9, 12]],
    [[9, 7, 12], [9, 9, 12]],
    [[4, 9, 4], [4, 9, 4]],
    [[7, 9, 4], [7, 9, 4]],
    [[4, 9, 10], [4, 9, 10]],
    [[7, 9, 10], [7, 9, 10]],
    [[5, 9, 7], [6, 9, 7]],
];

/// What the piece remembers it has made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Made {
    pub trap1: bool,
    pub trap2: bool,
    pub main_chest: bool,
    pub hidden_chest: bool,
}

pub(super) fn place(piece: &mut Piece, made: &mut Made, placing: &mut Placing) {
    if !piece.settle_on_average(placing.region, placing.chunk_box) {
        return;
    }
    let mut work = Work { piece, placing };
    work.shell();
    work.floors();
    work.cellar();
    work.first_trap(&mut made.trap1);
    work.second_trap(&mut made.trap2);
    work.vault(made);
}

struct Work<'a, 'b, 'r> {
    piece: &'a Piece,
    placing: &'a mut Placing<'b, 'r>,
}

fn state(block: Block) -> BlockState {
    block.default_state()
}

fn with(mut state: BlockState, properties: &[(&str, &str)]) -> BlockState {
    for (name, value) in properties {
        state = state.with_property(name, value).unwrap_or(state);
    }
    state
}

fn facing(block: Block, way: &str) -> BlockState {
    with(state(block), &[("facing", way)])
}

/// A tripwire or a wire of redstone joined to two sides.
fn wire(block: Block, sides: [&str; 2], value: &str) -> BlockState {
    with(state(block), &[(sides[0], value), (sides[1], value)])
}

impl Work<'_, '_, '_> {
    fn set(&mut self, state: BlockState, local: [i32; 3]) {
        let chunk_box = self.placing.chunk_box;
        self.piece
            .block(self.placing.region, chunk_box, state, local);
    }

    /// `generateBox` of `MossStoneSelector`: a draw for every block, inside the chunk
    /// or not.
    fn stones(&mut self, [x0, y0, z0]: [i32; 3], [x1, y1, z1]: [i32; 3]) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                for z in z0..=z1 {
                    let block = if self.placing.random.next_float() < 0.4 {
                        Block::COBBLESTONE
                    } else {
                        Block::MOSSY_COBBLESTONE
                    };
                    self.set(state(block), [x, y, z]);
                }
            }
        }
    }

    fn air(&mut self, from: [i32; 3], to: [i32; 3]) {
        let chunk_box = self.placing.chunk_box;
        self.piece
            .fill(self.placing.region, chunk_box, state(Block::AIR), from, to);
    }

    /// The temple above its floor.
    fn shell(&mut self) {
        for [from, to] in WALLS {
            self.stones(from, to);
        }
        for [from, to] in ROOMS {
            self.air(from, to);
        }
        // The windows of the front and the back, and the teeth of the sides.
        for z in [0, 14] {
            for x in [2, 4, 7, 9] {
                self.stones([x, 4, z], [x, 5, z]);
            }
        }
        self.stones([5, 6, 0], [6, 6, 0]);
        for x in [0, 11] {
            for z in (2..=12).step_by(2) {
                self.stones([x, 4, z], [x, 5, z]);
            }
            self.stones([x, 6, 5], [x, 6, 5]);
            self.stones([x, 6, 9], [x, 6, 9]);
        }
        for [from, to] in POSTS {
            self.stones(from, to);
        }
    }

    /// The stairs of the roof, of the front, within and down to the cellar.
    fn floors(&mut self) {
        let [north, south, east, west] =
            ["north", "south", "east", "west"].map(|way| facing(Block::COBBLESTONE_STAIRS, way));
        for x in [5, 6] {
            self.set(north, [x, 9, 6]);
        }
        for x in [5, 6] {
            self.set(south, [x, 9, 8]);
        }
        for x in 4..=7 {
            self.set(north, [x, 0, 0]);
        }
        for x in [4, 7] {
            for [y, z] in [[1, 8], [2, 9], [3, 10]] {
                self.set(north, [x, y, z]);
            }
        }
        self.stones([4, 1, 9], [4, 1, 9]);
        self.stones([7, 1, 9], [7, 1, 9]);
        self.stones([4, 1, 10], [7, 2, 10]);
        self.stones([5, 4, 5], [6, 4, 5]);
        self.set(east, [4, 4, 5]);
        self.set(west, [7, 4, 5]);
        for i in 0..4 {
            self.set(south, [5, -i, 6 + i]);
            self.set(south, [6, -i, 6 + i]);
            self.air([5, -i, 7 + i], [6, -i, 9 + i]);
        }
    }

    fn cellar(&mut self) {
        self.air([1, -3, 12], [10, -1, 13]);
        self.air([1, -3, 1], [3, -1, 13]);
        self.air([1, -3, 1], [9, -1, 5]);
        for z in (1..=13).step_by(2) {
            self.stones([1, -3, z], [1, -2, z]);
        }
        for z in (2..=12).step_by(2) {
            self.stones([1, -1, z], [3, -1, z]);
        }
        self.stones([2, -2, 1], [5, -2, 1]);
        self.stones([7, -2, 1], [9, -2, 1]);
        self.stones([6, -3, 1], [6, -3, 1]);
        self.stones([6, -1, 1], [6, -1, 1]);
    }

    /// `createDispenser`: nothing outside the chunk, nor where one already is.
    fn dispenser(&mut self, way: &str, [x, y, z]: [i32; 3]) -> bool {
        let pos = self.piece.world_pos(x, y, z);
        if !self.placing.chunk_box.contains(pos)
            || self.placing.region.block(pos).block() == Block::DISPENSER
        {
            return false;
        }
        self.set(facing(Block::DISPENSER, way), [x, y, z]);
        let loot = Loot {
            table: DISPENSER_LOOT,
            seed: self.placing.random.next_long(),
        };
        self.placing.region.set_loot(pos, loot);
        true
    }

    fn chest(&mut self, local: [i32; 3]) -> bool {
        let chunk_box = self.placing.chunk_box;
        let (region, random) = (&mut *self.placing.region, &mut *self.placing.random);
        self.piece
            .chest(region, chunk_box, random, local, CHEST_LOOT)
    }

    /// The tripwire across the western passage and the dispenser it sets off.
    fn first_trap(&mut self, made: &mut bool) {
        let attached = [("attached", "true")];
        let hook = |way| with(facing(Block::TRIPWIRE_HOOK, way), &attached);
        self.set(hook("east"), [1, -3, 8]);
        self.set(hook("west"), [4, -3, 8]);
        let string = with(wire(Block::TRIPWIRE, ["east", "west"], "true"), &attached);
        self.set(string, [2, -3, 8]);
        self.set(string, [3, -3, 8]);
        let dust = |sides| wire(Block::REDSTONE_WIRE, sides, "side");
        for z in (2..=7).rev() {
            self.set(dust(["north", "south"]), [5, -3, z]);
        }
        self.set(dust(["north", "west"]), [5, -3, 1]);
        self.set(dust(["east", "west"]), [4, -3, 1]);
        self.set(state(Block::MOSSY_COBBLESTONE), [3, -3, 1]);
        if !*made {
            *made = self.dispenser("north", [3, -2, 1]);
        }
        self.set(with(state(Block::VINE), &[("south", "true")]), [3, -2, 2]);
    }

    /// The tripwire before the chest and its dispenser.
    fn second_trap(&mut self, made: &mut bool) {
        let attached = [("attached", "true")];
        let hook = |way| with(facing(Block::TRIPWIRE_HOOK, way), &attached);
        self.set(hook("north"), [7, -3, 1]);
        self.set(hook("south"), [7, -3, 5]);
        let string = with(wire(Block::TRIPWIRE, ["north", "south"], "true"), &attached);
        for z in 2..=4 {
            self.set(string, [7, -3, z]);
        }
        let dust = |sides| wire(Block::REDSTONE_WIRE, sides, "side");
        self.set(dust(["east", "west"]), [8, -3, 6]);
        self.set(dust(["west", "south"]), [9, -3, 6]);
        let rising = [("north", "side"), ("south", "up")];
        self.set(with(state(Block::REDSTONE_WIRE), &rising), [9, -3, 5]);
        self.set(state(Block::MOSSY_COBBLESTONE), [9, -3, 4]);
        self.set(dust(["north", "south"]), [9, -2, 4]);
        if !*made {
            *made = self.dispenser("west", [9, -2, 3]);
        }
        let vine = with(state(Block::VINE), &[("east", "true")]);
        self.set(vine, [8, -1, 3]);
        self.set(vine, [8, -2, 3]);
    }

    /// The two chests, and the levers and pistons which hide the second.
    fn vault(&mut self, made: &mut Made) {
        if !made.main_chest {
            made.main_chest = self.chest([8, -3, 3]);
        }
        let mossy = state(Block::MOSSY_COBBLESTONE);
        for local in [
            [9, -3, 2],
            [8, -3, 1],
            [4, -3, 5],
            [5, -2, 5],
            [5, -1, 5],
            [6, -3, 5],
            [7, -2, 5],
            [7, -1, 5],
            [8, -3, 5],
        ] {
            self.set(mossy, local);
        }
        self.stones([9, -1, 1], [9, -1, 5]);
        self.air([8, -3, 8], [10, -1, 10]);
        for x in 8..=10 {
            self.set(state(Block::CHISELED_STONE_BRICKS), [x, -2, 11]);
        }
        let lever = with(
            state(Block::LEVER),
            &[("facing", "north"), ("face", "wall")],
        );
        for x in 8..=10 {
            self.set(lever, [x, -2, 12]);
        }
        self.stones([8, -3, 8], [8, -3, 10]);
        self.stones([10, -3, 8], [10, -3, 10]);
        self.set(mossy, [10, -2, 9]);
        let along = wire(Block::REDSTONE_WIRE, ["north", "south"], "side");
        self.set(along, [8, -2, 9]);
        self.set(along, [8, -2, 10]);
        let cross = with(along, &[("east", "side"), ("west", "side")]);
        self.set(cross, [10, -1, 9]);
        self.set(facing(Block::STICKY_PISTON, "up"), [9, -2, 8]);
        self.set(facing(Block::STICKY_PISTON, "west"), [10, -2, 8]);
        self.set(facing(Block::STICKY_PISTON, "west"), [10, -1, 8]);
        self.set(facing(Block::REPEATER, "north"), [10, -2, 10]);
        if !made.hidden_chest {
            made.hidden_chest = self.chest([9, -3, 10]);
        }
    }
}
