//! `SwampHutPiece.postProcess`.

use blazerod_data::{Block, BlockState};
use blazerod_nbt::{Compound, Tag};

use super::{BoundingBox, Piece, PieceKind};
use crate::random::{LegacyRandom, position_seed};
use crate::region::Region;
use crate::structure::entities::uuid;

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
    move_in(piece, region, chunk_box);
}

/// The witch of the hut, which stays however far the players are. The cat which vanilla puts
/// beside it is not there: this server has none.
fn move_in(piece: &mut Piece, region: &mut Region, chunk_box: BoundingBox) {
    let at @ [x, y, z] = piece.world_pos(2, 2, 5);
    let PieceKind::SwampHut { witch, .. } = &mut piece.kind else {
        return;
    };
    if *witch || !chunk_box.contains(at) {
        return;
    }
    *witch = true;
    let pos = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
    let mut saved = Compound::new();
    saved.insert("id", Tag::String("minecraft:witch".into()));
    saved.insert("Pos", Tag::List(pos.map(Tag::Double).to_vec()));
    saved.insert("PersistenceRequired", Tag::Byte(1));
    // Vanilla draws it from a generator of no seed: any unlike the others will do.
    let uuid = uuid(&mut LegacyRandom::new(position_seed(x, y, z)));
    saved.insert("UUID", Tag::IntArray(uuid));
    region.add_entity(at, saved);
}

/// A state of stairs with a property they all have.
fn with(state: BlockState, name: &str, value: &str) -> BlockState {
    state.with_property(name, value).unwrap_or(state)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};

    use super::*;
    use crate::random::{Random, WorldgenRandom};
    use crate::region::ProtoChunk;

    #[test]
    fn a_hut_gets_one_witch_which_stays() {
        let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            let air = Block::AIR.default_state().id();
            let sections = (0..24).map(|_| Arc::new(Section::new(air, 1)));
            ProtoChunk::new(Chunk::new(pos, -64, sections.collect()))
        });
        let random = LegacyRandom::new(1);
        let mut piece = Piece::swamp_hut([0, 0], &mut WorldgenRandom::new(Random::Legacy(random)));
        let chunk_box = BoundingBox {
            min: [-16, -64, -16],
            max: [31, 319, 31],
        };
        let mut region = Region::new(&mut protos);
        place(&mut piece, &mut region, chunk_box);
        place(&mut piece, &mut region, chunk_box);
        let held: Vec<&Compound> = protos.iter().flat_map(|proto| &proto.entities).collect();
        let [witch] = held[..] else {
            panic!("{held:?}");
        };
        assert_eq!(witch.get("PersistenceRequired"), Some(&Tag::Byte(1)));
        let kind = Tag::String("minecraft:witch".into());
        assert_eq!(witch.get("id"), Some(&kind));
        assert!(matches!(
            piece.kind,
            PieceKind::SwampHut { witch: true, .. }
        ));
    }
}
