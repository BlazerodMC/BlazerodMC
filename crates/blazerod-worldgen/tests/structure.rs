//! Where structure sets try to start and which structure they ask first, against vanilla
//! 26.4.1: the numbers come from a Java program, outside the repository, which loads the
//! vanilla datapack and calls `ChunkGeneratorStructureState.createForNormal`,
//! `StructurePlacement.isStructureChunk`, `getRingPositionsFor` and
//! `StructureSet.tryGenerateStartInChunk`.

use std::{num::NonZeroUsize, path::Path, time::Instant};

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_worldgen::{
    biome::BiomeSource,
    density::Registries,
    structure::{
        Attempt, Chosen, Entry, Placement, StructureSet, StructureState, StructureType, Structures,
    },
    terrain::{Biome, Terrain},
};
use serde_json::{Value, json};

mod common;
use common::Digest;

const CASES: &str = include_str!("data/structures.json");

fn read(file: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join(file)).expect("run `cargo xtask vanilla`");
    serde_json::from_str(&text).unwrap()
}

fn cases() -> Value {
    serde_json::from_str(CASES).unwrap()
}

fn biomes() -> Vec<Biome> {
    let biome = |name: &&str| Biome {
        name: (*name).to_owned(),
        temperature: 0.0,
        frozen: false,
    };
    WORLDGEN_BIOME.registry.entries.iter().map(biome).collect()
}

fn threads() -> NonZeroUsize {
    NonZeroUsize::new(4).unwrap()
}

/// The dimensions of vanilla: settings, lowest block, height, biome source.
fn dimension(name: &str) -> (&str, i32, u32, Value) {
    let preset = |name| json!({"type": "minecraft:multi_noise", "preset": name});
    match name {
        "nether" => (name, 0, 256, preset("minecraft:nether")),
        "end" => (name, 0, 256, json!({"type": "minecraft:the_end"})),
        _ => (name, -64, 384, preset("minecraft:overworld")),
    }
}

fn state(
    registries: &Registries,
    (settings, min_y, height, source): (&str, i32, u32, Value),
    seed: i64,
    origin: [i32; 2],
) -> StructureState {
    let biomes = biomes();
    let terrain = Terrain::new(registries, settings, seed, min_y, height).unwrap();
    let source = BiomeSource::from_json(registries, &source, &biomes).unwrap();
    let structures = Structures::load(registries, &biomes).unwrap();
    terrain.structures(structures, &source, origin, threads())
}

fn set_index(state: &StructureState, name: &str) -> usize {
    let sets = &state.structures().sets;
    sets.iter().position(|set| set.name == name).unwrap()
}

/// The count and the digest of the chunks of a square where a set starts.
fn window(state: &StructureState, set: usize, corner: [i32; 2], side: i32) -> (u64, String) {
    let mut digest = Digest::new();
    let mut count = 0;
    for x in corner[0]..corner[0] + side {
        for z in corner[1]..corner[1] + side {
            if state.is_structure_chunk(set, [x, z]) {
                digest.add(i64::from(x) as u64);
                digest.add(i64::from(z) as u64);
                count += 1;
            }
        }
    }
    (count, format!("{:x}", digest.0))
}

fn expected(json: &Value) -> (u64, String) {
    (
        json[0].as_u64().unwrap(),
        json[1].as_str().unwrap().to_owned(),
    )
}

fn chunk(json: &Value) -> [i32; 2] {
    [0, 1].map(|i| json[i].as_i64().unwrap() as i32)
}

fn positions(json: &Value) -> Vec<[i32; 2]> {
    json.as_array().unwrap().iter().map(chunk).collect()
}

