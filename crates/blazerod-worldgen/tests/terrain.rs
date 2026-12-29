//! The first step of chunks against vanilla 26.4.1: the digests come from a Java program,
//! outside the repository, which calls `NoiseChunk.prepareColumn` on the same chunks,
//! with the same seeds and the same `worldgen` files.

use std::{hint::black_box, path::Path, time::Instant};

use blazerod_worldgen::{
    density::Registries,
    terrain::{ChunkTerrain, Substance, Terrain},
};
use serde_json::Value;

mod common;
mod vanilla;
use common::Digest;

const CASES: &str = include_str!("data/terrain.json");

fn cases() -> Vec<Value> {
    let mut cases: Value = serde_json::from_str(CASES).unwrap();
    vanilla::resolve(&mut cases, &entries());
    serde_json::from_value(cases).unwrap()
}

fn entries() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    serde_json::from_str(&text).unwrap()
}

/// The terrain of a case, its `overrides` written over the named settings.
fn terrain(case: &Value) -> Terrain {
    let mut entries = entries();
    let name = case["settings"].as_str().unwrap();
    if let Some(overrides) = case["overrides"].as_object() {
        let all = &mut entries["worldgen/noise_settings"];
        let key = match all.get(name) {
            Some(_) => name,
            None => name.trim_start_matches("minecraft:"),
        };
        let mut settings: Value = serde_json::from_str(all[key].as_str().unwrap()).unwrap();
        for (field, value) in overrides {
            settings[field] = value.clone();
        }
        all[key] = Value::String(settings.to_string());
    }
    let registries = Registries::from_entries(&entries).unwrap();
    let number = |key: &str| case[key].as_i64().unwrap();
    let height = u32::try_from(number("height")).unwrap();
    Terrain::new(
        &registries,
        name,
        number("seed"),
        number("min_y") as i32,
        height,
    )
    .unwrap()
}

fn chunks(case: &Value) -> impl Iterator<Item = (i32, i32)> {
    let chunks = case["chunks"].as_array().unwrap().iter();
    chunks.map(|c| (c[0].as_i64().unwrap() as i32, c[1].as_i64().unwrap() as i32))
}

/// The blocks, fluid updates and `_WG` heightmaps, column after column.
fn add(digest: &mut Digest, terrain: &Terrain, chunk: &ChunkTerrain) {
    for x in 0..16 {
        for z in 0..16 {
            for y in chunk.min_y()..chunk.min_y() + chunk.height() as i32 {
                let code = match chunk.block(x, y, z) {
                    Substance::Air => 0,
                    Substance::Solid => 1,
                    Substance::DefaultFluid => 2,
                    Substance::Lava => 3,
                };
                digest.add(code + 8 * u64::from(chunk.fluid_update(x, y, z)));
            }
            let surface = chunk.height_of(x, z, |block| !terrain.is_air(block));
            let floor = chunk.height_of(x, z, |block| block == Substance::Solid);
            digest.add((surface + 100_000) as u64);
            digest.add((floor + 100_000) as u64);
        }
    }
}

#[test]
fn chunks_of_every_dimension_match_vanilla() {
    let cases = cases();
    let mut differences = Vec::new();
    for case in &cases {
        let terrain = terrain(case);
        let mut digest = Digest::new();
        for (x, z) in chunks(case) {
            add(&mut digest, &terrain, &terrain.chunk(x, z));
        }
        if format!("{:x}", digest.0) != case["digest"].as_str().unwrap() {
            differences.push(format!("{} {}", case["settings"], case["seed"]));
        }
    }
    assert!(cases.len() > 10, "{} cases", cases.len());
    assert!(differences.is_empty(), "differ: {differences:#?}");
}

#[test]
fn threads_build_the_same_chunks() {
    let cases = cases();
    let terrain = terrain(&cases[0]);
    let digest = |x: i32| {
        let mut digest = Digest::new();
        add(&mut digest, &terrain, &terrain.chunk(x, -x));
        digest.0
    };
    let alone: Vec<u64> = (0..4).map(digest).collect();
    let together: Vec<u64> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..4)
            .rev()
            .map(|x| scope.spawn(move || digest(x)))
            .collect();
        let digests = threads.into_iter().rev().map(|t| t.join().unwrap());
        digests.collect()
    });
    assert_eq!(together, alone);
}

#[test]
fn settings_which_cannot_be_generated_are_refused() {
    let refused = |overrides: Value| {
        let mut entries = entries();
        let all = &mut entries["worldgen/noise_settings"];
        let mut settings: Value =
            serde_json::from_str(all["minecraft:overworld"].as_str().unwrap()).unwrap();
        for (field, value) in overrides.as_object().unwrap() {
            settings[field] = value.clone();
        }
        all["minecraft:overworld"] = Value::String(settings.to_string());
        let registries = Registries::from_entries(&entries).unwrap();
        let terrain = Terrain::new(&registries, "overworld", 0, -64, 384);
        terrain.unwrap_err().to_string()
    };
    let noise = refused(serde_json::json!({ "noise": { "min_y": -60, "height": 384 } }));
    assert!(noise.contains("whole sections"), "{noise}");
    for fluid in [
        serde_json::json!(3),
        serde_json::json!("minecraft:not_a_block"),
    ] {
        let fluid = refused(serde_json::json!({ "default_fluid": fluid }));
        assert!(fluid.contains("default_fluid"), "{fluid}");
    }
    let upscale = serde_json::json!({
        "type": "minecraft:upscale",
        "input": 1.0,
        "x": { "mode": "interpolate_linear", "cell_size": 8 },
        "y": { "mode": "interpolate_linear", "cell_size": 8 },
        "z": { "mode": "interpolate_linear", "cell_size": 8 },
    });
    let aquifers = serde_json::json!({ "aquifers": {
        "barrier": 0, "fluid_level_floodedness": 0, "fluid_level_spread": 0,
        "lava": 0, "exclusion": 0, "surface_level": upscale,
    } });
    let upscale = refused(aquifers);
    assert!(upscale.contains("surface_level"), "{upscale}");
}

#[test]
#[ignore = "measurement"]
fn bench_chunks() {
    let registries = Registries::from_entries(&entries()).unwrap();
    for (name, min_y, height) in [("overworld", -64, 384), ("nether", 0, 128), ("end", 0, 128)] {
        let terrain = Terrain::new(&registries, name, 1, min_y, height).unwrap();
        // Many short rounds: their median moves less than a few long ones on a busy
        // machine.
        let mut rounds: Vec<f64> = (0..300)
            .map(|round| {
                let start = Instant::now();
                for i in 0..8 {
                    black_box(terrain.chunk((round % 8 * 8 + i) % 8 * 3, round % 8 * 3));
                }
                start.elapsed().as_secs_f64() * 1e3 / 8.0
            })
            .collect();
        rounds.sort_by(f64::total_cmp);
        println!("{name}: {:.2} ms/chunk", rounds[150]);
    }
}

#[test]
#[should_panic(expected = "nothing at")]
fn a_reference_to_nothing_fails() {
    let mut case =
        serde_json::json!({"$vanilla": ["worldgen/noise_settings", "minecraft:overworld", "/no"]});
    vanilla::resolve(&mut case, &entries());
}
