//! The blocks of whole chunks against vanilla 26.4.1: the digests come from a Java
//! program, outside the repository, which runs `ChunkTerrainBuilder.fillColumn` on the
//! same chunks, with the same seeds, the same `worldgen` files and the same biomes.

use std::{hint::black_box, path::Path, time::Instant};

use blazerod_worldgen::{
    biome::ChunkBiomes,
    density::Registries,
    terrain::{Biome, ChunkBlocks, Rules, Terrain},
};
use serde_json::Value;

mod common;
use common::Digest;

const CASES: &str = include_str!("data/material.json");

fn entries() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    serde_json::from_str(&text).unwrap()
}

/// The terrain and rules of a case, its `overrides` written over the named settings.
fn load(case: &Value) -> (Terrain, Rules) {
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
    let min_y = number("min_y") as i32;
    let terrain = Terrain::new(&registries, name, number("seed"), min_y, height).unwrap();
    let biomes: Vec<Biome> = case["biomes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|biome| Biome {
            name: biome["name"].as_str().unwrap().to_owned(),
            temperature: biome["temperature"].as_f64().unwrap() as f32,
            frozen: biome["frozen"].as_bool().unwrap(),
        })
        .collect();
    let rules = terrain.rules(&registries, &biomes).unwrap();
    (terrain, rules)
}

/// The biomes of the Java program: one for each cell of 4 by 8 by 4 blocks, so that
/// every rule of every biome is met.
fn biome(count: usize, x: i32, y: i32, z: i32) -> usize {
    fn mix(i: i64) -> i64 {
        let mut z = (i as u64).wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) as i64
    }
    let cell = mix(mix(mix(i64::from(x >> 2)) ^ i64::from(y >> 3)) ^ i64::from(z >> 2));
    (cell as u64 % count as u64) as usize
}

fn hash(text: &str) -> u64 {
    let mut digest = Digest::new();
    text.bytes().for_each(|b| digest.add(u64::from(b)));
    digest.0
}

/// The blocks and the ones to process, column after column.
fn add(digest: &mut Digest, rules: &Rules, chunk: &ChunkBlocks) {
    let names = rules.blocks().iter().map(|block| {
        let mut name = block.id.clone();
        let mut properties = block.properties.clone();
        properties.sort();
        for (key, value) in properties {
            name += &format!("|{key}={value}");
        }
        hash(&name)
    });
    let names: Vec<u64> = names.collect();
    let terrain = chunk.terrain();
    for x in 0..16 {
        for z in 0..16 {
            for y in terrain.min_y()..terrain.min_y() + terrain.height() as i32 {
                digest.add(names[usize::from(chunk.block(x, y, z).0)]);
                digest.add(u64::from(chunk.post_process(x, y, z)));
            }
        }
    }
}

#[test]
fn chunks_of_every_dimension_match_vanilla() {
    let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
    let mut differences = Vec::new();
    for case in &cases {
        let (terrain, rules) = load(case);
        let count = case["biomes"].as_array().unwrap().len();
        let mut digest = Digest::new();
        for chunk in case["chunks"].as_array().unwrap() {
            let [x, z] = [0, 1].map(|i| chunk[i].as_i64().unwrap() as i32);
            let number = |key: &str| case[key].as_i64().unwrap() as i32;
            let biomes =
                ChunkBiomes::from_fn(x, z, number("min_y"), number("height") as u32, |x, y, z| {
                    biome(count, x, y, z) as u16
                });
            let chunk = terrain.blocks(&rules, x, z, &biomes);
            add(&mut digest, &rules, &chunk);
        }
        if format!("{:x}", digest.0) != case["digest"].as_str().unwrap() {
            differences.push(format!("{} {}", case["settings"], case["seed"]));
        }
    }
    assert!(cases.len() > 5, "{} cases", cases.len());
    assert!(differences.is_empty(), "differ: {differences:#?}");
}

