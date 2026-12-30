//! The ends of a support in a column of our own, which the mineshafts of
//! `tests/mineshaft.rs` do not reach: where `fillPillarDownOrChainUp` of vanilla stops.

use std::sync::Arc;

use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};

use super::*;
use crate::{
    random::{LegacyRandom, Random},
    region::ProtoChunk,
};

const AT: [i32; 3] = [8, 100, 8];

/// A support at height `y` in a chunk of air with these blocks above and below it: what
/// the column holds afterwards, from a height to another.
fn column(y: i32, given: &[(i32, Block)], from: i32, to: i32) -> Vec<Block> {
    let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
        let pos = ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        };
        let sections = (0..24).map(|_| Arc::new(Section::new(0, 1)));
        ProtoChunk::new(Chunk::new(pos, -64, sections.collect()))
    });
    let mut region = Region::new(&mut protos);
    let [x, _, z] = AT;
    for &(y, block) in given {
        region.set_block([x, y, z], block.default_state(), FLAGS);
    }
    let bounds = BoundingBox { min: AT, max: AT };
    let piece = Piece {
        kind: crate::structure::PieceKind::BuriedTreasure,
        bounds,
        facing: None,
        gen_depth: 0,
        height_position: -1,
    };
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
    let mut work = Work {
        piece: &piece,
        wood: wood(false),
        chunk_box: region.writable_box(),
        region: &mut region,
        random: &mut random,
    };
    work.pillar([x, y, z]);
    (from..=to)
        .map(|y| region.block([x, y, z]).block())
        .collect()
}

#[test]
fn a_pillar_reaches_ground_twenty_one_blocks_down_and_no_further() {
    let found = column(100, &[(79, Block::STONE)], 80, 99);
    assert_eq!(found, [Block::OAK_LOG; 20]);
    let found = column(100, &[(78, Block::STONE)], 79, 99);
    assert_eq!(found, [Block::AIR; 21]);
}

#[test]
fn a_chain_reaches_a_ceiling_fifty_one_blocks_up_and_no_further() {
    let found = column(100, &[(151, Block::STONE)], 101, 150);
    assert_eq!(found[0], Block::OAK_FENCE);
    assert_eq!(found[1..], [Block::IRON_CHAIN; 49]);
    let found = column(100, &[(152, Block::STONE)], 101, 151);
    assert_eq!(found, [Block::AIR; 51]);
}

/// Lava ends the search downwards, ground under it or not; a chain goes up through it.
#[test]
fn lava_holds_no_pillar() {
    let given = [(95, Block::STONE), (97, Block::LAVA)];
    let found = column(100, &given, 96, 99);
    assert_eq!(found, [Block::AIR, Block::LAVA, Block::AIR, Block::AIR]);
    let given = [(105, Block::STONE), (103, Block::LAVA)];
    let found = column(100, &given, 101, 104);
    let chain = Block::IRON_CHAIN;
    assert_eq!(found, [Block::OAK_FENCE, chain, chain, chain]);
}

/// The bottom of the world is one block above its lowest, and a fence gate holds no
/// chain.
#[test]
fn a_support_stops_at_the_bottom_of_the_world_and_under_no_fence_gate() {
    let found = column(-60, &[(-64, Block::STONE)], -63, -61);
    assert_eq!(found, [Block::AIR; 3]);
    let found = column(-60, &[(-63, Block::STONE)], -62, -61);
    assert_eq!(found, [Block::OAK_LOG; 2]);
    let found = column(100, &[(104, Block::OAK_FENCE_GATE)], 101, 103);
    assert_eq!(found, [Block::AIR; 3]);
}
