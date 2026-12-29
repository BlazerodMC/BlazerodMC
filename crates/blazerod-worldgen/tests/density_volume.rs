//! Volume evaluation against `sampleVolume` of vanilla 26.4.1: the digests come from a
//! Java program, outside the repository, which calls it over the same volumes.

use std::path::Path;

use blazerod_worldgen::density::{Output, Registries, Volume};
use serde_json::{Value, json};

mod common;
use common::Digest;

const SETTINGS: [&str; 7] = [
    "minecraft:amplified",
    "minecraft:caves",
    "minecraft:end",
    "minecraft:floating_islands",
    "minecraft:large_biomes",
    "minecraft:nether",
    "minecraft:overworld",
];
const TREES: [&str; 4] = [
    include_str!("data/density_nodes.json"),
    include_str!("data/density_shapes.json"),
    include_str!("data/density_noises.json"),
    include_str!("data/density_upscale.json"),
];
/// One digest per tree, in the order of the files.
const TREE_DIGESTS: &str = include_str!("data/density_volume.txt");

const fn volume(min: [i32; 3], size: [u32; 3]) -> Volume {
    Volume { min, size }
}

/// Across cells and unaligned, aligned on cells, one column, far from the origin, and
/// ending on a corner of every cell.
const VOLUMES: [Volume; 5] = [
    volume([-3, -5, 7], [6, 11, 5]),
    volume([16, -64, -32], [8, 24, 8]),
    volume([-1_234_567, -64, 77], [1, 96, 1]),
    volume([29_999_000, 60, -29_999_000], [5, 1, 9]),
    volume([-4, -8, -4], [9, 17, 9]),
];

/// Whole chunks, as generation asks for them.
const CHUNKS: [Volume; 2] = [
    volume([0, -64, 0], [16, 384, 16]),
    volume([-4096, -64, 8192], [16, 384, 16]),
];

fn entries() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    serde_json::from_str(&text).unwrap()
}

fn registries() -> Registries {
    Registries::from_entries(&entries()).unwrap()
}

fn digest(volumes: &[Volume], fill: impl Fn(Volume) -> Vec<f32>) -> String {
    let mut digest = Digest::new();
    for &volume in volumes {
        let values = fill(volume);
        assert_eq!(values.len(), volume.size.iter().product::<u32>() as usize);
        for value in values {
            digest.add(u64::from(if value.is_nan() {
                f32::NAN.to_bits()
            } else {
                value.to_bits()
            }));
        }
    }
    format!("{:x}", digest.0)
}

#[test]
fn volumes_of_random_trees_match_vanilla() {
    let registries = registries();
    let cases = TREES
        .iter()
        .flat_map(|file| serde_json::from_str::<Vec<Value>>(file).unwrap());
    let mut expected = TREE_DIGESTS.lines();
    let mut wrong = Vec::new();
    for case in cases {
        let settings = case["settings"].as_str().unwrap();
        let seed = case["seed"].as_i64().unwrap();
        let function = registries
            .function(&case["tree"], settings, seed)
            .unwrap_or_else(|e| panic!("{e}: {}", case["tree"]));
        if expected.next() != Some(&digest(&VOLUMES, |v| function.fill(v))) {
            wrong.push(case["tree"].to_string());
        }
    }
    assert_eq!(expected.next(), None);
    let count = wrong.len();
    wrong.sort_by_key(String::len);
    wrong.truncate(5);
    assert!(
        wrong.is_empty(),
        "{count} trees differ, including {wrong:#?}"
    );
}

#[test]
fn a_cache_read_over_two_volumes_is_computed_for_each() {
    let noise = json!({"type": "noise", "noise": "minecraft:cave_cheese",
                       "xz_scale": 1.0, "y_scale": 1.0});
    let upscaled = |input: &Value| {
        let axis = json!({"mode": "interpolate_linear", "cell_size": 4});
        json!({"type": "upscale", "x": axis, "y": axis, "z": axis, "input": input})
    };
    let mut entries = entries();
    let cache = json!({"type": "cache", "input": noise}).to_string();
    entries["worldgen/density_function"]["test:cached"] = cache.into();
    let registries = Registries::from_entries(&entries).unwrap();
    let fill = |tree: &Value| {
        let function = registries.function(tree, "minecraft:overworld", 7).unwrap();
        function.fill(VOLUMES[0])
    };
    let cached = json!("test:cached");
    let both = fill(&json!({"type": "add", "left": upscaled(&cached), "right": cached}));
    let apart = fill(&upscaled(&noise)).into_iter().zip(fill(&noise));
    assert_eq!(both, apart.map(|(a, b)| a + b).collect::<Vec<_>>());
}

