//! Our noises against those of vanilla 26.4.1: the digests come from a Java program,
//! outside the repository, which calls `synth/*` at the same points, with the same seeds
//! and the same `worldgen/noise` files.

use std::path::Path;

use blazerod_worldgen::{
    noise::{
        BlendedNoise, BlendedSettings, Noise, NoiseParameters, NoiseStack, PerlinNoise,
        SimplexNoise, SmearedPerlinNoise,
    },
    random::{LegacyRandom, Random, RandomSource, XoroshiroRandom},
};
use serde_json::Value;

mod common;
use common::{Digest, mix};

const SEEDS: [i64; 4] = [0, -1, 42, 1_234_567_890_123_456_789];
/// The three `base_3d_noise` of vanilla, and an arbitrary setting.
const BLENDED: [[f64; 5]; 4] = [
    [0.25, 0.125, 80.0, 160.0, 8.0],
    [0.25, 0.375, 80.0, 60.0, 8.0],
    [0.25, 0.25, 80.0, 160.0, 4.0],
    [1.7, 0.001, 3.3, 1000.0, 1.0],
];

/// Coordinates of every size: blocks, fractions, far away, beyond integers, around the
/// wrapping limit and on lattice nodes.
fn coordinate(i: u64) -> f64 {
    let h = mix(i);
    let u = (mix(h) >> 11) as f64 / (1u64 << 53) as f64;
    let signed = 2.0 * u - 1.0;
    match h % 8 {
        0 => (signed * 3.0e7).floor(),
        1 => signed * 256.0,
        2 => signed * 3.0e7,
        3 => mix(h ^ 1) as i64 as f64,
        4 => 16_777_216.0_f64.copysign(signed) + ((h >> 8) % 4096) as f64 / 1024.0 - 2.0,
        5 => signed,
        6 => ((h >> 8) % 65) as f64 - 32.0,
        _ => signed * 1.0e300,
    }
}

fn point(i: u64) -> [f64; 3] {
    [0, 1, 2].map(|axis| coordinate(i * 3 + axis))
}

/// The bits of the value, all `NaN` alike.
fn bits(value: f32) -> u64 {
    u64::from(if value.is_nan() {
        f32::NAN.to_bits()
    } else {
        value.to_bits()
    })
}

fn sample(noise: &impl Noise, points: u64, digest: &mut Digest) {
    for i in 0..points {
        let [x, y, z] = point(i);
        digest.add(bits(noise.sample(x, y, z)));
    }
}

fn sources(seed: i64) -> [Random; 2] {
    [
        Random::Xoroshiro(XoroshiroRandom::new(seed)),
        Random::Legacy(LegacyRandom::new(seed)),
    ]
}

fn parameters() -> Vec<(String, NoiseParameters)> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated/datapack_entries.json");
    let text = std::fs::read_to_string(path).expect("run `cargo xtask vanilla`");
    let entries: Value = serde_json::from_str(&text).unwrap();
    let noises = entries["worldgen/noise"].as_object().unwrap();
    noises
        .iter()
        .map(|(name, json)| {
            let parameters = NoiseParameters::from_json(json.as_str().unwrap());
            (name.clone(), parameters.unwrap())
        })
        .collect()
}

/// Perlin, smeared Perlin, simplex in three then two dimensions.
fn gradient_digests(points: u64) -> [u64; 4] {
    let mut digests = [(); 4].map(|()| Digest::new());
    for seed in SEEDS {
        for mut random in sources(seed) {
            sample(&PerlinNoise::new(&mut random), points, &mut digests[0]);
            for step in [0.001, 0.5, 171.103, 684.412 * 8.0] {
                let noise = SmearedPerlinNoise::new(&mut random, step);
                sample(&noise, points, &mut digests[1]);
            }
            for noise in [
                SimplexNoise::new(&mut random),
                SimplexNoise::without_offset(&mut random),
            ] {
                sample(&noise, points, &mut digests[2]);
                let stack = NoiseStack::new([(noise, 0.5, 0.285_714_3)]);
                for i in 0..points {
                    let [x, y, _] = point(i);
                    digests[3].add(bits(stack.sample_2d(x, y)));
                }
            }
            // The generator leaves in the same state as that of vanilla.
            digests[0].add(random.next_long() as u64);
        }
    }
    digests.map(|digest| digest.0)
}

/// `NormalNoise` for every noise of the game, then the legacy initialisation where it exists.
fn normal_digests(points: u64) -> [u64; 2] {
    let mut digests = [(); 2].map(|()| Digest::new());
    let parameters = parameters();
    assert_eq!(parameters.len(), 65);
    for seed in SEEDS {
        for mut source in sources(seed) {
            let factory = source.fork_positional();
            for (name, parameters) in &parameters {
                let noise = parameters.create(&mut factory.from_hash_of(name));
                sample(&noise, points, &mut digests[0]);
            }
        }
        for (_, parameters) in &parameters {
            let mut random = LegacyRandom::new(seed);
            if let Ok(noise) = parameters.create_legacy_nether(&mut random) {
                sample(&noise, points, &mut digests[1]);
                digests[1].add(random.next_long() as u64);
            }
        }
    }
    digests.map(|digest| digest.0)
}