/// Every set of the vanilla datapack, in the three dimensions, for six seeds and five
/// squares of chunks up to 30 million blocks away, and the rings of the strongholds.
#[test]
fn the_sets_of_vanilla_start_in_the_chunks_of_vanilla() {
    let file = cases();
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let side = file["side"].as_i64().unwrap() as i32;
    let mut hits = 0;
    for case in file["dimensions"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let seed = case["seed"].as_i64().unwrap();
        let state = state(&registries, dimension(name), seed, [0, 0]);
        let sets = &state.structures().sets;
        let possible = state.possible_sets().iter();
        let possible: Vec<&str> = possible.map(|&set| sets[set].name.as_str()).collect();
        assert_eq!(json!(possible), case["possible"], "{name} {seed}");

        let strongholds = set_index(&state, "minecraft:strongholds");
        match case.get("rings") {
            Some(rings) => {
                let rings = positions(rings);
                assert_eq!(
                    state.ring_positions(strongholds),
                    Some(&rings[..]),
                    "{seed}"
                );
                let held = rings.iter();
                let held = held.filter(|&&at| state.is_structure_chunk(strongholds, at));
                assert_eq!(held.count() as u64, case["ring_hits"].as_u64().unwrap());
            }
            None => assert_eq!(state.ring_positions(strongholds), None, "{name}"),
        }

        assert_eq!(sets.len(), case["sets"].as_object().unwrap().len());
        for (set, entry) in sets.iter().enumerate() {
            let windows = file["windows"].as_array().unwrap().iter();
            for (corner, result) in windows.zip(case["sets"][&entry.name].as_array().unwrap()) {
                let found = window(&state, set, chunk(corner), side);
                hits += found.0;
                let at = format!("{name} {seed} {} {corner}", entry.name);
                assert_eq!(found, expected(result), "{at}");
            }
        }
    }
    assert!(hits > 500_000, "{hits}");
}

/// `datapack_entries.json` with these structure sets in place of vanilla's.
fn with_sets(sets: impl IntoIterator<Item = (String, Value)>) -> Registries {
    let mut entries = read("datapack_entries.json");
    let sets = sets.into_iter();
    entries["worldgen/structure_set"] = sets
        .map(|(name, json)| (name, Value::String(json.to_string())))
        .collect::<serde_json::Map<_, _>>()
        .into();
    Registries::from_entries(&entries).unwrap()
}

fn set_of(placement: Value) -> Value {
    json!({"structures": [{"structure": "minecraft:stronghold", "weight": 1}],
        "placement": placement})
}

/// What no set of vanilla has: every frequency method at several frequencies and grids,
/// and `dimension_origin`.
#[test]
fn other_placements_start_where_those_of_vanilla_do() {
    let file = cases();
    let spreads = file["spreads"].as_array().unwrap();
    let sets = spreads.iter().enumerate().map(|(i, case)| {
        let placement = json!({
            "type": "minecraft:random_spread", "salt": 4321,
            "frequency_reduction_method": case["method"], "frequency": case["frequency"],
            "spacing": case["spacing"], "separation": case["separation"],
            "spread_type": case["spread"],
        });
        (format!("test:{i:04}"), set_of(placement))
    });
    let boundaries = file["boundaries"].as_array().unwrap();
    let narrow = boundaries.iter().enumerate().map(|(i, case)| {
        let placement = json!({
            "type": "minecraft:random_spread", "salt": 0,
            "frequency_reduction_method": "legacy_type_3", "frequency": case["frequency"],
            "spacing": 1, "separation": 0,
        });
        (format!("test:narrow{i}"), set_of(placement))
    });
    let origin = json!({"type": "minecraft:dimension_origin"});
    let sets = sets.chain(narrow);
    let sets = sets.chain([("test:origin".to_owned(), set_of(origin))]);
    let registries = with_sets(sets);
    let plains = json!({"type": "minecraft:fixed", "biome": "minecraft:plains"});
    let dimension = ("overworld", -64, 384, plains);
    let state = state(&registries, dimension, 5, [-7, 12]);
    for (i, case) in spreads.iter().enumerate() {
        let set = set_index(&state, &format!("test:{i:04}"));
        let found = window(&state, set, [-80, -80], 160);
        assert_eq!(found, expected(&case["window"]), "{case}");
    }
    for (i, case) in boundaries.iter().enumerate() {
        let set = set_index(&state, &format!("test:narrow{i}"));
        let keeps = state.is_structure_chunk(set, chunk(&case["chunk"]));
        assert_eq!(keeps, case["keeps"].as_bool().unwrap(), "{case}");
    }
    let set = set_index(&state, "test:origin");
    let found = window(&state, set, [-80, -80], 160);
    assert_eq!(found, expected(&file["origin"]));
}

