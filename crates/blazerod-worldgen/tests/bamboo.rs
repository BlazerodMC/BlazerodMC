//! `bamboo`, `vines` and `spring_feature` against vanilla 26.4.1: `data/bamboo.json`
//! comes from the same Java program as `data/plant.json` (see `plant.rs`), over the
//! same made-up terrain.

mod common;
mod features;

use std::sync::Arc;

use blazerod_data::Block;
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
use blazerod_worldgen::{
    feature::Level,
    random::{Random, XoroshiroRandom},
    region::{ProtoChunk, Region},
};
use features::{refused, with};
use serde_json::json;

/// The same stalks, podzol, vines, sources and ticks as vanilla, case by case.
#[test]
fn bamboo_vines_and_springs_match_vanilla() {
    features::places_as_vanilla("bamboo");
}

/// Between two walls, the side which `Direction` lists first: west before east.
#[test]
fn a_vine_takes_the_first_side_which_holds() {
    let features = with(&[], json!({"type": "vines"})).unwrap();
    let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
        let pos = ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        };
        let sections = (0..4).map(|_| Arc::new(Section::new(0, 1))).collect();
        ProtoChunk::new(Chunk::new(pos, 0, sections))
    });
    let mut region = Region::new(&mut chunks);
    for x in [7, 9] {
        region.set_block([x, 20, 8], Block::STONE.default_state(), 2);
    }
    let mut random = Random::Xoroshiro(XoroshiroRandom::new(1));
    let kind = features.kind(features.steps()[0][0]);
    assert!(kind.place(&mut region, &mut random, [8, 20, 8]));
    let vine = Block::VINE.default_state();
    assert_eq!(
        Some(region.block([8, 20, 8])),
        vine.with_property("west", "true")
    );
}

/// Numbers and states out of what vanilla reads are refused.
#[test]
fn hostile_bamboo_and_springs_are_refused() {
    for probability in [json!(1.5), json!(-0.1), json!("1")] {
        let bamboo = json!({"type": "bamboo", "probability": probability});
        refused(&[], bamboo, "invalid probability");
    }
    let spring = |key: &str, value: serde_json::Value| {
        let mut spring = json!({"type": "spring_feature", "state": {"id": "minecraft:water"},
            "valid_blocks": "minecraft:stone"});
        spring[key] = value;
        spring
    };
    refused(
        &[],
        spring("state", json!({"id": "minecraft:empty"})),
        "invalid state",
    );
    refused(
        &[],
        spring("rock_count", json!("four")),
        "invalid rock_count",
    );
    refused(
        &[],
        spring("valid_blocks", json!("minecraft:nothing")),
        "unknown entry",
    );
}