/// `NaN` goes through a clamp with two bounds, as `Math.min` and `Math.max` let it.
#[test]
fn a_nan_goes_through_a_clamp() {
    // At x = 0, the gradient is 0, and `0 × (1 / 0)` is `NaN` over a volume.
    let gradient = json!({"type": "gradient", "axis": "x", "from_coordinate": -64,
                          "to_coordinate": 64, "from_value": -1, "to_value": 1});
    let inverse = json!({"type": "reciprocal", "input": gradient});
    let product = json!({"type": "mul", "left": gradient, "right": inverse});
    let clamp = json!({"type": "clamp", "input": product, "min": -0.5, "max": 0.5});
    let function = registries().function(&clamp, "minecraft:overworld", 7);
    let values = function.unwrap().fill(volume([-1, 0, 0], [3, 1, 1]));
    assert_eq!((values[0], values[2]), (0.5, 0.5));
    assert!(values[1].is_nan(), "{values:?}");
}

/// `NaN` is outside every range, and here the only value which is.
#[test]
fn a_range_choice_sends_nan_outside() {
    let gradient = json!({"type": "gradient", "axis": "x", "from_coordinate": -64,
                          "to_coordinate": 64, "from_value": -1, "to_value": 1});
    let inverse = json!({"type": "reciprocal", "input": gradient});
    let product = json!({"type": "mul", "left": gradient, "right": inverse});
    let choice = json!({"type": "range_choice", "input": product, "min_inclusive": -1000,
                        "max_exclusive": 1000, "when_in_range": 1, "when_out_of_range": 2});
    let function = registries().function(&choice, "minecraft:overworld", 7);
    let values = function.unwrap().fill(volume([-1, 0, 0], [3, 1, 1]));
    assert_eq!(values, [1.0, 2.0, 1.0]);
}

#[test]
fn an_operand_read_on_both_sides_counts_twice() {
    let registries = registries();
    let fill = |tree| {
        let function = registries.function(&tree, "minecraft:overworld", 7);
        function.unwrap().fill(volume([-3, 0, 5], [4, 1, 4]))
    };
    let name = "minecraft:overworld/continents";
    let once = fill(json!(name));
    let sum = fill(json!({"type": "add", "left": name, "right": name}));
    let product = fill(json!({"type": "mul", "left": name, "right": name}));
    assert_eq!(sum, once.iter().map(|v| v + v).collect::<Vec<_>>());
    assert_eq!(product, once.iter().map(|v| v * v).collect::<Vec<_>>());
}

/// A volume ending on a corner does not compute the next one (`planUpsample`), which
/// shows when it is infinite: `0 × inf` is not 0.
#[test]
fn an_upscale_does_not_read_past_a_volume_ending_on_a_corner() {
    let gradient = json!({"type": "gradient", "axis": "x", "from_coordinate": 4,
                          "to_coordinate": 8, "from_value": 1, "to_value": 0});
    let axis = json!({"mode": "interpolate_linear", "cell_size": 4});
    let tree = json!({"type": "upscale", "x": axis, "y": axis, "z": axis,
                      "input": {"type": "reciprocal", "input": gradient}});
    let function = registries()
        .function(&tree, "minecraft:overworld", 0)
        .unwrap();
    assert_eq!(function.fill(volume([0, 0, 0], [5, 4, 4])), [1.0; 80]);
}

#[test]
fn router_volumes_match_vanilla() {
    let registries = registries();
    let mut lines = Vec::new();
    for settings in SETTINGS {
        for seed in [0, 1_234_567_890_123_456_789] {
            let router = registries.router(settings, seed).unwrap();
            let mut line = format!("{settings} {seed}");
            for output in Output::ALL {
                line += " ";
                line += &digest(&VOLUMES, |v| router.fill(output, v));
            }
            lines.push(line);
        }
    }
    assert_eq!(lines, ROUTER);
}

/// `cargo test --release -p blazerod-worldgen --test density_volume -- --ignored`
#[test]
#[ignore = "slow in debug"]
fn final_density_of_whole_chunks_matches_vanilla() {
    let registries = registries();
    let mut lines = Vec::new();
    for settings in SETTINGS {
        for seed in [0, 1_234_567_890_123_456_789] {
            let router = registries.router(settings, seed).unwrap();
            let chunks = digest(&CHUNKS, |v| router.fill(Output::FinalDensity, v));
            lines.push(format!("{settings} {seed} {chunks}"));
        }
    }
    assert_eq!(lines, CHUNK_LINES);
}

