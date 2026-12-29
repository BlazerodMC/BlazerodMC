//! The carving masks of chunks against vanilla 26.4.1: the digests come from a Java
//! program, outside the repository, which calls
//! `NoiseBasedChunkGenerator.generateCarvingMask` on the same chunks, with the same
//! seeds, biome sources and `worldgen` files (some with other carvers, which it gives to
//! every biome, or one list to one half of them and another to the other). Those of
//! whole chunks are of `ChunkTerrainBuilder.fillChunk` with that mask, over biomes
//! made as vanilla makes them.

use std::path::Path;

use blazerod_worldgen::{
    biome::{BiomeSource, SourceClimates},
    density::Registries,
    terrain::{Biome, Carvers, CarvingMask, ChunkBlocks, Rules, Terrain},
};
use serde_json::Value;

mod common;
use common::Digest;

fn entries() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    serde_json::from_str(&text).unwrap()
}

/// The biomes of the datapack, as the registry of a world would list them.
fn biomes(entries: &Value) -> Vec<Biome> {
    let names = entries["worldgen/biome"].as_object().unwrap().keys();
    let entry = |name: &String| {
        let json = entries["worldgen/biome"][name].as_str().unwrap();
        let json: Value = serde_json::from_str(json).unwrap();
        Biome {
            name: name.clone(),
            temperature: json["temperature"].as_f64().unwrap() as f32,
            frozen: json["temperature_modifier"] == "frozen",
        }
    };
    names.map(entry).collect()
}

/// Gives the biomes the carvers of `lists`, in turn over the sorted registry.
fn give(entries: &mut Value, lists: &[Value]) {
    let biomes = entries["worldgen/biome"].as_object_mut().unwrap();
    for (biome, list) in biomes.values_mut().zip(lists.iter().cycle()) {
        let mut json: Value = serde_json::from_str(biome.as_str().unwrap()).unwrap();
        json["carvers"] = list.clone();
        *biome = Value::String(json.to_string());
    }
}

struct World {
    terrain: Terrain,
    carvers: Carvers,
    source: BiomeSource,
    rules: Rules,
}

fn load(case: &Value) -> World {
    let mut entries = entries();
    if let Some(list) = case.get("carvers") {
        give(&mut entries, std::slice::from_ref(list));
    }
    if let Some(lists) = case.get("split") {
        give(&mut entries, lists.as_array().unwrap());
    }
    let registries = Registries::from_entries(&entries).unwrap();
    let biomes = biomes(&entries);
    let number = |key: &str| case[key].as_i64().unwrap();
    let height = u32::try_from(number("height")).unwrap();
    let settings = case["settings"].as_str().unwrap();
    let min_y = number("min_y") as i32;
    let terrain = Terrain::new(&registries, settings, number("seed"), min_y, height).unwrap();
    let carvers = terrain.carvers(&registries, &biomes).unwrap();
    let source = BiomeSource::from_json(&registries, &case["source"], &biomes).unwrap();
    let rules = terrain.rules(&registries, &biomes).unwrap();
    World {
        rules,
        terrain,
        carvers,
        source,
    }
}

impl World {
    fn mask(&self, chunk: &Value) -> CarvingMask {
        let [x, z] = [0, 1].map(|i| chunk[i].as_i64().unwrap() as i32);
        self.terrain.carving_mask(&self.carvers, &self.source, x, z)
    }

    /// The whole chunk as a server builds it, with its carvers or without.
    fn chunk(&self, chunk: &Value, carved: bool) -> ChunkBlocks {
        let [x, z] = [0, 1].map(|i| chunk[i].as_i64().unwrap() as i32);
        let around: [_; 9] = std::array::from_fn(|i| {
            let [dx, dz] = [i as i32 % 3 - 1, i as i32 / 3 - 1];
            self.terrain.noise_biomes(&self.source, x + dx, z + dz)
        });
        let biomes = self.terrain.biomes(x, z, around.each_ref());
        if !carved {
            return self.terrain.blocks(&self.rules, x, z, &biomes);
        }
        let mask = self.mask(chunk);
        self.terrain
            .carved_blocks(&self.rules, x, z, &biomes, &mask)
    }
}

