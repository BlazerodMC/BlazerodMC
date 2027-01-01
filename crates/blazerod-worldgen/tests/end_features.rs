//! The features of the End against vanilla 26.4.1: `xtask/java/FeatureVectors.java end`
//! places vanilla's own over the ground of `ground`. `data/end_features.txt`: the feature,
//! the seed, the origin, whether something was placed, the random number drawn next, how
//! many blocks differ from the ground and their digest.

use std::fmt::Write as _;

use blazerod_data::{Block, BlockState};
use blazerod_nbt::Tag;
use blazerod_world::ChunkPos;
use blazerod_worldgen::{
    feature::Level,
    random::{Random, RandomSource, WorldgenRandom, XoroshiroRandom},
    region::{ProtoChunk, Region},
};
use serde_json::{Value, json};

mod common;
mod features;

const CASES: &str = include_str!("data/end_features.txt");

/// End stone up to 60, with holes and some obsidian, and air above.
fn ground(x: i32, y: i32, z: i32) -> BlockState {
    let [a, b, c] = [x, y, z].map(i64::from);
    let h = a.wrapping_mul(73_428_767) ^ b.wrapping_mul(9_122_713) ^ c.wrapping_mul(42_317_861);
    let v = (h ^ ((h as u64) >> 13) as i64).rem_euclid(97);
    let block = match y {
        61.. if v < 2 => Block::OBSIDIAN,
        61.. => Block::AIR,
        _ if v < 5 => Block::AIR,
        _ if v < 8 => Block::OBSIDIAN,
        _ => Block::END_STONE,
    };
    block.default_state()
}

/// Every block each feature writes and the draws it made, at many seeds and places: on the
/// edges of a chunk, and at the ends of the height.
#[test]
fn the_features_of_the_end_write_what_vanillas_do() {
    let dimension = json!({"settings": "minecraft:end", "min_y": 0, "height": 256});
    let names = [
        "end_island",
        "end_platform",
        "chorus_plant",
        "end_gateway_return",
        "end_gateway_delayed",
    ];
    let listed: Vec<Value> = names
        .iter()
        .map(|name| json!({"feature": format!("minecraft:{name}"), "placement": []}))
        .collect();
    let features = features::load(&dimension, json!([listed])).unwrap();
    assert_eq!(features.unwritten(), [""; 0]);
    assert_eq!(CASES.lines().count(), 130);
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

/// The block entity of a gateway holds where it leads: exactly there for the one back from
/// an island, nowhere yet for the other.
#[test]
fn a_gateway_keeps_its_exit() {
    let dimension = json!({"settings": "minecraft:end", "min_y": 0, "height": 256});
    for (name, exit) in [("return", Some(vec![100, 50, 0])), ("delayed", None)] {
        let feature = format!("minecraft:end_gateway_{name}");
        let listed = json!([[{"feature": feature, "placement": []}]]);
        let features = features::load(&dimension, listed).unwrap();
        let biomes = features::biomes(&features::entries()).len() as u16;
        let air = Block::AIR.default_state();
        let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: i as i32 % 3 - 1,
                z: i as i32 / 3 - 1,
            };
            features::chunk(pos, 0, 256, air, [0, biomes], ground)
        });
        let mut region = Region::new(&mut chunks);
        let source = Random::Xoroshiro(XoroshiroRandom::new(1));
        let mut random = WorldgenRandom::new(source);
        let placed = features.steps()[0][0];
        assert!(
            features
                .kind(placed)
                .place(&mut region, &mut random, [5, 70, 6])
        );
        let held = &chunks[4].block_data[&[5, 70, 6]];
        let (held, _) = blazerod_nbt::read_named(held, 1 << 16).unwrap();
        let text = |text: &str| Tag::String(text.into());
        assert_eq!(held.get("id"), Some(&text("minecraft:end_gateway")));
        assert_eq!(held.get("Age"), Some(&Tag::Long(0)));
        assert_eq!(
            held.get("exit_portal"),
            exit.clone().map(Tag::IntArray).as_ref()
        );
        let exact = exit.map(|_| Tag::Byte(1));
        assert_eq!(held.get("ExactTeleport"), exact.as_ref());
    }
}

/// An exit which is not three numbers, and a missing `exact`, are refused.
#[test]
fn hostile_gateways_are_refused() {
    let base = json!({"type": "minecraft:end_gateway", "exact": true, "exit": [1, 2, 3]});
    assert!(features::with(&[], base.clone()).is_ok());
    for (key, value) in [
        ("exit", json!([1, 2])),
        ("exit", json!([1, 2, 3, 4])),
        ("exit", json!([1, 2, 2_147_483_648_i64])),
        ("exit", json!("there")),
        ("exact", json!(null)),
    ] {
        let mut feature = base.clone();
        feature[key] = value;
        features::refused(&[], feature, "end gateway");
    }
}

/// `exact` says something of an exit only: without one nothing is kept of it.
#[test]
fn an_exact_gateway_without_an_exit_keeps_neither() {
    let bare = json!({"type": "minecraft:end_gateway", "exact": true});
    let listed = json!([[{"feature": bare, "placement": []}]]);
    let dimension = json!({"settings": "minecraft:end", "min_y": 0, "height": 256});
    let features = features::load(&dimension, listed).unwrap();
    let biomes = features::biomes(&features::entries()).len() as u16;
    let air = Block::AIR.default_state();
    let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
        let pos = ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        };
        features::chunk(pos, 0, 256, air, [0, biomes], ground)
    });
    let mut region = Region::new(&mut chunks);
    let source = Random::Xoroshiro(XoroshiroRandom::new(1));
    let mut random = WorldgenRandom::new(source);
    let placed = features.steps()[0][0];
    assert!(
        features
            .kind(placed)
            .place(&mut region, &mut random, [5, 70, 6])
    );
    let held = &chunks[4].block_data[&[5, 70, 6]];
    let (held, _) = blazerod_nbt::read_named(held, 1 << 16).unwrap();
    assert_eq!(held.get("ExactTeleport"), None);
    assert_eq!(held.get("exit_portal"), None);
}
