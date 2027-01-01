//! The chunks of the noise generator against vanilla 26.4.1: the digests come from a Java
//! program, outside the repository, which runs `generateCarvingMask`,
//! `ChunkTerrainBuilder.fillChunk` with that mask and `Heightmap.primeHeightmaps` for
//! the same chunks. That program knows no structure, so neither does the world here.

use std::{hint::black_box, thread, time::Instant};

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_game::generation::{Generator, NoiseGenerator};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::{ChunkPos, chunk::Chunk, heightmap::HeightmapType, saved_chunk::Unfinished};
use serde_json::Value;

const CASES: &str = include_str!("data/generation.json");
const MIN_Y: i32 = -64;
const HEIGHT: u16 = 384;

fn compound(entries: impl IntoIterator<Item = (&'static str, Tag)>) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

fn text(text: &str) -> Tag {
    Tag::String(text.into())
}

/// The biome source of a case as a world stores it.
fn nbt(json: &Value) -> Tag {
    match json {
        Value::String(value) => text(value),
        Value::Number(value) => match value.as_i64() {
            Some(whole) => Tag::Int(whole as i32),
            None => Tag::Float(value.as_f64().unwrap() as f32),
        },
        Value::Array(values) => Tag::List(values.iter().map(nbt).collect()),
        Value::Object(entries) => {
            let mut compound = Compound::new();
            for (key, value) in entries {
                compound.insert(key.as_str(), nbt(value));
            }
            Tag::Compound(compound)
        }
        _ => panic!("{json}"),
    }
}

/// The overworld of a world.
fn stem(kind: &str, settings: Tag, source: Tag) -> Compound {
    let generator = compound([
        ("type", text("minecraft:noise")),
        ("settings", settings),
        ("biome_source", source),
    ]);
    compound([
        ("type", text(kind)),
        ("generator", Tag::Compound(generator)),
    ])
}

fn generator(case: &Value) -> NoiseGenerator {
    let stem = stem(
        "minecraft:overworld",
        text(case["settings"].as_str().unwrap()),
        nbt(&case["source"]),
    );
    NoiseGenerator::new(&stem, case["seed"].as_i64().unwrap(), MIN_Y, HEIGHT).unwrap()
}

fn name_hash(biome: u16) -> u64 {
    let name = WORLDGEN_BIOME.registry.entries[usize::from(biome)];
    let mut hash = BASIS;
    name.bytes().for_each(|b| add(&mut hash, u64::from(b)));
    hash
}

/// What an unfinished chunk is saved with besides: its noise biomes and the blocks to update
/// once it is loaded in full.
fn add_unfinished([noise, marks]: &mut [u64; 2], unfinished: &Unfinished) {
    for section in &unfinished.noise_biomes {
        (0..64).for_each(|i| add(noise, name_hash(section.get(i))));
    }
    for list in &unfinished.post_processing {
        add(marks, list.len() as u64);
        list.iter()
            .for_each(|&packed| add(marks, u64::from(packed.cast_unsigned())));
    }
}

/// FNV-1a, as in the Java program.
fn add(digest: &mut u64, value: u64) {
    *digest = (*digest ^ value).wrapping_mul(0x100_0000_01b3);
}

const BASIS: u64 = 0xcbf2_9ce4_8422_2325;

fn positions(case: &Value) -> Vec<ChunkPos> {
    let chunks = case["chunks"].as_array().unwrap().iter();
    let chunk = |json: &Value| {
        let [x, z] = [0, 1].map(|i| json[i].as_i64().unwrap() as i32);
        ChunkPos { x, z }
    };
    chunks.map(chunk).collect()
}

fn digests(chunks: &[Chunk]) -> [u64; 3] {
    let [mut states, mut biomes, mut heightmaps] = [BASIS; 3];
    for chunk in chunks {
        for y in MIN_Y..MIN_Y + i32::from(HEIGHT) {
            for z in 0..16 {
                for x in 0..16 {
                    add(&mut states, u64::from(chunk.block(x, y, z).id()));
                    add(&mut biomes, name_hash(chunk.biome(x, y, z)));
                }
            }
        }
        for kind in HeightmapType::ALL {
            let words = chunk.heightmap(kind).words().iter();
            words.for_each(|&word| add(&mut heightmaps, word));
        }
    }
    [states, biomes, heightmaps]
}

#[test]
fn the_chunks_of_a_world_match_vanilla() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    for case in &cases {
        let generator = generator(case).without_structures();
        let mut unfinished = [BASIS; 2];
        let chunks: Vec<Chunk> = positions(case)
            .into_iter()
            .map(|pos| {
                let (chunk, rest) = generator.generate(pos);
                add_unfinished(&mut unfinished, &rest.expect("not finished"));
                chunk
            })
            .collect();
        for (what, digest) in ["noise_biomes", "post_processing"]
            .into_iter()
            .zip(unfinished)
        {
            let expected = case[what].as_str().unwrap();
            assert_eq!(
                format!("{digest:x}"),
                expected,
                "{what} of {}",
                case["source"]
            );
        }
        for (what, digest) in ["states", "biomes", "heightmaps"]
            .into_iter()
            .zip(digests(&chunks))
        {
            let expected = case[what].as_str().unwrap();
            assert_eq!(
                format!("{digest:x}"),
                expected,
                "{what} of {}",
                case["source"]
            );
        }
    }
}

/// The first chunk of the last case lies against a trial chamber, which shapes the ground
/// around it. The digests are of the chunks a 26.4.1 server saved at status `terrain` for
/// that world, its three biomes left without a feature.
#[test]
fn the_ground_beside_a_trial_chamber_matches_vanilla() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let case = cases.last().unwrap();
    let generator = generator(case);
    let mut unfinished = [BASIS; 2];
    let chunks: Vec<Chunk> = positions(case)
        .into_iter()
        .map(|pos| {
            let (chunk, rest) = generator.generate(pos);
            add_unfinished(&mut unfinished, &rest.expect("not finished"));
            chunk
        })
        .collect();
    assert_eq!(unfinished[1], 0xe1e7_708d_6bb6_1c25, "post_processing");
    assert_eq!(digests(&chunks)[0], 0x5367_f71b_f82c_6638, "states");
}