/// The carved blocks, column after column, and how many there are after each chunk.
fn digest(case: &Value) -> (String, u64) {
    let world = load(case);
    let number = |key: &str| case[key].as_i64().unwrap() as i32;
    let (min_y, height) = (number("min_y"), number("height"));
    let mut digest = Digest::new();
    let mut total = 0;
    for chunk in case["chunks"].as_array().unwrap() {
        let mask = world.mask(chunk);
        for x in 0..16 {
            for z in 0..16 {
                for y in min_y..min_y + height {
                    if mask.is_carved(x, y, z) {
                        digest.add(((y + 4096) as u64) * 256 + (x * 16 + z) as u64);
                        total += 1;
                    }
                }
            }
        }
        digest.add(total);
    }
    (format!("{:x}", digest.0), total)
}

/// The committed cases, or those of the larger file from the same program which the
/// variable names, not committed.
fn cases(variable: &str, committed: &str) -> Vec<Value> {
    let text = std::env::var(variable).map_or_else(
        |_| committed.to_owned(),
        |path| std::fs::read_to_string(path).unwrap(),
    );
    serde_json::from_str(&text).unwrap()
}

fn hash(text: &str) -> u64 {
    let mut digest = Digest::new();
    text.bytes().for_each(|b| digest.add(u64::from(b)));
    digest.0
}

/// The blocks of the chunks of a case and the ones to process, column after column.
fn blocks_digest(case: &Value) -> String {
    let world = load(case);
    let names = world.rules.blocks().iter().map(|block| {
        let mut name = block.id.clone();
        let mut properties = block.properties.clone();
        properties.sort();
        for (key, value) in properties {
            name += &format!("|{key}={value}");
        }
        hash(&name)
    });
    let names: Vec<u64> = names.collect();
    let mut digest = Digest::new();
    for chunk in case["chunks"].as_array().unwrap() {
        let blocks = world.chunk(chunk, true);
        let terrain = blocks.terrain();
        for x in 0..16 {
            for z in 0..16 {
                for y in terrain.min_y()..terrain.min_y() + terrain.height() as i32 {
                    digest.add(names[usize::from(blocks.block(x, y, z).0)]);
                    digest.add(u64::from(blocks.post_process(x, y, z)));
                }
            }
        }
    }
    format!("{:x}", digest.0)
}

#[test]
fn carved_chunks_match_vanilla() {
    let cases = cases("CARVED_CASES", include_str!("data/carved.json"));
    let differences: Vec<String> = cases
        .iter()
        .enumerate()
        .filter(|(_, case)| blocks_digest(case) != case["digest"].as_str().unwrap())
        .map(|(i, case)| format!("case {i}: {} {}", case["settings"], case["source"]))
        .collect();
    assert!(cases.len() > 10, "{} cases", cases.len());
    assert!(differences.is_empty(), "differ: {differences:#?}");
}

#[test]
fn masks_match_vanilla() {
    let cases = cases("CARVER_CASES", include_str!("data/carver.json"));
    let mut differences = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let (digest, total) = digest(case);
        if digest != case["digest"].as_str().unwrap() {
            let vanilla = &case["carved"];
            differences.push(format!("case {i}: {total} blocks, vanilla {vanilla}"));
        }
    }
    assert!(cases.len() > 10, "{} cases", cases.len());
    assert!(differences.is_empty(), "differ: {differences:#?}");
}

/// Chunks asked one after the other share their sources: what is kept of them must not
/// change a mask, however the chunks come.
#[test]
fn kept_climates_change_no_mask() {
    for case in cases("CARVER_CASES", include_str!("data/carver.json")) {
        let world = load(&case);
        let kept = SourceClimates::default();
        let origin = &case["chunks"].as_array().unwrap()[0];
        let [x, z] = [0, 1].map(|i| origin[i].as_i64().unwrap() as i32);
        // Neighbours, one far enough to take the slots of the first ones, and back.
        for [dx, dz] in [[0, 0], [1, 0], [0, 1], [-1, -1], [256, 0], [0, 0]] {
            let (x, z) = (x.wrapping_add(dx), z.wrapping_add(dz));
            let (terrain, carvers, source) = (&world.terrain, &world.carvers, &world.source);
            let alone = terrain.carving_mask(carvers, source, x, z);
            let shared = terrain.carving_mask_kept(carvers, source, &kept, x, z);
            assert!(alone == shared, "{case}: chunk {x}, {z}");
        }
    }
}

