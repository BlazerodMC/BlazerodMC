//! The features of the Nether against vanilla 26.4.1: `xtask/java/FeatureVectors.java`
//! places vanilla's own over the ground of `ground`. `data/nether_features.txt`: the
//! feature, the seed, the origin, whether something was placed, the random number drawn
//! next, how many blocks differ from the ground and their digest.

use std::fmt::Write as _;

use blazerod_data::{Block, BlockState};
use blazerod_world::ChunkPos;
use blazerod_worldgen::{
    feature::Level,
    random::{Random, RandomSource, WorldgenRandom, XoroshiroRandom},
    region::{ProtoChunk, Region},
};
use serde_json::{Value, json};

mod common;
mod features;

const CASES: &str = include_str!("data/nether_features.txt");

fn ground(x: i32, y: i32, z: i32) -> BlockState {
    let soils = [
        Block::NETHERRACK,
        Block::CRIMSON_NYLIUM,
        Block::WARPED_NYLIUM,
        Block::SOUL_SAND,
    ];
    let odd = [
        Block::LAVA,
        Block::BEDROCK,
        Block::NETHER_BRICKS,
        Block::SOUL_SAND,
        Block::BASALT,
        Block::CHEST,
    ];
    let things = [
        Block::CRIMSON_ROOTS,
        Block::WARPED_FUNGUS,
        Block::OAK_SAPLING,
        Block::OAK_PLANKS,
        Block::GLOWSTONE,
        Block::NETHER_WART_BLOCK,
    ];
    let [a, b, c] = [x, y, z].map(i64::from);
    let h = a.wrapping_mul(73_428_767) ^ b.wrapping_mul(9_122_713) ^ c.wrapping_mul(42_317_861);
    let v = (h ^ ((h as u64) >> 13) as i64).rem_euclid(97) as usize;
    let soil = soils[(x >> 4).rem_euclid(4) as usize];
    let block = match y {
        63 if v < 6 => odd[v],
        63 | 113 => soil,
        ..63 if v < 5 => Block::AIR,
        ..63 if v < 7 => odd[v % 6],
        ..63 => Block::NETHERRACK,
        114.. => Block::AIR,
        64..90 if v < 4 => things[v + y.rem_euclid(3) as usize],
        64..90 => Block::AIR,
        _ if v < 3 => Block::GLOWSTONE,
        _ => Block::NETHERRACK,
    };
    block.default_state()
}

/// Every block each feature writes, whether it says it placed something, and the draws it
/// made, at many seeds and places: blobs from heights above and below their target, and
/// fungi over their own soil and others, some too near the top of the land.
#[test]
fn the_features_of_the_nether_write_what_vanillas_do() {
    let dimension = json!({"settings": "minecraft:nether", "min_y": 0, "height": 256});
    let names = [
        "basalt_blobs",
        "blackstone_blobs",
        "delta",
        "glowstone_extra",
        "crimson_fungus",
        "warped_fungus",
        "crimson_fungus_planted",
        "warped_fungus_planted",
        "large_basalt_columns",
        "small_basalt_columns",
        "basalt_pillar",
        "patch_fire",
        "patch_soul_fire",
    ];
    let listed: Vec<Value> = names
        .iter()
        .map(|name| json!({"feature": format!("minecraft:{name}"), "placement": []}))
        .collect();
    let features = features::load(&dimension, json!([listed])).unwrap();
    assert_eq!(features.unwritten(), [""; 0]);
    let biomes = features::biomes(&features::entries()).len() as u16;
    let air = Block::AIR.default_state();
    for line in CASES.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let index = names.iter().position(|&name| name == words[0]).unwrap();
        let number = |i: usize| words[i].parse::<i64>().unwrap();
        let [x, y, z] = [2, 3, 4].map(|i| number(i) as i32);
        let center = [x >> 4, z >> 4];
        let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: center[0] + i as i32 % 3 - 1,
                z: center[1] + i as i32 / 3 - 1,
            };
            features::chunk(pos, 0, 256, air, [0, biomes], ground)
        });
        let mut region = Region::new(&mut chunks);
        let source = Random::Xoroshiro(XoroshiroRandom::new(number(1)));
        let mut random = WorldgenRandom::new(source);
        let placed = features.steps()[0][index];
        let built = features
            .kind(placed)
            .place(&mut region, &mut random, [x, y, z]);
        let next = random.next_long();
        let mut changed = 0;
        let mut text = String::new();
        for y in 0..256 {
            for z in (center[1] - 1) * 16..(center[1] + 2) * 16 {
                for x in (center[0] - 1) * 16..(center[0] + 2) * 16 {
                    let state = region.block([x, y, z]);
                    if state != ground(x, y, z) {
                        changed += 1;
                        let _ = writeln!(text, "{x} {y} {z} {}", state.id());
                    }
                }
            }
        }
        let digest = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
        let found = format!("{} {} {changed} {digest:016x}", u8::from(built), next);
        assert_eq!(words[5..].join(" "), found, "{line}");
    }
}

