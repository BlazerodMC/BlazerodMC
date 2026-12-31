//! What random worlds meet too seldom: a stem on the floor of the world, and leaves
//! where the mushroom goes.

use std::sync::Arc;

use blazerod_data::Block;
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};

use super::*;
use crate::{
    random::{Random, XoroshiroRandom},
    region::ProtoChunk,
};

fn chunks() -> [ProtoChunk; 9] {
    std::array::from_fn(|i| {
        let pos = ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        };
        let sections = (0..24).map(|_| Arc::new(Section::new(0, 1))).collect();
        ProtoChunk::new(Chunk::new(pos, -64, sections))
    })
}

/// Whether a red mushroom which stands on anything grows at `y`, with `block` above it.
fn grows(y: i32, block: Block) -> bool {
    let mushroom = Mushroom {
        red: true,
        radius: 2,
        cap: StateProvider::Simple(Block::RED_MUSHROOM_BLOCK.default_state()),
        stem: StateProvider::Simple(Block::MUSHROOM_STEM.default_state()),
        on: Predicate::True,
        leaves: tag("minecraft:block", "leaves").unwrap(),
        replaceable: tag("minecraft:block", "replaceable_by_mushrooms").unwrap(),
    };
    let mut chunks = chunks();
    let mut region = Region::new(&mut chunks);
    region.set_block([8, y + 2, 8], block.default_state(), 3);
    let mut random = Random::Xoroshiro(XoroshiroRandom::new(1));
    mushroom.place(&mut region, &mut random, [8, y, 8])
}

#[test]
fn a_huge_mushroom_needs_a_block_of_the_world_under_it() {
    assert!(!grows(-64, Block::AIR));
    assert!(grows(-63, Block::AIR));
}

#[test]
fn a_huge_mushroom_grows_through_leaves_and_nothing_else() {
    assert!(grows(0, Block::OAK_LEAVES));
    assert!(!grows(0, Block::STONE));
}
