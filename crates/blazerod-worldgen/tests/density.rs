//! Our density functions against those of vanilla 26.4.1: the digests come from a Java
//! program, outside the repository, which calls `RandomState.sampleBlockValueUncached` at
//! the same blocks, with the same seeds and the same `worldgen` files.

use std::path::Path;

use blazerod_worldgen::density::{Output, Registries};
use serde_json::{Value, json};

mod common;
use common::{Digest, mix};

/// The seven noise settings of vanilla.
const SETTINGS: [&str; 7] = [
    "minecraft:amplified",
    "minecraft:caves",
    "minecraft:end",
    "minecraft:floating_islands",
    "minecraft:large_biomes",
    "minecraft:nether",
    "minecraft:overworld",
];
const AQUIFERS: [&str; 6] = [
    "barrier",
    "exclusion",
    "fluid_level_floodedness",
    "fluid_level_spread",
    "lava",
    "surface_level",
];
const TREES: [&str; 4] = [
    include_str!("data/density_nodes.json"),
    include_str!("data/density_shapes.json"),
    include_str!("data/density_noises.json"),
    include_str!("data/density_upscale.json"),
];
/// The blocks per random tree.
const TREE_POINTS: u64 = 256;

fn entries() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    serde_json::from_str(&text).unwrap()
}

fn registries() -> Registries {
    Registries::from_entries(&entries()).unwrap()
}

fn within(i: u64, low: i64, high: i64) -> i32 {
    (low + (mix(i) % (high - low + 1) as u64) as i64) as i32
}

/// Near the origin, far, very far, and on cell corners.
fn point(i: u64) -> [i32; 3] {
    let class = i % 4;
    let r = match class {
        1 => 100_000,
        2 => 30_000_000,
        _ => 512,
    };
    let (low, high) = if class == 2 {
        (-2000, 2000)
    } else {
        (-96, 351)
    };
    let point = [
        within(3 * i, -r, r),
        within(3 * i + 1, low, high),
        within(3 * i + 2, -r, r),
    ];
    if class == 3 {
        point.map(|c| c & !15)
    } else {
        point
    }
}

fn sample(digest: &mut Digest, points: u64, f: impl Fn(i32, i32, i32) -> f32) {
    for i in 0..points {
        let [x, y, z] = point(i);
        let value = f(x, y, z);
        digest.add(u64::from(if value.is_nan() {
            f32::NAN.to_bits()
        } else {
            value.to_bits()
        }));
    }
}