/// A cave carver which vanilla reads, with `changes` written over it.
fn cave(changes: Value) -> Value {
    let mut cave = serde_json::json!({
        "type": "minecraft:cave", "probability": 1.0, "y": {"absolute": 20}, "count": 1,
        "thickness": 2.0, "room_vertical_radius_multiplier": 1.0,
        "horizontal_radius_multiplier": 1.0, "vertical_radius_multiplier": 1.0,
        "floor_level": -0.7,
    });
    for (key, value) in changes.as_object().unwrap() {
        cave[key] = value.clone();
    }
    cave
}

/// A canyon carver which vanilla reads, with `changes` written over its shape.
fn canyon(changes: Value) -> Value {
    let mut canyon = serde_json::json!({
        "type": "minecraft:canyon", "probability": 1.0, "y": {"absolute": 20},
        "vertical_rotation": 0.0,
        "shape": {
            "distance_factor": 1.0, "thickness": 2.0, "width_smoothness": 3,
            "horizontal_radius_factor": 1.0, "vertical_radius_default_factor": 1.0,
            "vertical_radius_center_factor": 0.0, "y_scale": 3.0,
        },
    });
    for (key, value) in changes.as_object().unwrap() {
        canyon["shape"][key] = value.clone();
    }
    canyon
}

fn loaded(list: Value) -> Result<(Terrain, Carvers, Vec<Biome>, Registries), String> {
    let mut entries = entries();
    give(&mut entries, &[list]);
    let registries = Registries::from_entries(&entries).unwrap();
    let biomes = biomes(&entries);
    let terrain = Terrain::new(&registries, "overworld", 7, -64, 384).unwrap();
    let carvers = terrain
        .carvers(&registries, &biomes)
        .map_err(|e| e.to_string())?;
    Ok((terrain, carvers, biomes, registries))
}

#[test]
fn carvers_which_cannot_be_used_are_refused() {
    use serde_json::json;
    let refused = [
        ("unknown carver minecraft:nope", json!(["nope"])),
        ("unknown carver #minecraft:caves", json!("#minecraft:caves")),
        (
            "unknown carver type",
            json!([cave(json!({"type": "nope"}))]),
        ),
        (
            "invalid probability",
            json!([cave(json!({"probability": 1.5}))]),
        ),
        ("invalid y", json!([cave(json!({"y": 3}))])),
        // Its bounds stay within the limit, its draws do not.
        (
            "more than 256 caves",
            json!([cave(
                json!({"count": {"type": "clamped", "min_inclusive": 1000000,
                "max_inclusive": 2000000, "source": {"type": "uniform",
                "min_inclusive": 0, "max_inclusive": 10}}})
            )]),
        ),
        (
            "distance_factor above",
            json!([canyon(json!({"distance_factor": {"type": "trapezoid",
                "min": 0.0, "max": 1.0, "plateau": -1000.0}}))]),
        ),
        (
            "distance_factor above",
            json!([canyon(json!({"distance_factor": {"type": "uniform",
                "min_inclusive": -3e38, "max_exclusive": 3e38}}))]),
        ),
        ("invalid count", json!([cave(json!({"count": -1}))])),
        (
            "more than 256 caves",
            json!([cave(json!({"count": i32::MAX}))]),
        ),
        (
            "invalid thickness",
            json!([cave(json!({"thickness": -1.0}))]),
        ),
        (
            "invalid floor_level",
            json!([cave(json!({"floor_level": 1.5}))]),
        ),
        (
            "invalid weird_thickness_bias",
            json!([cave(json!({"weird_thickness_bias": "yes"}))]),
        ),
        (
            "invalid horizontal_radius_multiplier",
            json!([cave(json!({"horizontal_radius_multiplier": null}))]),
        ),
        (
            "distance_factor above 16",
            json!([canyon(json!({"distance_factor": 1e9}))]),
        ),
        (
            "invalid width_smoothness",
            json!([canyon(json!({"width_smoothness": 0}))]),
        ),
        ("invalid y_scale", json!([canyon(json!({"y_scale": 1e39}))])),
        ("more than 32 carvers", json!(vec!["cave"; 33])),
    ];
    for (message, list) in refused {
        let error = loaded(list).map(|_| ()).unwrap_err();
        assert!(error.contains(message), "{message}: {error}");
    }
    let terrain = loaded(json!([])).unwrap().0;
    let registries = Registries::from_entries(&entries()).unwrap();
    let unknown = [Biome {
        name: "test:nowhere".into(),
        temperature: 0.5,
        frozen: false,
    }];
    let error = terrain.carvers(&registries, &unknown).unwrap_err();
    assert!(error.to_string().contains("unknown biome"), "{error}");
}

