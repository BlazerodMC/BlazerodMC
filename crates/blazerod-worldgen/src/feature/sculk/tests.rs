//! What random worlds meet too seldom: a charge whose block was taken from under it,
//! and the numbers of its decay.

use std::sync::Arc;

use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
use serde_json::json;

use super::*;
use crate::{
    random::{Random, XoroshiroRandom},
    region::ProtoChunk,
};

const AT: [i32; 3] = [8, 0, 8];
const BELOW: [i32; 3] = [8, -1, 8];
const ABOVE: [i32; 3] = [8, 1, 8];

fn patch() -> SculkPatch {
    SculkPatch::from_json(&json!({"charge_count": 1, "amount_per_charge": 500,
        "spread_attempts": 1, "growth_rounds": 0, "spread_rounds": 1}))
    .unwrap()
}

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

fn random(seed: i64) -> Random {
    Random::Xoroshiro(XoroshiroRandom::new(seed))
}

fn charge(amount: i32, decay_delay: u8, facings: Option<u8>) -> Charge {
    Charge {
        pos: AT,
        charge: amount,
        decay_delay,
        update_delay: 0,
        facings,
    }
}

#[test]
fn a_charge_off_sculk_lives_only_while_its_delay_lasts() {
    for (delay, pos, left) in [(1, BELOW, 7), (0, AT, 0)] {
        let mut chunks = chunks();
        let mut region = Region::new(&mut chunks);
        region.set_block(BELOW, Block::SCULK.default_state(), 3);
        let mut charge = charge(7, delay, None);
        patch().update(&mut region, &mut random(1), AT, &mut charge, false);
        assert_eq!((charge.pos, charge.charge), (pos, left), "delay {delay}");
    }
}

/// The vein a charge was on is laid again only in air or in a source, with the faces
/// which still have something to hold them.
#[test]
fn a_vein_grows_back_only_where_there_is_room_and_something_to_hold() {
    let both = 1 << 0 | 1 << 1;
    for (there, laid) in [(Block::AIR, true), (Block::SCULK_SENSOR, false)] {
        let mut chunks = chunks();
        let mut region = Region::new(&mut chunks);
        region.set_block(BELOW, Block::STONE.default_state(), 3);
        region.set_block(AT, there.default_state(), 3);
        let charge = charge(1, 0, Some(both));
        let state = region.block(AT);
        assert_eq!(patch().spread_vein(&mut region, &charge, state), laid);
        let now = region.block(AT);
        assert_eq!(now.block() == Block::SCULK_VEIN, laid);
        // Nothing above: that face does not come back.
        assert_eq!(faces(now), u8::from(laid));
    }
}

/// Far from the origin and with no room to grow, one draw in ten takes a share of the
/// charge which grows with the square of the distance.
#[test]
fn a_charge_far_from_its_origin_decays_by_its_distance() {
    let seed = (0..10_000).find(|&seed| {
        let mut random = random(seed);
        random.next_int_bounded(DECAY_RATE) == 0 && random.next_int_bounded(EXTRA_DECAY_RATE) == 0
    });
    let seed = seed.unwrap();
    let mut chunks = chunks();
    let mut region = Region::new(&mut chunks);
    region.set_block(ABOVE, Block::STONE.default_state(), 3);
    // Beyond the first block 10 of the 23 are gone: 100 / 529 of half of the charge.
    for (distance, left) in [(11, 453), (40, 250), (1, 499), (0, 499)] {
        let origin = [AT[0] - distance, AT[1], AT[2]];
        let charge = charge(500, 1, None);
        let grown = patch().grow(&mut region, &mut random(seed), origin, &charge);
        assert_eq!(grown, left, "distance {distance}");
    }
}