fn blended_digest(points: u64) -> u64 {
    let mut digest = Digest::new();
    for seed in SEEDS {
        for mut random in sources(seed) {
            for [
                xz_scale,
                y_scale,
                xz_factor,
                y_factor,
                smear_scale_multiplier,
            ] in BLENDED
            {
                let settings = BlendedSettings {
                    xz_scale,
                    y_scale,
                    xz_factor,
                    y_factor,
                    smear_scale_multiplier,
                };
                let noise = BlendedNoise::new(settings, &mut random);
                for i in 0..points {
                    let [x, y, z] = [0, 1, 2].map(|axis| {
                        let h = mix(i * 3 + axis);
                        // Mostly near the player, the others anywhere.
                        match h % 4 {
                            0 => (h >> 8) as i32,
                            1 => ((h >> 8) % 60_000_000) as i32 - 30_000_000,
                            _ => ((h >> 8) % 1024) as i32 - 512,
                        }
                    });
                    digest.add(bits(noise.sample_block(x, y, z)));
                }
            }
        }
    }
    digest.0
}

#[test]
fn gradient_noises_match_vanilla() {
    assert_eq!(
        gradient_digests(2_000),
        [
            0xd580_67cf_1f15_8b58,
            0x112f_cfce_b65c_33bc,
            0xf3ad_3667_963c_8437,
            0x793c_d68b_ecbf_ecf9
        ]
    );
}

#[test]
fn every_noise_of_the_game_matches_vanilla() {
    assert_eq!(
        normal_digests(200),
        [0x0dcc_b849_2fc8_571d, 0x6afd_2130_0ee1_cd60]
    );
}

#[test]
fn blended_noise_matches_vanilla() {
    assert_eq!(blended_digest(1_000), 0xfad3_cd49_3d26_820c);
}

/// Millions of points: `cargo test --release -- --ignored`.
#[test]
#[ignore = "large draw"]
fn many_points_match_vanilla() {
    assert_eq!(
        gradient_digests(1_000_000),
        [
            0x1fff_4ba3_c6ee_7bf5,
            0x3e2b_06cf_9f00_2efc,
            0x2cb4_c296_9f03_4609,
            0x5472_31fc_06da_6e05
        ]
    );
    assert_eq!(
        normal_digests(20_000),
        [0xb2f8_0228_6daa_ecaf, 0x1897_88d3_34ce_a088]
    );
    assert_eq!(blended_digest(200_000), 0xdf70_75e1_45a7_f84f);
}

/// Nanoseconds per point over a grid of blocks, at the sixth round like the vanilla
/// bench; noises are sampled at `block × 0.25`, `BlendedNoise` at the block:
/// `cargo test --release -p blazerod-worldgen --test noise -- --ignored bench --nocapture`.
#[test]
#[ignore = "bench"]
fn bench_point_sampling() {
    fn measure(name: &str, mut sample: impl FnMut(i32, i32, i32) -> f32) {
        for round in 0..6 {
            let start = std::time::Instant::now();
            let mut sum = 0.0;
            for x in 0..64 {
                for z in 0..64 {
                    for y in -64..320 {
                        sum += sample(x, y, z);
                    }
                }
            }
            let points = f64::from(64 * 64 * 384);
            let nanos = start.elapsed().as_secs_f64() * 1.0e9 / points;
            let sum = std::hint::black_box(sum);
            if round == 5 {
                println!("{name}: {nanos:.1} ns/point ({sum:?})");
            }
        }
    }
    let block = |noise: &dyn Noise, x: i32, y: i32, z: i32| {
        noise.sample(
            f64::from(x) * 0.25,
            f64::from(y) * 0.25,
            f64::from(z) * 0.25,
        )
    };
    let mut source = Random::Xoroshiro(XoroshiroRandom::new(42));
    let perlin = PerlinNoise::new(&mut source);
    measure("Perlin", |x, y, z| block(&perlin, x, y, z));
    let factory = source.fork_positional();
    for (name, parameters) in parameters() {
        if name == "minecraft:continentalness" || name == "minecraft:cave_cheese" {
            let noise = parameters.create(&mut factory.from_hash_of(&name));
            measure(&name, |x, y, z| block(&noise, x, y, z));
        }
    }
    let [
        xz_scale,
        y_scale,
        xz_factor,
        y_factor,
        smear_scale_multiplier,
    ] = BLENDED[0];
    let settings = BlendedSettings {
        xz_scale,
        y_scale,
        xz_factor,
        y_factor,
        smear_scale_multiplier,
    };
    let blended = BlendedNoise::new(settings, &mut factory.from_hash_of("minecraft:terrain"));
    measure("BlendedNoise overworld", |x, y, z| {
        blended.sample_block(x, y, z)
    });
}

#[test]
fn parameters_outside_vanilla_bounds_are_refused() {
    let read = |fields: &str| NoiseParameters::from_json(&format!("{{{fields}}}"));
    assert!(read(r#""base_octave": -3, "normalize": true"#).is_ok());
    for fields in [
        "",
        r#""base_octave": -33"#,
        r#""base_octave": "-3""#,
        r#""base_octave": -3, "octave_count": 0"#,
        r#""base_octave": -3, "base_amplitude": 0"#,
        r#""base_octave": -3, "amplitude_modifiers": [1.0, 2.0]"#,
        r#""base_octave": -3, "amplitude_modifiers": [-1.0]"#,
        r#""base_octave": -3, "normalize": false"#,
        r#""base_octave": -3, "normalize": "legacy""#,
    ] {
        assert!(read(fields).is_err(), "{fields}");
    }
    assert!(NoiseParameters::from_json("[").is_err());
    // The legacy initialisation cannot draw a positive octave.
    let positive = read(r#""base_octave": 0, "octave_count": 2"#).unwrap();
    let mut random = LegacyRandom::new(0);
    assert!(positive.create_legacy_nether(&mut random).is_err());
}