/// One line per setting and seed: the eight router outputs, then the aquifer functions
/// and all the named functions together.
fn lines(points: u64, seeds: &[i64]) -> Vec<String> {
    let entries = entries();
    let registries = Registries::from_entries(&entries).unwrap();
    let text = |registry: &str, name: &str| -> Value {
        serde_json::from_str(entries[registry][name].as_str().unwrap()).unwrap()
    };
    let mut names: Vec<String> = entries["worldgen/density_function"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    names.sort();
    let mut lines = Vec::new();
    for settings in SETTINGS {
        let json = text("worldgen/noise_settings", settings);
        for &seed in seeds {
            let router = registries.router(settings, seed).unwrap();
            let mut line = format!("{settings} {seed}");
            for output in Output::ALL {
                let mut digest = Digest::new();
                sample(&mut digest, points, |x, y, z| {
                    router.sample(output, x, y, z)
                });
                line += &format!(" {:x}", digest.0);
            }
            let mut digest = Digest::new();
            let aquifers = json.get("aquifers").into_iter();
            let mut add = |function: &Value, points| {
                let function = registries.function(function, settings, seed).unwrap();
                sample(&mut digest, points, |x, y, z| function.sample(x, y, z));
            };
            for aquifer in aquifers {
                for key in AQUIFERS {
                    add(&aquifer[key], points / 8);
                }
            }
            for name in &names {
                let name = if name.contains(':') {
                    name.clone()
                } else {
                    format!("minecraft:{name}")
                };
                add(&json!(name), points / 32);
            }
            line += &format!(" {:x}", digest.0);
            lines.push(line);
        }
    }
    lines
}

#[test]
fn router_outputs_match_vanilla() {
    assert_eq!(lines(256, &[0, 1_234_567_890_123_456_789]), SHORT);
}

/// `cargo test --release -p blazerod-worldgen --test density -- --ignored`
#[test]
#[ignore = "slow in debug"]
fn router_outputs_match_vanilla_at_length() {
    assert_eq!(lines(20_000, &[0, -1, 42, 1_234_567_890_123_456_789]), LONG);
}

#[test]
fn every_function_type_matches_vanilla_on_random_trees() {
    let registries = registries();
    let mut wrong = Vec::new();
    let cases = TREES
        .iter()
        .flat_map(|file| serde_json::from_str::<Vec<Value>>(file).unwrap());
    for case in cases {
        let settings = case["settings"].as_str().unwrap();
        let seed = case["seed"].as_i64().unwrap();
        let function = registries
            .function(&case["tree"], settings, seed)
            .unwrap_or_else(|e| panic!("{e}: {}", case["tree"]));
        let mut digest = Digest::new();
        sample(&mut digest, TREE_POINTS, |x, y, z| function.sample(x, y, z));
        if case["digest"].as_str() != Some(&format!("{:x}", digest.0)) {
            wrong.push(case["tree"].to_string());
        }
    }
    let count = wrong.len();
    wrong.sort_by_key(String::len);
    wrong.truncate(5);
    assert!(
        wrong.is_empty(),
        "{count} trees differ, including {wrong:#?}"
    );
}

const SHORT: &[&str] = &[
    "minecraft:amplified 0 14deba579cee15bf a5b8093bb0dc488e 6455811acae7a329 839ba04796e5f932 d12a0bd527ce8724 445b1d729fdd6a1c e52f9fe02d760725 46d228e79fe744bf c25a803a050ac6cb",
    "minecraft:amplified 1234567890123456789 22772adf149a4d54 9ba3ecb69dc13801 a83596d27ce5fe0b 4117026961134834 76a725d8aef25ba9 1ad1a517ef6f6e08 c969d62496e79f25 668d74dece7007 63a31b1727d0cbf0",
    "minecraft:caves 0 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 47e305b12b408b6e e1c284b84a7527cf",
    "minecraft:caves 1234567890123456789 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 fec679d6d73f382f 2eed720f5cb62137",
    "minecraft:end 0 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 8dec434f60a20417 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 375e29c34a61ef8f e1c284b84a7527cf",
    "minecraft:end 1234567890123456789 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 27b7140c49df2483 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 42e1cdbe76509e32 2eed720f5cb62137",
    "minecraft:floating_islands 0 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 686c5e0c50fa1dbc e1c284b84a7527cf",
    "minecraft:floating_islands 1234567890123456789 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 c0d82fca88361dac 2eed720f5cb62137",
    "minecraft:large_biomes 0 8ae7a08d46c81a32 95445f3dfc7a4656 702a6f1129790747 1d2e372107dbf8d7 3e7015ce221d80bc 445b1d729fdd6a1c 4d385f0c60715725 3d4f140ad8330eba fc0f370caad18d63",
    "minecraft:large_biomes 1234567890123456789 e6afe3b9bbcca1a3 bfa2d423da75c969 4fdca74aef63f8f8 d2b8621a903a29d9 710341199ed94334 1ad1a517ef6f6e08 8a319607bd8e3725 56bbb85d2c7ea545 f8a8ae519906c02e",
    "minecraft:nether 0 95ac87e02ca6bb4c 380434a3172234c6 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 c88b66ce18cb13e9 e1c284b84a7527cf",
    "minecraft:nether 1234567890123456789 33d3f665b3537a9f 3c53cf5ed7d3ed90 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 d80ac658736bb725 67585f35f1df3f0c 2eed720f5cb62137",
    "minecraft:overworld 0 14deba579cee15bf a5b8093bb0dc488e 6455811acae7a329 839ba04796e5f932 4164719e649fd8b6 445b1d729fdd6a1c 37dd320eb3fc9725 5e8518572f4216c1 5d6e782f457ac6cb",
    "minecraft:overworld 1234567890123456789 22772adf149a4d54 9ba3ecb69dc13801 a83596d27ce5fe0b 4117026961134834 51e7566aa58e74ea 1ad1a517ef6f6e08 c882e0e0a1e2ef25 ef1d00ca482824b6 660b8247b910cbf0",
];
const LONG: &[&str] = &[
    "minecraft:amplified 0 62f895aa03ba5c9a 6df37a12f42c5fed 4ced951ef6ffd7e0 ac3e3b744a18272 eb617d6713a3f274 d3951459d53a3144 972f54f497fa9a5 e3b43cd974373be8 1a848ffd685c431d",
    "minecraft:amplified -1 bc51f1725dbcdbaa 11e891069ea4a9 4e6f1148260df2c3 c4221553685ac736 9ec5d65194e2aeef b28c15ff9b5f91ab f721293ec0f135a5 f40deebb75aa2c63 d82d3ede4b6f1ddf",
    "minecraft:amplified 42 8e6d40cd7909d428 a4dcc5cbd83d84fd 9365eb777dfccd9c c44be3422c0e5043 3d6798b1cc3c1b69 f59aa347f1357113 e333ffd28971c9a5 23dceb869ab97ed1 c7ef357f80c3b6b3",
    "minecraft:amplified 1234567890123456789 d79f91cb529ad3a5 87c1488ceef875ac 4a8dc864c0233545 d79735a7d35494a8 3f4f834c88327aa8 f99ca1efe686331e c291ba3d12b38da5 12b5dac6589bb1e6 b1db002a93644816",
    "minecraft:caves 0 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 34e1ce57b4f2b80e b52e1237366a41a1",
    "minecraft:caves -1 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 94accb9f15e3b817 b04723bba618b163",
    "minecraft:caves 42 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 d37a50e91bd63b27 1b09426c6b87c39f",
    "minecraft:caves 1234567890123456789 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 a878eee8b4d2ce7d 446321d5fba7e0b7",
    "minecraft:end 0 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 d5619ed54a2a7788 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 c637073014649cc3 b52e1237366a41a1",
    "minecraft:end -1 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 795e6c6c241a79a3 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 30496bb7e8e5caf5 b04723bba618b163",
    "minecraft:end 42 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ede0bf691dc19d35 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 6ceb05abb15ec3ba 1b09426c6b87c39f",
    "minecraft:end 1234567890123456789 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 4f7abbf342783f18 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 9a390b1cce19829a 446321d5fba7e0b7",
    "minecraft:floating_islands 0 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 7f3a19a6da34cbeb b52e1237366a41a1",
    "minecraft:floating_islands -1 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 91a52a8ddc00c275 b04723bba618b163",
    "minecraft:floating_islands 42 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 366458abcff2f888 1b09426c6b87c39f",
    "minecraft:floating_islands 1234567890123456789 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 95090dc1e97f450f 446321d5fba7e0b7",
    "minecraft:large_biomes 0 38f21e5156df71dd caecb79d36cbd735 1f5b6ad2a62bb92c 19f22a0790dd25f7 901da6d9c6f5bd4e d3951459d53a3144 fe2840c83b49f5a5 27e8d05c31300d7b 18b1368f107c4bbf",
    "minecraft:large_biomes -1 e2cbfc88a8129aec aa9d5227199ffd56 39c3a56577e3b431 5b5c2d6e39668350 9413f0df9cceb8d6 b28c15ff9b5f91ab 528ea320f4ad6da5 ecd95c1c4b373ba9 7198c4cb36295c0f",
    "minecraft:large_biomes 42 191a95763b3e24e6 4cf92945e2aeae7d d3988d5090eb49f1 51b693c3f3533388 a874f383818ab6b7 f59aa347f1357113 a658340904cfada5 a5825ac9a37651e0 56afa558eefa5ed5",
    "minecraft:large_biomes 1234567890123456789 238bf87288174f2c d341006a8a2572 168552c373eddf3 95e6c17f89d37a0 5c311022f4995102 f99ca1efe686331e 89a697ed50b2f5a5 627958baefeada4e e3e8647e00b20cf3",
    "minecraft:nether 0 ad8da0ef7101a37 1828bf86664efe8b ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 d7f664d1aa8b4152 b52e1237366a41a1",
    "minecraft:nether -1 df8892fef2257233 ad8da0ef7101a37 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 e020a14d2dfcc145 b04723bba618b163",
    "minecraft:nether 42 c4d8283afd7f1bb3 5f391819b0f40fc ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 3f105ba704993a37 1b09426c6b87c39f",
    "minecraft:nether 1234567890123456789 cdebc1845384169c dddf466622e46845 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 ed9e7ee21f20da5 9e563a2663973293 446321d5fba7e0b7",
    "minecraft:overworld 0 62f895aa03ba5c9a 6df37a12f42c5fed 4ced951ef6ffd7e0 ac3e3b744a18272 e8212eb8f94beeee d3951459d53a3144 353385ea99ee8da5 b540bfb02d36a00b 6cfd08d8ca54ddba",
    "minecraft:overworld -1 bc51f1725dbcdbaa 11e891069ea4a9 4e6f1148260df2c3 c4221553685ac736 90329f34a47dbfc7 b28c15ff9b5f91ab 1a62254002580da5 db6094be5228b376 a62484d3975e8976",
    "minecraft:overworld 42 8e6d40cd7909d428 a4dcc5cbd83d84fd 9365eb777dfccd9c c44be3422c0e5043 b7dfa84b8fb09dcb f59aa347f1357113 968580247c0c85a5 2b570ef14d988c97 667842262f57aff4",
    "minecraft:overworld 1234567890123456789 d79f91cb529ad3a5 87c1488ceef875ac 4a8dc864c0233545 d79735a7d35494a8 4515f9dc29a2a34a f99ca1efe686331e 3f019461b2845a5 e5a95ea523a5d052 e95a4f20796f8427",
];

/// The figures of `docs/PERF.md`:
/// `cargo test --release -p blazerod-worldgen --test density bench -- --ignored --nocapture`
#[test]
#[ignore = "bench"]
fn bench_final_density() {
    let registries = registries();
    // Blocks within the height of the dimension: outside it, nothing is computed.
    for (settings, min_y, height) in [
        ("minecraft:overworld", -64, 384),
        ("minecraft:nether", 0, 128),
        ("minecraft:end", 0, 128),
    ] {
        let router = registries.router(settings, 42).unwrap();
        let start = std::time::Instant::now();
        for i in 0..20_000 {
            let [x, y, z] = point(i);
            let y = min_y + y.rem_euclid(height);
            std::hint::black_box(router.sample(Output::FinalDensity, x, y, z));
        }
        println!("{settings}: {:?} per block", start.elapsed() / 20_000);
    }
}