/// Rings over the sources which draw the search for a preferred biome differently, with
/// shapes vanilla's datapack has no example of.
#[test]
fn rings_are_where_those_of_vanilla_are() {
    let file = cases();
    let checkerboard = json!({"type": "minecraft:checkerboard", "scale": 2,
        "biomes": ["minecraft:plains", "minecraft:desert", "minecraft:desert"]});
    for case in file["rings"].as_array().unwrap() {
        let (source, preferred) = match case["source"].as_str().unwrap() {
            "fixed" => (
                json!({"type": "minecraft:fixed", "biome": "minecraft:plains"}),
                "minecraft:plains",
            ),
            "checkerboard" => (checkerboard.clone(), "minecraft:desert"),
            _ => (
                json!({"type": "minecraft:the_end"}),
                "minecraft:end_highlands",
            ),
        };
        // A structure of the plains would leave the end without rings.
        let structure = if preferred == "minecraft:end_highlands" {
            "minecraft:end_city"
        } else if preferred == "minecraft:desert" {
            "minecraft:desert_pyramid"
        } else {
            "minecraft:village_plains"
        };
        let set = json!({
            "structures": [{"structure": structure, "weight": 1}],
            "placement": {"type": "minecraft:concentric_rings", "salt": 0,
                "distance": case["distance"], "spread": case["spread"],
                "count": case["count"], "preferred_biomes": [preferred]},
        });
        let registries = with_sets([("test:ring".to_owned(), set)]);
        let seed = case["seed"].as_i64().unwrap();
        let state = state(&registries, ("overworld", -64, 384, source), seed, [0, 0]);
        let expected = positions(&case["positions"]);
        assert_eq!(state.ring_positions(0), Some(&expected[..]), "{case}");
    }
}

fn weighted(weights: &[i32]) -> StructureSet {
    let entry = |(structure, &weight)| Entry { structure, weight };
    StructureSet {
        name: "test:weighted".to_owned(),
        entries: weights.iter().enumerate().map(entry).collect(),
        placement: Placement::DimensionOrigin,
    }
}

/// The order in which a set asks its structures, over 400 chunks and six seeds, and
/// where it stops.
#[test]
fn a_set_asks_its_structures_in_the_order_of_vanilla() {
    let seeds: Vec<i64> = cases()["dimensions"].as_array().unwrap()[..6]
        .iter()
        .map(|case| case["seed"].as_i64().unwrap())
        .collect();
    for case in cases()["choices"].as_array().unwrap() {
        let weights: Vec<i32> = case["weights"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w.as_i64().unwrap() as i32)
            .collect();
        let set = weighted(&weights);
        let mut digest = Digest::new();
        for (s, &seed) in seeds.iter().enumerate() {
            for i in 0..400_i32 {
                let (step_x, step_z) = if i < 200 { (1, 1) } else { (93001, 71777) };
                let at = [(i % 20 - 10) * step_x, (i / 20 % 20 - 10) * step_z];
                let mut asked = Vec::new();
                let chosen = set.choose::<()>(seed, at, |structure| {
                    asked.push(structure);
                    Attempt::Cannot
                });
                assert_eq!(chosen, Chosen::Nothing);
                asked.iter().for_each(|&a| digest.add(a as u64));
                if i == 0 {
                    assert_eq!(json!(asked), case["first"][s], "{weights:?} {seed}");
                }
                // The first to say it starts, or not to know, ends the draws.
                for (stop, &stopped) in asked.iter().enumerate() {
                    let ask = |unwritten: bool| {
                        let mut left = stop;
                        set.choose(seed, at, |_| match left.checked_sub(1) {
                            Some(next) => {
                                left = next;
                                Attempt::Cannot
                            }
                            None if unwritten => Attempt::Unwritten,
                            None => Attempt::Start(()),
                        })
                    };
                    assert_eq!(ask(false), Chosen::Start(stopped, ()));
                    assert_eq!(ask(true), Chosen::Unwritten(stopped));
                }
            }
        }
        assert_eq!(
            format!("{:x}", digest.0),
            case["digest"].as_str().unwrap(),
            "{weights:?}"
        );
    }
}

