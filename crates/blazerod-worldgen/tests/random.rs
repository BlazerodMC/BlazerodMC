//! Our generators against those of vanilla 26.4.1: the digests come from a Java program,
//! outside the repository, which makes the same calls on `XoroshiroRandomSource`,
//! `LegacyRandomSource` and `WorldgenRandom`.

use blazerod_worldgen::random::{
    LegacyRandom, PositionalFactory, Random, RandomSource, WorldgenRandom, XoroshiroRandom,
};

mod common;
use common::{Digest, mix};

const SEEDS: [i64; 8] = [
    0,
    1,
    -1,
    42,
    i64::MIN,
    i64::MAX,
    1_234_567_890_123_456_789,
    -7_046_029_254_386_353_131,
];
const BOUNDS: [i32; 11] = [
    1,
    2,
    3,
    5,
    16,
    100,
    1000,
    1 << 30,
    (1 << 30) + 1,
    i32::MAX,
    12345,
];
const NAMES: [&str; 5] = [
    "minecraft:terrain",
    "minecraft:offset",
    "octave_-7",
    "",
    "é😀 non ASCII",
];

fn xoroshiro(seed: i64) -> Random {
    Random::Xoroshiro(XoroshiroRandom::new(seed))
}

fn legacy(seed: i64) -> Random {
    Random::Legacy(LegacyRandom::new(seed))
}

/// The gaussian as `f32`, the precision generation uses it at (`Mth.normal`
/// included): as `f64` its last bit depends on the JVM's `Math.log`.
fn gaussian_bits(random: &mut impl RandomSource) -> u64 {
    u64::from((random.next_gaussian() as f32).to_bits())
}

/// Every method, in turn.
fn exercise(random: &mut impl RandomSource, calls: u64, digest: &mut Digest) {
    for i in 0..calls {
        let h = mix(i);
        match i % 12 {
            0 => digest.add(random.next_int() as u64),
            1 => digest.add(random.next_int_bounded(BOUNDS[(h % 11) as usize]) as u64),
            2 => digest.add(random.next_long() as u64),
            3 => digest.add(u64::from(random.next_bool())),
            4 => digest.add(u64::from(random.next_float().to_bits())),
            5 => digest.add(random.next_double().to_bits()),
            6 => digest.add(gaussian_bits(random)),
            7 => {
                random.consume((h % 5) as u32);
                digest.add(random.next_int() as u64);
            }
            8 => digest.add(random.next_int_in(-50, 60) as u64),
            9 => digest.add(random.triangle((h % 100) as f64, 11.5).to_bits()),
            10 => digest.add(u64::from(random.triangle_f32(0.3, 7.25).to_bits())),
            _ => {
                digest.add(random.next_int_between(-1000, 1000) as u64);
                if i % 1200 == 11 {
                    digest.add(random.fork().next_long() as u64);
                    derived(random.fork_positional(), h, digest);
                }
                if i % 2400 == 1211 {
                    random.set_seed(h as i64);
                }
            }
        }
    }
}

fn derived(factory: PositionalFactory, h: u64, digest: &mut Digest) {
    let (x, y, z) = (h as i32, mix(h) as i32, mix(h ^ 1) as i32);
    digest.add(factory.at(x, y, z).next_long() as u64);
    digest.add(factory.at(x % 1000, y % 400, z % 1000).next_long() as u64);
    let name = NAMES[(h % 5) as usize];
    digest.add(factory.from_hash_of(name).next_long() as u64);
    digest.add(factory.from_seed(mix(h ^ 2) as i64).next_long() as u64);
}

/// The `WorldgenRandom` seeds, at arbitrary coordinates.
fn seeds(random: &mut WorldgenRandom, seed: i64, calls: u64, digest: &mut Digest) {
    for i in 0..calls {
        let h = mix(i ^ seed as u64);
        let (x, z) = (h as i32, (h >> 32) as i32);
        let index = (h % 4096) as i32;
        let step = (mix(h) % 300_000) as i32 - 1000;
        match i % 4 {
            0 => {
                let decoration = random.set_decoration_seed(seed, x, z);
                digest.add(decoration as u64);
                random.set_feature_seed(decoration, index, step);
            }
            1 => random.set_feature_seed(seed, index, step),
            2 => random.set_large_feature_seed(seed, x, z),
            _ => random.set_large_feature_with_salt(seed, x, z, mix(h) as i32),
        }
        digest.add(random.next_int() as u64);
        // The spare gaussian survives the new seed.
        digest.add(gaussian_bits(random));
    }
}

/// One digest per generator: Xoroshiro, legacy, then `WorldgenRandom` over each.
fn digests(calls: u64) -> [u64; 4] {
    let mut digests = [(); 4].map(|()| Digest::new());
    for seed in SEEDS {
        exercise(&mut xoroshiro(seed), calls, &mut digests[0]);
        exercise(&mut legacy(seed), calls, &mut digests[1]);
        for (source, digest) in [xoroshiro(seed), legacy(seed)]
            .into_iter()
            .zip(&mut digests[2..])
        {
            let mut random = WorldgenRandom::new(source);
            exercise(&mut random, calls, digest);
            seeds(&mut random, seed, calls / 10, digest);
        }
    }
    digests.map(|digest| digest.0)
}

/// Readable when a digest fails.
#[test]
fn first_values_match_vanilla() {
    let mut random = XoroshiroRandom::new(42);
    let longs = [(); 3].map(|()| random.next_long());
    assert_eq!(
        longs,
        [
            -4_695_948_378_737_616_609,
            7_341_713_790_291_473_579,
            -7_542_733_514_721_318_211
        ]
    );
    let mut random = LegacyRandom::new(42);
    assert_eq!(random.next_int_bounded(100), 30);
}

#[test]
fn every_method_matches_vanilla() {
    assert_eq!(
        digests(20_000),
        [
            0x1b09_7944_78af_7313,
            0x91a0_fd6c_99a9_a2dd,
            0x5298_969c_5437_2609,
            0xcec0_f8b2_450f_dfec
        ]
    );
}

/// Tens of millions of draws: `cargo test --release -- --ignored`.
#[test]
#[ignore = "large draw"]
fn many_draws_match_vanilla() {
    assert_eq!(
        digests(3_000_000),
        [
            0x9c40_ead8_922a_0f29,
            0xb22a_8159_0336_7709,
            0x6ca5_70a2_9ad0_f2b5,
            0x8ce9_ee48_2c13_867a
        ]
    );
}

/// The all-zero xoroshiro state would never leave zero: vanilla replaces it with its
/// two constants (`Xoroshiro128PlusPlus`).
#[test]
fn null_xoroshiro_state_is_replaced() {
    let mut null = XoroshiroRandom::from_state(0, 0);
    let mut ratios = XoroshiroRandom::from_state(0x9e37_79b9_7f4a_7c15, 0x6a09_e667_f3bc_c909);
    for _ in 0..4 {
        let value = null.next_long();
        assert_ne!(value, 0);
        assert_eq!(value, ratios.next_long());
    }
}