/// Radii, rotations and lengths which make no sense: no panic, and an end.
#[test]
fn absurd_shapes_are_carved() {
    use serde_json::json;
    let lists = [
        cave(
            json!({"thickness": 3e38, "start_vertical_radius_multiplier": 3e38,
            "horizontal_radius_multiplier": 3e38, "vertical_radius_multiplier": -3e38}),
        ),
        cave(
            json!({"thickness": {"type": "uniform", "min_inclusive": 0.0, "max_exclusive": 3e38},
            "weird_thickness_bias": true,
            "room_vertical_radius_multiplier": {"type": "uniform",
                "min_inclusive": -3e38, "max_exclusive": 3e38}}),
        ),
        canyon(
            json!({"thickness": -3e38, "y_scale": 0.0, "distance_factor": 16.0,
            "horizontal_radius_factor": 3e38, "vertical_radius_center_factor": 3e38}),
        ),
        canyon(json!({"distance_factor": -3e38})),
    ];
    for carver in lists {
        let (terrain, carvers, biomes, registries) = loaded(json!([carver])).unwrap();
        let plains = json!({"type": "fixed", "biome": "plains"});
        let source = BiomeSource::from_json(&registries, &plains, &biomes).unwrap();
        terrain.carving_mask(&carvers, &source, 1_874_999, -1_875_000);
    }
}

#[test]
#[ignore = "measurement"]
fn bench_chunks() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/carved.json")).unwrap();
    for (name, case) in [("overworld", &cases[0]), ("nether", &cases[4])] {
        let world = load(case);
        // Alternated, so that both meet the same load.
        let mut rounds = [Vec::new(), Vec::new()];
        for round in 0..100 {
            for (carved, times) in [false, true].into_iter().zip(&mut rounds) {
                let start = std::time::Instant::now();
                for i in 0..4 {
                    let chunk = serde_json::json!([round * 4 + i, round % 7 * 3]);
                    std::hint::black_box(world.chunk(&chunk, carved));
                }
                times.push(start.elapsed().as_secs_f64() * 1e3 / 4.0);
            }
        }
        for (what, mut times) in ["without carvers", "carved"].into_iter().zip(rounds) {
            times.sort_by(f64::total_cmp);
            println!(
                "{name} {what}: {:.2} ms/chunk (p25 {:.2}, p75 {:.2})",
                times[50], times[25], times[75]
            );
        }
    }
}

#[test]
#[ignore = "measurement"]
fn bench_masks() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/carver.json")).unwrap();
    for (name, case) in [("overworld", &cases[0]), ("nether", &cases[5])] {
        let world = load(case);
        // Many short rounds: their median moves less than a few long ones on a busy
        // machine.
        let mut rounds: Vec<f64> = (0..200)
            .map(|round| {
                let start = std::time::Instant::now();
                for i in 0..4 {
                    let chunk = serde_json::json!([round * 4 + i, round % 7 * 3]);
                    std::hint::black_box(world.mask(&chunk));
                }
                start.elapsed().as_secs_f64() * 1e3 / 4.0
            })
            .collect();
        rounds.sort_by(f64::total_cmp);
        println!(
            "{name}: {:.2} ms/chunk (p25 {:.2}, p75 {:.2})",
            rounds[100], rounds[50], rounds[150]
        );
    }
}
