//! Biome sources, the biomes of chunks and the terrain under them against vanilla 26.4.1:
//! the digests come from a Java program, outside the repository, which calls
//! `createResolverForChunk`, `CachedChunkBiomeResolver`, `BiomeManager` and
//! `ChunkTerrainBuilder.fillColumn` for the same chunks and sources.

use std::{collections::HashMap, hint::black_box, path::Path, time::Instant};

use blazerod_worldgen::{
    biome::{BiomeSource, ChunkBiomes, NoiseBiomes, hash_seed, zoom},
    density::{Output, Registries, Volume},
    terrain::{Biome, Terrain},
};
use serde_json::{Value, json};

mod common;
use common::Digest;

const CASES: &str = include_str!("data/biome_chunk.json");

fn entries() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    serde_json::from_str(&text).unwrap()
}

fn registries() -> Registries {
    Registries::from_entries(&entries()).unwrap()
}

fn cases() -> Value {
    serde_json::from_str(CASES).unwrap()
}

/// The biomes of the world, in the order of the file.
fn world_biomes(file: &Value) -> Vec<Biome> {
    let biomes = file["registry"].as_array().unwrap();
    let biome = |json: &Value| Biome {
        name: json["name"].as_str().unwrap().to_owned(),
        temperature: json["temperature"].as_f64().unwrap() as f32,
        frozen: json["frozen"].as_bool().unwrap(),
    };
    biomes.iter().map(biome).collect()
}

fn hash(text: &str) -> u64 {
    let mut digest = Digest::new();
    text.bytes().for_each(|b| digest.add(u64::from(b)));
    digest.0
}

