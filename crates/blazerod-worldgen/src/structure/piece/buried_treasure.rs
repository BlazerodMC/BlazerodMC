//! `BuriedTreasurePieces`: one chest, sunk to the first stone under the floor of the sea
//! or of a beach, and covered on the sides where it would show.

use blazerod_data::{Block, BlockState};

use super::{BoundingBox, Piece, Placing};
use crate::{
    feature::{Heightmap, Level},
    region::Region,
};

/// `Block.UPDATE_ALL`, the flags of `setBlockAndUpdate`: the neighbours and the clients.
const UPDATE_ALL: u32 = 3;

/// What the chest is sunk onto.
const ROCK: [Block; 5] = [
    Block::SANDSTONE,
    Block::STONE,
    Block::ANDESITE,
    Block::GRANITE,
    Block::DIORITE,
];

/// The offsets of `Direction.values()`, in their order.
const AROUND: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];

/// Air, water or lava: what a side of the chest is covered against.
fn open(state: BlockState) -> bool {
    state.air() || [Block::WATER, Block::LAVA].contains(&state.block())
}

/// `postProcess`. The piece moves to where it put its chest; with no rock below, it
/// writes nothing.
pub(super) fn place(piece: &mut Piece, placing: &mut Placing) {
    let [x, _, z] = piece.bounds.min;
    let region = &mut *placing.region;
    let floor = region.height(Heightmap::OceanFloorWg, x, z);
    // The highest place, from the floor under the water down, which rests on rock.
    let on_rock = |&y: &i32| ROCK.contains(&region.block([x, y - 1, z]).block());
    let Some(y) = (region.min_y() + 1..=floor).rev().find(on_rock) else {
        return;
    };
    let pos = [x, y, z];
    cover(region, pos);
    piece.bounds = BoundingBox { min: pos, max: pos };
    let table = "minecraft:chests/buried_treasure";
    piece.chest_at(region, placing.chunk_box, placing.random, pos, table);
}

/// Fills the open sides of the place of the chest.
fn cover(region: &mut Region, [x, y, z]: [i32; 3]) {
    let rock = region.block([x, y - 1, z]);
    let here = region.block([x, y, z]);
    let filling = if open(here) {
        Block::SAND.default_state()
    } else {
        here
    };
    for [dx, dy, dz] in AROUND {
        let [side_x, side_y, side_z] = [x + dx, y + dy, z + dz];
        if !open(region.block([side_x, side_y, side_z])) {
            continue;
        }
        // Sand would fall from a side with nothing under it, save the one on the chest.
        let unsupported = dy != 1 && open(region.block([side_x, side_y - 1, side_z]));
        let state = if unsupported { rock } else { filling };
        region.set_block([side_x, side_y, side_z], state, UPDATE_ALL);
    }
}
