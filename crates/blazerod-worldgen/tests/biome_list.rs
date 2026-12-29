//! The multi-noise parameter lists and their search against vanilla 26.4.1: the digests
//! come from a Java program, outside the repository, which gives the same targets in the
//! same order to `Climate.ParameterList.findValue`.

use std::path::Path;

use blazerod_worldgen::{
    biome::{ParameterList, Target},
    density::Registries,
};
use serde_json::{Value, json};

mod common;
use common::Digest;

const CASES: &str = include_str!("data/biome_list.json");

/// Values where ranges start and end: there, several entries are as close.
const EDGES: [i64; 31] = [
    -12000, -10500, -10000, -7800, -4550, -4500, -3750, -3500, -2666, -2225, -1900, -1500, -1100,
    -1000, -500, 0, 300, 500, 1000, 2000, 2666, 3000, 3750, 4500, 5500, 5666, 7666, 9000, 9333,
    10000, 11000,
];

fn registries() -> Registries {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    Registries::from_entries(&serde_json::from_str(&text).unwrap()).unwrap()
}

/// SplitMix64, as in the Java program.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

fn hash(text: &str) -> u64 {
    let mut digest = Digest::new();
    text.bytes().for_each(|b| digest.add(u64::from(b)));
    digest.0
}

/// The answers of one search to the targets of a case.
/// Targets are within `span` of zero where given, else anywhere.
fn digest(list: &ParameterList, seed: i64, queries: u64, span: usize) -> u64 {
    let mut random = Random(seed as u64);
    let mut search = list.search();
    let mut target: Target = [0; 6];
    let mut digest = Digest::new();
    for query in 0..queries {
        // Sometimes the same place again, or one value away: the last answer decides.
        let kind = random.below(8);
        if kind > 1 || query == 0 {
            for value in &mut target {
                *value = if span > 0 {
                    random.below(2 * span + 1) as i64 - span as i64
                } else if random.below(2) == 0 {
                    random.below(24001) as i64 - 12000
                } else {
                    EDGES[random.below(EDGES.len())] + random.below(3) as i64 - 1
                };
            }
        } else if kind == 1 {
            let axis = random.below(6);
            target[axis] += random.below(3) as i64 - 1;
        }
        let biome = search.find(&target);
        digest.add(hash(&list.biomes()[usize::from(biome)]));
    }
    digest.0
}

#[test]
fn searches_give_the_answers_of_vanilla() {
    let registries = registries();
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    assert!(cases.len() > 5, "{} cases", cases.len());
    for case in &cases {
        let list = ParameterList::from_source(&registries, case).unwrap();
        let number = |key: &str| case[key].as_i64().unwrap();
        let span = case["span"].as_u64().unwrap_or(0) as usize;
        let answers = digest(&list, number("seed"), number("queries") as u64, span);
        let expected = case["digest"].as_str().unwrap();
        assert_eq!(format!("{answers:x}"), expected, "seed {}", number("seed"));
    }
}

#[test]
fn huge_targets_wrap_around_as_long_does() {
    let registries = registries();
    let preset = json!({"preset": "overworld"});
    let list = ParameterList::from_source(&registries, &preset).unwrap();
    assert!(list.biomes().len() > 50);
    let mut search = list.search();
    for value in [i64::MAX, i64::MIN, i64::from(u32::MAX) << 8] {
        let biome = search.find(&[value; 6]);
        assert!(usize::from(biome) < list.biomes().len());
    }
}

#[test]
fn lists_which_vanilla_refuses_are_refused() {
    let registries = registries();
    let entry = |biome: &str, temperature: Value, offset: f64| {
        json!({"biome": biome, "parameters": {
            "temperature": temperature, "humidity": 0, "continentalness": 0, "erosion": 0,
            "depth": 0, "weirdness": 0, "offset": offset,
        }})
    };
    let refused = [
        ("biomes or preset missing", json!({})),
        ("unknown parameter list", json!({"preset": "nope"})),
        ("no biome", json!({"biomes": []})),
        (
            "invalid temperature",
            json!({"biomes": [entry("a", json!([1, -1]), 0.0)]}),
        ),
        (
            "invalid temperature",
            json!({"biomes": [entry("a", json!(2.5), 0.0)]}),
        ),
        (
            "invalid offset",
            json!({"biomes": [entry("a", json!(0), -0.5)]}),
        ),
        (
            "entries 0 and 1 overlap",
            json!({"biomes": [entry("a", json!(0), 0.0), entry("b", json!(0), 0.0)]}),
        ),
    ];
    for (expected, source) in refused {
        let error = ParameterList::from_source(&registries, &source).unwrap_err();
        assert!(error.to_string().contains(expected), "{expected}: {error}");
    }
    // The same biome may overlap itself, and another one with another offset.
    let accepted = json!({"biomes": [
        entry("a", json!(0), 0.0), entry("a", json!(0), 0.0), entry("b", json!(0), 0.1),
    ]});
    assert!(ParameterList::from_source(&registries, &accepted).is_ok());
}