/// SplitMix64, as in the Java program.
fn mix(i: u64) -> u64 {
    let mut z = i.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[test]
fn the_zoom_by_block_reads_the_quarts_of_vanilla() {
    let case = &cases()["zoom"];
    let mut random = case["seed"].as_i64().unwrap() as u64;
    let mut seed = 0;
    let mut digest = Digest::new();
    for i in 0..case["positions"].as_u64().unwrap() {
        if i % 1000 == 0 {
            random = mix(random);
            seed = hash_seed(random as i64);
            digest.add(seed as u64);
        }
        random = mix(random);
        let (mut x, mut z) = (random as i32, (random >> 32) as i32);
        random = mix(random);
        let y = (random as i64).rem_euclid(8192) as i32 - 4096;
        if i % 2 == 0 {
            x %= 4096;
            z %= 4096;
        }
        zoom(seed, x, y, z)
            .iter()
            .for_each(|&quart| digest.add(i64::from(quart) as u64));
    }
    assert_eq!(format!("{:x}", digest.0), case["digest"].as_str().unwrap());
}

/// The climate of the chunks, their quarts, the biomes of their blocks and, where the
/// case asks, the blocks the material rule puts under them.
fn digests(biomes: &[Biome], case: &Value) -> [u64; 4] {
    // A case may write over outputs of the router of its settings.
    let mut entries = entries();
    let settings = case["settings"].as_str().unwrap();
    if let Some(router) = case["router"].as_object() {
        let json = &mut entries["worldgen/noise_settings"][settings];
        let mut changed: Value = serde_json::from_str(json.as_str().unwrap()).unwrap();
        for (output, function) in router {
            changed["noise_router"][output] = function.clone();
        }
        *json = Value::String(changed.to_string());
    }
    let registries = &Registries::from_entries(&entries).unwrap();
    let number = |key: &str| case[key].as_i64().unwrap();
    let (min_y, height) = (number("min_y") as i32, number("height") as u32);
    let terrain = Terrain::new(registries, settings, number("seed"), min_y, height).unwrap();
    let rules = terrain.rules(registries, biomes).unwrap();
    let source = BiomeSource::from_json(registries, &case["source"], biomes).unwrap();
    let names: Vec<u64> = biomes.iter().map(|biome| hash(&biome.name)).collect();
    let blocks: Vec<u64> = rules
        .blocks()
        .iter()
        .map(|block| {
            let mut name = block.id.clone();
            let mut properties = block.properties.clone();
            properties.sort();
            for (key, value) in properties {
                name += &format!("|{key}={value}");
            }
            hash(&name)
        })
        .collect();
    let mut noise: HashMap<[i32; 2], NoiseBiomes> = HashMap::new();
    let router = registries.router(settings, number("seed")).unwrap();
    let mut climate = Digest::new();
    let mut digests = [Digest::new(), Digest::new(), Digest::new()];
    for chunk in case["chunks"].as_array().unwrap() {
        let [cx, cz] = [0, 1].map(|i| chunk[i].as_i64().unwrap() as i32);
        let around: [[i32; 2]; 9] =
            std::array::from_fn(|i| [cx + i as i32 % 3 - 1, cz + i as i32 / 3 - 1]);
        for [x, z] in around {
            noise
                .entry([x, z])
                .or_insert_with(|| terrain.noise_biomes(&source, x, z));
        }
        let quarts = Volume {
            min: [cx * 16, min_y, cz * 16],
            size: [4, height / 4, 4],
        };
        for output in [
            Output::Temperature,
            Output::Vegetation,
            Output::Continents,
            Output::Erosion,
            Output::Depth,
            Output::Ridges,
        ] {
            let values = router.fill_apart(output, quarts, 4);
            values
                .iter()
                .for_each(|v| climate.add(u64::from(v.to_bits())));
        }
        let own = &noise[&[cx, cz]];
        for y in min_y >> 2..(min_y + height as i32) >> 2 {
            for z in 0..4 {
                for x in 0..4 {
                    let biome = own.get(cx * 4 + x, y, cz * 4 + z);
                    digests[0].add(names[usize::from(biome)]);
                }
            }
        }
        let zoomed = terrain.biomes(cx, cz, around.map(|at| &noise[&at]));
        for y in min_y..min_y + height as i32 {
            for z in 0..16 {
                for x in 0..16 {
                    let biome = zoomed.get(cx * 16 + x, y, cz * 16 + z);
                    digests[1].add(names[usize::from(biome)]);
                }
            }
        }
        if case["blocks"] == false {
            continue;
        }
        let chunk = terrain.blocks(&rules, cx, cz, &zoomed);
        let generated = chunk.terrain();
        for x in 0..16 {
            for z in 0..16 {
                for y in generated.min_y()..generated.min_y() + generated.height() as i32 {
                    digests[2].add(blocks[usize::from(chunk.block(x, y, z).0)]);
                    digests[2].add(u64::from(chunk.post_process(x, y, z)));
                }
            }
        }
    }
    let [noise, zoomed, blocks] = digests.map(|digest| digest.0);
    [climate.0, noise, zoomed, blocks]
}

/// Vanilla's answer where two corners are exactly as close: the first stays.
#[test]
fn the_first_of_two_corners_as_close_is_read() {
    assert_eq!(zoom(0, 2656, 24, 1205), [663, 5, 301]);
}

#[test]
fn a_block_above_or_below_the_world_has_the_biome_at_its_edge() {
    let biomes = ChunkBiomes::from_fn(0, 0, -16, 32, |_, y, _| u16::from(y >= 0));
    assert_eq!(biomes.get(0, -17, 0), 0);
    assert_eq!(biomes.get(0, i32::MIN, 0), 0);
    assert_eq!(biomes.get(0, 16, 0), 1);
    assert_eq!(biomes.get(0, i32::MAX, 0), 1);
}

#[test]
fn dimensions_which_vanilla_refuses_are_refused() {
    let registries = registries();
    let new = |min_y, height| Terrain::new(&registries, "minecraft:overworld", 0, min_y, height);
    for (min_y, height) in [(0, 0), (0, 3), (8, 16), (0, u32::MAX - 15), (-2048, 16)] {
        assert!(new(min_y, height).is_err(), "{min_y} {height}");
    }
    assert!(new(-2032, 4064).is_ok());
}

#[test]
fn chunks_have_the_biomes_and_blocks_of_vanilla() {
    let file = cases();
    let biomes = world_biomes(&file);
    let cases = file["cases"].as_array().unwrap();
    assert!(cases.len() > 7, "{} cases", cases.len());
    let mut differences = Vec::new();
    for case in cases {
        let found = digests(&biomes, case);
        let kinds = ["climate", "noise_biomes", "biomes", "terrain"];
        for (what, found) in kinds.into_iter().zip(found) {
            if let Some(expected) = case[what].as_str()
                && format!("{found:x}") != expected
            {
                let source = &case["source"];
                differences.push(format!("{what} of {} {source}", case["settings"]));
            }
        }
    }
    assert!(differences.is_empty(), "differ: {differences:#?}");
}

#[test]
fn sources_which_cannot_be_used_are_refused() {
    let registries = registries();
    let biomes = world_biomes(&cases());
    let refused = [
        ("unknown type", json!({"type": "minecraft:nope"})),
        (
            "unknown biome minecraft:nope",
            json!({"type": "fixed", "biome": "nope"}),
        ),
        ("biome", json!({"type": "minecraft:fixed"})),
        (
            "no biome",
            json!({"type": "minecraft:checkerboard", "biomes": []}),
        ),
        (
            "unknown biome #minecraft:is_ocean",
            json!({"type": "minecraft:checkerboard", "biomes": "#minecraft:is_ocean"}),
        ),
        (
            "scale",
            json!({"type": "minecraft:checkerboard", "biomes": "plains", "scale": 63}),
        ),
        ("biomes or preset", json!({"type": "minecraft:multi_noise"})),
        (
            "unknown biome test:nope",
            json!({"type": "minecraft:multi_noise", "biomes": [{"biome": "test:nope", "parameters": {
                "temperature": 0, "humidity": 0, "continentalness": 0, "erosion": 0,
                "depth": 0, "weirdness": 0, "offset": 0,
            }}]}),
        ),
    ];
    for (expected, json) in refused {
        let error = BiomeSource::from_json(&registries, &json, &biomes).unwrap_err();
        let error = error.to_string();
        let expected = expected.trim_start_matches("unknown biome #");
        assert!(error.contains(expected), "{expected}: {error}");
    }
    // Without the biomes of a preset, the preset cannot be used.
    let preset = json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"});
    assert!(BiomeSource::from_json(&registries, &preset, &biomes[..1]).is_err());
}

#[test]
fn an_upscale_whose_cells_the_blocks_miss_computes_every_block() {
    let mut entries = entries();
    let settings = "minecraft:overworld";
    let json = &mut entries["worldgen/noise_settings"][settings];
    let mut changed: Value = serde_json::from_str(json.as_str().unwrap()).unwrap();
    let cells = json!({"mode": "interpolate_linear", "cell_size": 8});
    changed["noise_router"]["depth"] = json!({"type": "minecraft:upscale",
        "input": "minecraft:overworld/depth", "x": cells, "y": cells, "z": cells});
    *json = Value::String(changed.to_string());
    let router = Registries::from_entries(&entries).unwrap();
    let router = router.router(settings, 1).unwrap();
    // Cells hold blocks 4 apart, but none of those from 1 on lies on a corner.
    let apart = Volume {
        min: [1, 1, 1],
        size: [4, 4, 4],
    };
    let every = Volume {
        min: apart.min,
        size: [13, 13, 13],
    };
    let (every, apart) = (
        router.fill(Output::Depth, every),
        router.fill_apart(Output::Depth, apart, 4),
    );
    for (i, value) in apart.iter().enumerate() {
        let [x, z, y] = [i / 16, i / 4 % 4, i % 4].map(|cell| cell * 4);
        assert_eq!(
            value.to_bits(),
            every[y + (z + x * 13) * 13].to_bits(),
            "{i}"
        );
    }
}

#[test]
fn types_need_no_namespace_and_a_fraction_of_a_scale_is_dropped() {
    let registries = registries();
    let biomes = world_biomes(&cases());
    let source = |json: Value| {
        let source = BiomeSource::from_json(&registries, &json, &biomes).unwrap();
        format!("{source:?}")
    };
    let board =
        |scale: Value| source(json!({"type": "checkerboard", "biomes": "plains", "scale": scale}));
    assert_eq!(board(json!(2.9)), board(json!(2)));
    assert_ne!(board(json!(3)), board(json!(2)));
}

#[test]
#[should_panic(expected = "biomes of another chunk")]
fn the_blocks_of_a_chunk_need_its_own_biomes() {
    let registries = registries();
    let biomes = world_biomes(&cases());
    let terrain = Terrain::new(&registries, "minecraft:overworld", 1, -64, 384).unwrap();
    let rules = terrain.rules(&registries, &biomes).unwrap();
    let other = ChunkBiomes::from_fn(1, 0, -64, 384, |_, _, _| 0);
    terrain.blocks(&rules, 0, 0, &other);
}

#[test]
fn an_iceberg_as_high_as_an_int_goes_is_walked_from_the_surface() {
    let mut entries = entries();
    for name in ["surface", "pillar", "pillar_roof"] {
        let noise = &mut entries["worldgen/noise"][format!("minecraft:iceberg_{name}")];
        let huge = json!({"base_amplitude": 1e6, "base_octave": -6, "octave_count": 3,
            "amplitude_modifiers": [1e6, 1e6, 1e6]});
        *noise = Value::String(huge.to_string());
    }
    let registries = &Registries::from_entries(&entries).unwrap();
    let biomes = world_biomes(&cases());
    let frozen = biomes
        .iter()
        .position(|b| b.name == "minecraft:frozen_ocean");
    let frozen = frozen.unwrap() as u16;
    let terrain = Terrain::new(registries, "minecraft:overworld", 1, -64, 384).unwrap();
    let rules = terrain.rules(registries, &biomes).unwrap();
    let biomes = ChunkBiomes::from_fn(8, 0, -64, 384, |_, _, _| frozen);
    // Vanilla's `(int) extensionTop + 1` wraps around: a saturated top is never walked to.
    black_box(terrain.blocks(&rules, 8, 0, &biomes));
}

/// The middle of the End is 6000 blocks from here: it is found, where vanilla samples it.
/// The source is the End's, which places it by the distance to the origin, on any terrain.
#[test]
fn a_biome_is_searched_6400_blocks_away() {
    let registries = registries();
    let biomes = world_biomes(&cases());
    let source = json!({"type": "minecraft:the_end"});
    let source = BiomeSource::from_json(&registries, &source, &biomes).unwrap();
    let terrain = Terrain::new(&registries, "minecraft:overworld", 1, -64, 384).unwrap();
    let middle = biomes.iter().position(|b| b.name == "minecraft:the_end");
    let middle = middle.unwrap() as u16;
    // The chunks at 64 of the origin or less are the middle.
    for (origin, axis) in [([7000, 64, 0], 0), ([0, 64, 7000], 2)] {
        let found = terrain.closest_biome(&source, origin, |biome| biome == middle);
        let (found, _) = found.unwrap();
        assert_eq!(found[axis], 1016, "{found:?}");
        assert!(found[2 - axis].abs() <= 176, "{found:?}");
    }
}

/// Milliseconds a chunk, median of the last six of twelve rounds: the quarts from the
/// climate, then the zoom to blocks.
#[test]
#[ignore = "measurement"]
fn bench_biomes() {
    let registries = registries();
    let biomes = world_biomes(&cases());
    let source = json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"});
    let source = BiomeSource::from_json(&registries, &source, &biomes).unwrap();
    let terrain = Terrain::new(&registries, "minecraft:overworld", 1, -64, 384).unwrap();
    let time = |chunks: i32, run: &mut dyn FnMut(i32, i32)| {
        let mut rounds = [0.0; 12];
        for round in &mut rounds {
            let start = Instant::now();
            (0..chunks).for_each(|i| run(i % 8, i / 8));
            *round = start.elapsed().as_secs_f64() * 1e3 / f64::from(chunks);
        }
        let last = &mut rounds[6..];
        last.sort_by(f64::total_cmp);
        (last[2] + last[3]) / 2.0
    };
    let sampled = time(64, &mut |x, z| {
        black_box(terrain.noise_biomes(&source, x, z));
    });
    let noise: HashMap<[i32; 2], NoiseBiomes> = (-1..=8)
        .flat_map(|x| (-1..=8).map(move |z| [x, z]))
        .map(|[x, z]| ([x, z], terrain.noise_biomes(&source, x, z)))
        .collect();
    let zoomed = time(64, &mut |x, z| {
        let around = std::array::from_fn(|i| &noise[&[x + i as i32 % 3 - 1, z + i as i32 / 3 - 1]]);
        black_box(terrain.biomes(x, z, around));
    });
    println!("noise_biomes {sampled:.3} ms/chunk, biomes {zoomed:.3} ms/chunk");
}