#[test]
fn a_chunk_depends_neither_on_the_order_nor_on_the_threads() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let positions: Vec<ChunkPos> = (0..6).map(|i| ChunkPos { x: i % 3, z: i / 3 }).collect();
    let bytes = |chunk: &Chunk| {
        let mut out = Vec::new();
        chunk.sections().iter().for_each(|s| s.write(&mut out));
        out
    };
    let one = generator(&cases[0]);
    let in_order: Vec<_> = positions
        .iter()
        .map(|&p| bytes(&one.generate(p).0))
        .collect();
    let shared = &generator(&cases[0]);
    let at_once: Vec<_> = thread::scope(|scope| {
        let spawned: Vec<_> = (positions.iter().rev())
            .map(|&p| scope.spawn(move || (p, bytes(&shared.generate(p).0))))
            .collect();
        let mut chunks: Vec<_> = spawned.into_iter().map(|t| t.join().unwrap()).collect();
        chunks.sort_by_key(|(p, _)| (p.z, p.x));
        chunks.into_iter().map(|(_, bytes)| bytes).collect()
    });
    assert!(in_order == at_once);
}

#[test]
fn what_cannot_be_generated_is_refused() {
    let source = || {
        Tag::Compound(compound([
            ("type", text("minecraft:fixed")),
            ("biome", text("minecraft:plains")),
        ]))
    };
    let overworld = || text("minecraft:overworld");
    let inline = Tag::Compound(Compound::new());
    let refused = [
        (
            "dimension type",
            stem("minecraft:overworld_caves", overworld(), source()),
        ),
        (
            "blocks from",
            stem("minecraft:the_nether", overworld(), source()),
        ),
        (
            "blocks from",
            stem("minecraft:the_end", overworld(), source()),
        ),
        (
            "dimension types written",
            compound([("type", Tag::Compound(Compound::new()))]),
        ),
        (
            "noise settings written in the world",
            stem("minecraft:overworld", inline, source()),
        ),
        (
            "unknown noise settings",
            stem("minecraft:overworld", text("test:none"), source()),
        ),
        (
            "unknown type",
            stem(
                "minecraft:overworld",
                overworld(),
                Tag::Compound(compound([("type", text("test:none"))])),
            ),
        ),
        ("generator", compound([("type", overworld())])),
    ];
    for (expected, stem) in refused {
        let Err(error) = NoiseGenerator::new(&stem, 1, MIN_Y, HEIGHT) else {
            panic!("{expected}: accepted");
        };
        assert!(error.contains(expected), "{expected}: {error}");
    }
    // The Nether and the End are taken, at their own heights.
    let nether = stem("minecraft:the_nether", text("minecraft:nether"), source());
    assert!(NoiseGenerator::new(&nether, 1, 0, 256).is_ok());
    let end = stem("minecraft:the_end", text("minecraft:end"), source());
    assert!(NoiseGenerator::new(&end, 1, 0, 256).is_ok());
}

/// The origins `NoiseSpawnFinder` of vanilla gives, run on its classes.
#[test]
fn the_search_for_the_spawn_starts_where_vanilla_starts_it() {
    let expected: [(&str, i64, [i32; 2]); 10] = [
        ("overworld", 0, [-31, 6]),
        ("overworld", 1, [163, 170]),
        ("overworld", -1, [498, 387]),
        ("overworld", 123_456_789, [67, -37]),
        ("overworld", i64::MIN, [0, 0]),
        ("large_biomes", 0, [-105, -1031]),
        ("large_biomes", -4023, [754, 954]),
        ("amplified", 42, [-31, 6]),
        // Climates on the upper bound of a target, which is outside of it.
        ("overworld", 1443, [6 << 4, -2 << 4]),
        ("large_biomes", 597, [-51 << 4, -15 << 4]),
    ];
    for (settings, seed, [x, z]) in expected {
        let source = Tag::Compound(compound([
            ("type", text("minecraft:fixed")),
            ("biome", text("minecraft:plains")),
        ]));
        let settings = text(&format!("minecraft:{settings}"));
        let stem = stem("minecraft:overworld", settings, source);
        let generator = NoiseGenerator::new(&stem, seed, MIN_Y, HEIGHT).unwrap();
        let origin = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        assert_eq!(generator.spawn_origin(), origin, "{seed}");
    }
}

/// Milliseconds a chunk on one thread, over a square of chunks side by side.
#[test]
#[ignore = "measurement"]
fn bench_generation() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let start = Instant::now();
    let generator = generator(&cases[0]);
    println!("load {:.1} ms", start.elapsed().as_secs_f64() * 1e3);
    for round in 0..3 {
        let start = Instant::now();
        for i in 0..100 {
            let pos = ChunkPos {
                x: round * 20 + i % 10,
                z: i / 10,
            };
            black_box(generator.generate(pos));
        }
        println!(
            "{:.2} ms/chunk",
            start.elapsed().as_secs_f64() * 1e3 / 100.0
        );
    }
}
