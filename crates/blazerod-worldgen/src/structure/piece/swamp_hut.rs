//! `SwampHutPiece.postProcess`.

use blazerod_data::{Block, BlockState};

use super::{BoundingBox, Piece};
use crate::region::Region;

pub(super) fn place(piece: &mut Piece, region: &mut Region, chunk_box: BoundingBox) {
    if !piece.settle_on_average(region, chunk_box) {
        return;
    }
    let state = |block: Block| block.default_state();
    let planks = state(Block::SPRUCE_PLANKS);
    for (from, to) in [
        ([1, 1, 1], [5, 1, 7]),
        ([1, 4, 2], [5, 4, 7]),
        ([2, 1, 0], [4, 1, 0]),
        ([2, 2, 2], [3, 3, 2]),
        ([1, 2, 3], [1, 3, 6]),
        ([5, 2, 3], [5, 3, 6]),
        ([2, 2, 7], [4, 3, 7]),
    ] {
        piece.fill(region, chunk_box, planks, from, to);
    }
    let log = state(Block::OAK_LOG);
    for [x, z] in [[1, 2], [5, 2], [1, 7], [5, 7]] {
        piece.fill(region, chunk_box, log, [x, 0, z], [x, 3, z]);
    }
    let fence = state(Block::OAK_FENCE);
    let air = state(Block::AIR);
    for (state, pos) in [
        (fence, [2, 3, 2]),
        (fence, [3, 3, 7]),
        (air, [1, 3, 4]),
        (air, [5, 3, 4]),
        (air, [5, 3, 5]),
        (state(Block::POTTED_RED_MUSHROOM), [1, 3, 5]),
        (state(Block::CRAFTING_TABLE), [3, 2, 6]),
        (state(Block::CAULDRON), [4, 2, 6]),
        (fence, [1, 2, 1]),
        (fence, [5, 2, 1]),
    ] {
        piece.block(region, chunk_box, state, pos);
    }
    let [north, east, west, south] = ["north", "east", "west", "south"]
        .map(|facing| with(state(Block::SPRUCE_STAIRS), "facing", facing));
    for (state, from, to) in [
        (north, [0, 4, 1], [6, 4, 1]),
        (east, [0, 4, 2], [0, 4, 7]),
        (west, [6, 4, 2], [6, 4, 7]),
        (south, [0, 4, 8], [6, 4, 8]),
    ] {
        piece.fill(region, chunk_box, state, from, to);
    }
    for (state, shape, pos) in [
        (north, "outer_right", [0, 4, 1]),
        (north, "outer_left", [6, 4, 1]),
        (south, "outer_left", [0, 4, 8]),
        (south, "outer_right", [6, 4, 8]),
    ] {
        piece.block(region, chunk_box, with(state, "shape", shape), pos);
    }
    for z in [2, 7] {
        for x in [1, 5] {
            piece.fill_column_down(region, chunk_box, log, [x, -1, z]);
        }
    }
}

/// A state of stairs with a property they all have.
fn with(state: BlockState, name: &str, value: &str) -> BlockState {
    state.with_property(name, value).unwrap_or(state)
}