#[test]
fn the_structures_of_vanilla_are_read() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let structures = Structures::load(&registries, &biomes()).unwrap();
    assert_eq!(
        (structures.structures.len(), structures.sets.len()),
        (52, 21)
    );
    let types = &read("registries.json")["minecraft:worldgen/structure_type"]["entries"];
    let types = types.as_object().unwrap();
    assert_eq!(types.len(), StructureType::ALL.len());
    for (kind, name) in StructureType::ALL {
        let id = &types[&format!("minecraft:{name}")]["protocol_id"];
        assert_eq!(id.as_u64(), Some(kind as u64), "{name}");
    }
    let structure = |name: &str| {
        let structures = &structures.structures;
        structures.iter().find(|s| s.name == name).unwrap()
    };
    let city = structure("minecraft:ancient_city");
    assert_eq!(city.kind, StructureType::Jigsaw);
    assert_eq!(city.step, 7, "underground_decoration");
    assert!(!city.biomes.is_empty());
    let treasure = structures.sets.iter();
    let mut treasure = treasure.filter(|set| set.name == "minecraft:buried_treasures");
    let treasure = treasure.next().unwrap();
    assert_eq!(treasure.placement.locate_pos([3, -2]), [57, 0, -23]);
}

#[test]
fn a_pack_which_says_something_unknown_is_refused() {
    let spread = json!({"type": "random_spread", "salt": 1, "spacing": 8, "separation": 2});
    let changed = |key: &str, value: Value| {
        let mut json = spread.clone();
        json[key] = value;
        set_of(json)
    };
    let refused = |sets: Vec<(&str, Value)>, why: &str| {
        let sets = sets.into_iter().map(|(name, json)| (name.to_owned(), json));
        let error = Structures::load(&with_sets(sets), &biomes()).unwrap_err();
        assert!(error.to_string().contains(why), "{error}: not {why}");
    };
    for (key, value, why) in [
        ("type", json!("random_walk"), "unknown placement type"),
        ("spread_type", json!("square"), "unknown spread_type"),
        ("spacing", json!(2), "spacing has to be larger"),
        ("frequency", json!(1.5), "frequency"),
        // Below zero for `Codec.floatRange`, which orders `-0.0` under `0.0`.
        ("frequency", json!(-0.0), "frequency"),
        ("frequency", json!(-1e-60), "frequency"),
        (
            "frequency_reduction_method",
            json!("new"),
            "unknown frequency_reduction_method",
        ),
        ("salt", json!(-1), "is not an integer"),
        ("locate_offset", json!([0, 16, 0]), "is not an integer"),
        (
            "exclusion_zone",
            json!({"other_set": "test:none", "chunk_count": 1}),
            "unknown structure set",
        ),
    ] {
        refused(vec![("test:a", changed(key, value))], why);
    }
    let excluding = |other: &str| {
        changed(
            "exclusion_zone",
            json!({"other_set": other, "chunk_count": 1}),
        )
    };
    refused(
        vec![
            ("test:a", excluding("test:b")),
            ("test:b", excluding("test:a")),
        ],
        "exclusion zone of a set which has one",
    );
    let mut unknown = set_of(spread.clone());
    unknown["structures"][0]["structure"] = json!("test:castle");
    refused(vec![("test:a", unknown)], "unknown structure");

    let structure = json!({"type": "igloo", "biomes": "#minecraft:is_ocean",
        "step": "surface_structures", "spawn_overrides": {}});
    for (key, value, why) in [
        ("type", json!("castle"), "unknown structure type"),
        ("step", json!("roofs"), "unknown step"),
        ("biomes", json!("#minecraft:is_moon"), "unknown biome tag"),
        ("biomes", json!(["minecraft:moon"]), "unknown biome"),
        (
            "terrain_adaptation",
            json!("float"),
            "unknown terrain_adaptation",
        ),
        (
            "spawn_overrides",
            json!({"ghost": {"bounding_box": "piece"}}),
            "unknown spawn override",
        ),
    ] {
        let mut json = structure.clone();
        json[key] = value;
        let mut entries = read("datapack_entries.json");
        entries["worldgen/structure"]["test:s"] = Value::String(json.to_string());
        let registries = Registries::from_entries(&entries).unwrap();
        let error = Structures::load(&registries, &biomes())
            .unwrap_err()
            .to_string();
        assert!(error.contains(why), "{error}: not {why}");
    }
    // What an ocean ruin asks for, each with both ends of its range.
    let ruin = json!({"type": "ocean_ruin", "biomes": "#minecraft:is_ocean",
        "step": "surface_structures", "spawn_overrides": {}, "biome_temp": "cold",
        "large_probability": 0.0, "cluster_probability": 1.0});
    let loaded = |key: &str, value: Value| {
        let mut json = ruin.clone();
        json[key] = value;
        let mut entries = read("datapack_entries.json");
        entries["worldgen/structure"]["test:s"] = Value::String(json.to_string());
        let registries = Registries::from_entries(&entries).unwrap();
        Structures::load(&registries, &biomes()).map(|_| ())
    };
    assert!(loaded("biome_temp", json!("warm")).is_ok());
    for (key, value) in [
        ("biome_temp", json!("lukewarm")),
        ("biome_temp", Value::Null),
        ("large_probability", Value::Null),
        ("large_probability", json!(-0.001)),
        ("large_probability", json!(1.001)),
        ("cluster_probability", json!("0.5")),
        ("cluster_probability", json!(2)),
    ] {
        assert!(loaded(key, value.clone()).is_err(), "{key} {value}");
    }
}