/// The figures of `docs/PERF.md`:
/// `cargo test --release -p blazerod-worldgen --test density_volume bench -- --ignored --nocapture`
#[test]
#[ignore = "bench"]
fn bench_final_density_of_chunks() {
    let registries = registries();
    for (settings, min_y, height) in [
        ("minecraft:overworld", -64, 384),
        ("minecraft:nether", 0, 128),
        ("minecraft:end", 0, 128),
    ] {
        let router = registries.router(settings, 42).unwrap();
        let chunks = 64;
        let start = std::time::Instant::now();
        for i in 0..chunks {
            let chunk = volume([i % 8 * 16, min_y, i / 8 * 16], [16, height, 16]);
            std::hint::black_box(router.fill(Output::FinalDensity, chunk));
        }
        println!(
            "{settings}: {:?} per chunk",
            start.elapsed() / chunks as u32
        );
    }
}

const ROUTER: &[&str] = &[
    "minecraft:amplified 0 ee0f64450fbd669f 775058b63c60e363 81ecfc5ee4af364f 59af84f7b4f09fda 5a870a640db0b2f7 b11e714c8c3ed 9a48ce250eaae985 1602091c93b73285",
    "minecraft:amplified 1234567890123456789 8102d6c468e9d797 7591245585c2b8a6 43296c8f941422be 8e47da848c69ff18 4b042b7228f0f358 cad9483ce09059d6 cb59a9a8c3566985 82735ffc863ebe74",
    "minecraft:caves 0 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 382cc7985d72d280",
    "minecraft:caves 1234567890123456789 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 f9fe9028a6247129",
    "minecraft:end 0 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 d9aeee6adb97d025 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 8c137ac80d451096",
    "minecraft:end 1234567890123456789 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 357ee313f64ebdbb a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 84787836a838c168",
    "minecraft:floating_islands 0 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 3fa31231596f94ca",
    "minecraft:floating_islands 1234567890123456789 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 e08403e83480e201",
    "minecraft:large_biomes 0 9c17b65321c0bdce 99538322ca72411b 259aa39b7f1431b1 154e4022d31ac02c 4d23ac24681f217d b11e714c8c3ed a7b0d376e8bbe985 28eb689815b91bad",
    "minecraft:large_biomes 1234567890123456789 9deae359050ea112 98c61c41fc99102b ac4bc7154dabb128 591bcc7b1a5ba097 f3a69533b4e0aee cad9483ce09059d6 13ab59bf5636e985 539cdb942f7ac57f",
    "minecraft:nether 0 f70fa3f39a38fb9d a65da4f8881b6397 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a3e7cf344cde0b50",
    "minecraft:nether 1234567890123456789 fa259509c8b1e73d ac4ce7cff35e76bc a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 a10b780e9654e985 2004ffa5f8909e29",
    "minecraft:overworld 0 ee0f64450fbd669f 775058b63c60e363 81ecfc5ee4af364f 59af84f7b4f09fda b0db7f2d6c3d7b6b b11e714c8c3ed f47eb037b502e985 3899f1a7c66e435d",
    "minecraft:overworld 1234567890123456789 8102d6c468e9d797 7591245585c2b8a6 43296c8f941422be 8e47da848c69ff18 b275e1bd7c62baa5 cad9483ce09059d6 3254d3390ee8a985 fd95fb78a33deff2",
];
const CHUNK_LINES: &[&str] = &[
    "minecraft:amplified 0 a9e6820a86621798",
    "minecraft:amplified 1234567890123456789 fccc7a032e1f11db",
    "minecraft:caves 0 49850c9652a01edc",
    "minecraft:caves 1234567890123456789 e43e99b41525598",
    "minecraft:end 0 fbef20051ed4cf40",
    "minecraft:end 1234567890123456789 cf0adf2801a074da",
    "minecraft:floating_islands 0 b3ac5d6cc5251997",
    "minecraft:floating_islands 1234567890123456789 c211072630455839",
    "minecraft:large_biomes 0 725867aa7fe3a8a8",
    "minecraft:large_biomes 1234567890123456789 571d1b795753e26",
    "minecraft:nether 0 d9412431c05f6e1",
    "minecraft:nether 1234567890123456789 af543845df853b0a",
    "minecraft:overworld 0 f79dc0008e1e46c7",
    "minecraft:overworld 1234567890123456789 5ed542e6baf2d8cc",
];