/// Values out of the ranges of vanilla's codecs are refused.
#[test]
fn hostile_features_of_the_nether_are_refused() {
    let base = |name: &str| {
        let text = features::entries()["worldgen/feature"][format!("minecraft:{name}")]
            .as_str()
            .unwrap()
            .to_owned();
        serde_json::from_str::<Value>(&text).unwrap()
    };
    let cases = [
        ("basalt_blobs", "radius", json!(-1)),
        ("basalt_blobs", "radius", json!(13)),
        ("delta", "size", json!(17)),
        ("delta", "rim_size", json!(-1)),
        ("glowstone_extra", "attempts", json!(0)),
        ("glowstone_extra", "attempts", json!(3001)),
        ("glowstone_extra", "xz_offset", json!(17)),
        ("glowstone_extra", "y_offset", json!(-17)),
    ];
    for (name, key, value) in cases {
        let mut feature = base(name);
        feature[key] = value;
        features::refused(&[], feature, "invalid");
    }
    for (name, key, value) in [
        ("basalt_blobs", "radius", json!(12)),
        ("delta", "size", json!(16)),
        ("glowstone_extra", "attempts", json!(3000)),
        ("glowstone_extra", "y_offset", json!(-16)),
    ] {
        let mut feature = base(name);
        feature[key] = value;
        assert!(features::with(&[], feature).is_ok(), "{name} {key}");
    }
    // A test whose cost fills 64 bits, tried at each place.
    let mut wanted = json!({"type": "true"});
    for _ in 0..5 {
        wanted = json!({"type": "volume_match", "min": [-16, -16, -16], "max": [16, 16, 16],
            "match": wanted});
    }
    for (name, key) in [
        ("glowstone_extra", "can_replace"),
        ("crimson_fungus", "replaceable_blocks"),
    ] {
        let mut feature = base(name);
        feature[key] = wanted.clone();
        let placed = json!({"type": "sequence",
            "features": [{"feature": feature, "placement": []}]});
        features::refused(&[], placed, "too long");
    }
    let mut unsure = base("crimson_fungus_planted");
    unsure["planted"] = json!("yes");
    features::refused(&[], unsure, "invalid planted");
}

/// No feature of a biome of the Nether is left unwritten, those written in another one
/// included: what is not written is never added to land already made.
#[test]
fn every_feature_of_the_nether_is_written() {
    for biome in [
        "nether_wastes",
        "crimson_forest",
        "warped_forest",
        "soul_sand_valley",
        "basalt_deltas",
    ] {
        let dimension = json!({"settings": "minecraft:nether", "min_y": 0, "height": 256,
            "biome": biome});
        let entries = features::entries();
        let text = &entries["worldgen/biome"][format!("minecraft:{biome}")];
        let listed: Value = serde_json::from_str(text.as_str().unwrap()).unwrap();
        let features = features::load(&dimension, listed["features"].clone()).unwrap();
        assert_eq!(features.unwritten(), [""; 0], "{biome}");
    }
}