#[test]
fn a_portal_of_setups_out_of_range_is_refused() {
    let setup = json!({"placement": "underground", "air_pocket_probability": 1.0,
        "mossiness": 0.0, "overgrown": false, "vines": false, "can_be_cold": false,
        "replace_with_blackstone": false, "weight": 0.001});
    let load = |setups: Value| {
        let structure = json!({"type": "ruined_portal", "biomes": "#minecraft:is_ocean",
            "step": "surface_structures", "spawn_overrides": {}, "setups": setups});
        let mut entries = read("datapack_entries.json");
        entries["worldgen/structure"]["test:s"] = Value::String(structure.to_string());
        let registries = Registries::from_entries(&entries).unwrap();
        Structures::load(&registries, &biomes()).map(drop)
    };
    load(json!([setup])).unwrap();
    let with = |key: &str, value: Value| {
        let mut changed = setup.clone();
        changed[key] = value;
        load(json!([setup, changed]))
    };
    with("air_pocket_probability", json!(0.0)).unwrap();
    with("mossiness", json!(1.0)).unwrap();
    for (key, value) in [
        ("placement", json!("floating")),
        ("air_pocket_probability", json!(1.001)),
        ("air_pocket_probability", json!(-0.001)),
        ("mossiness", json!(1.001)),
        ("mossiness", json!(-0.001)),
        ("overgrown", json!(1)),
        ("vines", Value::Null),
        ("can_be_cold", Value::Null),
        ("replace_with_blackstone", Value::Null),
        ("weight", json!(0.0)),
        ("weight", json!(-1.0)),
        ("weight", json!(1e39)),
    ] {
        let error = with(key, value.clone()).expect_err(key).to_string();
        assert!(error.contains("bad setups"), "{key} {value}: {error}");
    }
    assert!(load(json!([])).is_err());
}

/// `cargo test --release -p blazerod-worldgen --test structure -- --ignored --nocapture`
#[test]
#[ignore = "a measure"]
fn cost_of_the_question() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    for name in ["overworld", "nether", "end"] {
        let start = Instant::now();
        let state = state(&registries, dimension(name), 1, [0, 0]);
        let made = start.elapsed();
        let start = Instant::now();
        let mut hits = 0;
        const CHUNKS: i32 = 1000;
        for x in 0..CHUNKS {
            for z in 0..CHUNKS {
                hits += state.starting_sets([x - 500, z - 500]).count();
            }
        }
        let each = start.elapsed() / (CHUNKS * CHUNKS) as u32;
        println!("{name}: state in {made:?}, {each:?} per chunk over all sets, {hits} hits");
    }
}