#[test]
fn rules_which_cannot_be_applied_are_refused() {
    let stone = r#"{"type":"block","result_state":"minecraft:stone"}"#;
    let condition =
        |if_true: &str| format!(r#"{{"type":"condition","if_true":{if_true},"then_run":{stone}}}"#);
    // Each level reads the one before twice.
    let mut shared = vec![("test:s0".to_owned(), stone.to_owned())];
    // Too deep through references only: serde refuses such nesting in one document.
    for i in 1..300 {
        let json = format!(r#"{{"type":"sequence","sequence":["test:n{}"]}}"#, i + 1);
        shared.push((format!("test:n{i}"), json));
    }
    shared.push(("test:n300".to_owned(), stone.to_owned()));
    for i in 1..30 {
        let before = i - 1;
        let json =
            format!(r#"{{"type":"sequence","sequence":["test:s{before}","test:s{before}"]}}"#);
        shared.push((format!("test:s{i}"), json));
    }
    let refused = [
        ("reference cycle", r#""test:loop""#.to_owned()),
        (
            "unknown material rule: minecraft:nope",
            r#""nope""#.to_owned(),
        ),
        (
            "unknown material rule type",
            r#"{"type":"nope"}"#.to_owned(),
        ),
        (
            "invalid sequence",
            r#"{"type":"sequence","sequence":[]}"#.to_owned(),
        ),
        (
            "unknown material condition: minecraft:nope",
            condition(r#""nope""#),
        ),
        (
            "unknown material condition type",
            condition(r#"{"type":"nope"}"#),
        ),
        (
            "biome tags are not supported",
            condition(r##"{"type":"biome","biome_is":"#minecraft:is_ocean"}"##),
        ),
        (
            "unknown noise",
            condition(
                r#"{"type":"noise_threshold","noise":"nope","min_threshold":0,"max_threshold":1}"#,
            ),
        ),
        (
            "invalid surface_depth_multiplier",
            condition(
                r#"{"type":"water","offset":0,"surface_depth_multiplier":21,"add_stone_depth":false}"#,
            ),
        ),
        ("nested rules", r#""test:n1""#.to_owned()),
        ("too large", r#""test:s29""#.to_owned()),
        // An entry which is only the name of another one, a chain of which used to
        // overflow the stack.
        ("test:a0: not a JSON object", r#""test:a0""#.to_owned()),
        ("test:a0: not a JSON object", condition(r#""test:a0""#)),
        (
            "unknown biome: minecraft:nowhere",
            condition(r#"{"type":"biome","biome_is":["nowhere"]}"#),
        ),
        (
            "invalid result_state",
            r#"{"type":"block","result_state":"minecraft:not_a_block"}"#.to_owned(),
        ),
    ];
    for (expected, rule) in &refused {
        let mut entries = entries();
        entries["worldgen/material_rule"]["test:loop"] =
            r#"{"type":"sequence","sequence":["test:loop"]}"#.into();
        for (name, json) in &shared {
            entries["worldgen/material_rule"][name] = json.clone().into();
        }
        for registry in ["worldgen/material_rule", "worldgen/material_condition"] {
            for i in 0..5000 {
                let next = format!(r#""test:a{}""#, i + 1);
                entries[registry][format!("test:a{i}")] = next.into();
            }
        }
        let all = &mut entries["worldgen/noise_settings"];
        let key = match all.get("minecraft:overworld") {
            Some(_) => "minecraft:overworld",
            None => "overworld",
        };
        let mut settings: Value = serde_json::from_str(all[key].as_str().unwrap()).unwrap();
        settings["material_rule"] = serde_json::from_str(rule).unwrap();
        all[key] = Value::String(settings.to_string());
        let registries = Registries::from_entries(&entries).unwrap();
        let terrain = Terrain::new(&registries, "minecraft:overworld", 0, -64, 384).unwrap();
        let error = terrain.rules(&registries, &[]).unwrap_err().to_string();
        assert!(error.contains(expected), "{expected}: {error}");
    }
}

/// The deepest rules which load hold on the smallest stack of a thread (1 MiB, the main one on
/// Windows), in a debug build too: loading and applying them recurse. Tests build this crate at
/// `opt-level = 1`, where this takes 129 KiB against 705 KiB in a debug build (measured on
/// Windows): 192 KiB here keeps the margin which 1 MiB leaves to a debug build.
#[test]
fn the_deepest_rules_hold_on_a_small_stack() {
    let load = |kind: &str, levels: usize| {
        let mut entries = entries();
        let stone = r#"{"type":"block","result_state":"minecraft:stone"}"#;
        let vein = r#"{"type":"ore_vein","ore_block":"minecraft:iron_ore",
            "raw_ore_block":"minecraft:raw_iron_block","filler_block":"minecraft:tuff",
            "raw_ore_chance":0.5,"density":"minecraft:overworld/ore_vein/iron_density",
            "richness":"minecraft:overworld/ore_vein/richness",
            "filler_gap":"minecraft:overworld/ore_vein/gap"}"#;
        // `levels` named nodes, each holding the next one.
        for i in 1..levels {
            let (registry, json) = match kind {
                "not" => (
                    "worldgen/material_condition",
                    format!(r#"{{"type":"not","invert":"test:{}"}}"#, i + 1),
                ),
                _ => (
                    "worldgen/material_rule",
                    format!(r#"{{"type":"sequence","sequence":["test:{}"]}}"#, i + 1),
                ),
            };
            entries[registry][format!("test:{i}")] = json.into();
        }
        entries["worldgen/material_condition"][format!("test:{levels}")] =
            r#"{"type":"steep"}"#.into();
        entries["worldgen/material_rule"][format!("test:{levels}")] = match kind {
            "vein" => vein.into(),
            _ => stone.into(),
        };
        let rule = match kind {
            "not" => serde_json::json!({
                "type": "condition",
                "if_true": "test:1",
                "then_run": { "type": "block", "result_state": "minecraft:stone" },
            }),
            _ => serde_json::json!("test:1"),
        };
        let all = &mut entries["worldgen/noise_settings"];
        let key = match all.get("minecraft:overworld") {
            Some(_) => "minecraft:overworld",
            None => "overworld",
        };
        let mut settings: Value = serde_json::from_str(all[key].as_str().unwrap()).unwrap();
        settings["material_rule"] = rule;
        all[key] = Value::String(settings.to_string());
        let registries = Registries::from_entries(&entries).unwrap();
        let terrain = Terrain::new(&registries, "minecraft:overworld", 0, -64, 384).unwrap();
        let rules = terrain.rules(&registries, &[]);
        rules.map(|rules| {
            let biomes = ChunkBiomes::from_fn(0, 0, -64, 384, |_, _, _| 0);
            terrain.blocks(&rules, 0, 0, &biomes);
        })
    };
    std::thread::scope(|scope| {
        let small = std::thread::Builder::new().stack_size(192 << 10);
        let thread = small.spawn_scoped(scope, move || {
            // A condition and its rule take one of the 64 levels.
            for (kind, deepest) in [("sequence", 64), ("vein", 64), ("not", 63)] {
                load(kind, deepest).unwrap();
                let error = load(kind, deepest + 1).unwrap_err().to_string();
                assert!(
                    error.contains("nested") || error.contains("too large"),
                    "{kind}: {error}"
                );
            }
        });
        thread.unwrap().join().unwrap();
    });
}

/// Times whole chunks, then the part of them `Terrain::chunk` takes alone.
#[test]
#[ignore = "measurement"]
fn bench_blocks() {
    let registries = Registries::from_entries(&entries()).unwrap();
    for (name, biome, temperature, min_y, height) in [
        ("overworld", "plains", 0.8, -64, 384),
        ("overworld", "badlands", 2.0, -64, 384),
        ("nether", "nether_wastes", 2.0, 0, 128),
        ("end", "the_end", 0.5, 0, 128),
    ] {
        let terrain = Terrain::new(&registries, name, 1, min_y, height).unwrap();
        let name = format!("minecraft:{biome}");
        // The one every block is in, then all those the rules may name.
        let cases: Vec<Value> = serde_json::from_str(CASES).unwrap();
        let mut biomes = vec![Biome {
            name: name.clone(),
            temperature,
            frozen: false,
        }];
        for other in cases[0]["biomes"].as_array().unwrap() {
            if other["name"] != name.as_str() {
                biomes.push(Biome {
                    name: other["name"].as_str().unwrap().to_owned(),
                    temperature,
                    frozen: false,
                });
            }
        }
        let rules = terrain.rules(&registries, &biomes).unwrap();
        let time = |run: &dyn Fn(i32, i32)| {
            let mut rounds = [0.0; 24];
            for round in &mut rounds {
                let start = Instant::now();
                (0..64).for_each(|i| run(i % 8 * 3, i / 8 * 3));
                *round = start.elapsed().as_secs_f64() * 1e3 / 64.0;
            }
            let last = &mut rounds[12..];
            last.sort_by(f64::total_cmp);
            (last[5] + last[6]) / 2.0
        };
        let first = time(&|x, z| {
            black_box(terrain.chunk(x, z));
        });
        let whole = time(&|x, z| {
            let biomes = ChunkBiomes::from_fn(x, z, min_y, height, |_, _, _| 0);
            black_box(terrain.blocks(&rules, x, z, &biomes));
        });
        println!("{name}: {whole:.2} ms/chunk, of which {first:.2} before the rules");
    }
}
