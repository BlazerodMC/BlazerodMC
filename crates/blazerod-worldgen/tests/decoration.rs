//! The decoration of a chunk against vanilla 26.4.1: `data/decoration.json` comes from a
//! Java program, outside the repository, which makes vanilla's biomes itself and runs its
//! `applyBiomeDecoration` over the terrain made here, with the features of the kinds not
//! written building nothing. The four which only the Nether has were written after its
//! vectors were made: they build nothing here too, and are held to vanilla by
//! `nether_features.rs`.

use std::sync::Arc;

use blazerod_data::{Block, BlockState};
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
use blazerod_worldgen::{
    biome::BiomeSource,
    density::Registries,
    feature::{Heightmap, Level},
    region::{ProtoChunk, Region},
    terrain::{Biome, ChunkBlocks},
};
use serde_json::{Value, json};

mod common;
mod features;
use common::Digest;
use features::{data, entries, load, number, terrain};

/// The kinds which `decoration.json` was made without.
const SINCE: [&str; 4] = [
    "minecraft:delta_feature",
    "minecraft:huge_fungus",
    "minecraft:netherrack_replace_blobs",
    "minecraft:random_neighbor_spread",
];

/// Makes every feature of those kinds, written in another or by itself, one of a kind
/// which is not written.
fn unwrite(json: &mut Value) {
    match json {
        Value::Object(object) => {
            let kind = object.get("type").and_then(Value::as_str);
            if kind.is_some_and(|kind| SINCE.contains(&kind)) {
                *json = json!({"type": "minecraft:chorus_plant"});
                return;
            }
            object.values_mut().for_each(unwrite);
        }
        Value::Array(list) => list.iter_mut().for_each(unwrite),
        _ => {}
    }
}

fn without_them(mut entries: Value) -> Value {
    for registry in ["worldgen/feature", "worldgen/placed_feature"] {
        for entry in entries[registry].as_object_mut().unwrap().values_mut() {
            let mut json: Value = serde_json::from_str(entry.as_str().unwrap()).unwrap();
            unwrite(&mut json);
            *entry = Value::String(json.to_string());
        }
    }
    entries
}

const HEIGHTMAPS: [Heightmap; 6] = [
    Heightmap::WorldSurfaceWg,
    Heightmap::WorldSurface,
    Heightmap::OceanFloorWg,
    Heightmap::OceanFloor,
    Heightmap::MotionBlocking,
    Heightmap::MotionBlockingNoLeaves,
];

/// The biomes of the datapack, with the climate which the surface rules ask.
fn biomes(entries: &Value) -> Vec<Biome> {
    let entries = entries["worldgen/biome"].as_object().unwrap();
    let biome = |(name, json): (&String, &Value)| {
        let json: Value = serde_json::from_str(json.as_str().unwrap()).unwrap();
        Biome {
            name: name.clone(),
            temperature: json["temperature"].as_f64().unwrap() as f32,
            frozen: json["temperature_modifier"] == "frozen",
        }
    };
    entries.iter().map(biome).collect()
}

/// The terrain of the nine chunks of a world, as the server builds them.
struct Made {
    chunks: [ProtoChunk; 9],
    features: blazerod_worldgen::feature::Features,
    corners: [Vec<u16>; 9],
    /// Spent in the generator for the nine chunks.
    terrain_time: std::time::Duration,
}

fn make(entries: &Value, registries: &Registries, world: &Value) -> Made {
    let biomes = biomes(entries);
    let seed = world["seed"].as_i64().unwrap();
    let terrain = terrain(registries, world, seed);
    let preset = format!("minecraft:{}", world["dimension"].as_str().unwrap());
    let source = if preset == "minecraft:end" {
        json!({"type": "minecraft:the_end"})
    } else {
        json!({"type": "minecraft:multi_noise", "preset": preset})
    };
    let source = BiomeSource::from_json(registries, &source, &biomes).unwrap();
    let rules = terrain.rules(registries, &biomes).unwrap();
    let carvers = terrain.carvers(registries, &biomes).unwrap();
    let features = terrain.features(registries, &biomes, &source).unwrap();
    let states: Vec<BlockState> = rules
        .blocks()
        .iter()
        .map(|block| {
            let state = Block::from_name(&block.id).unwrap().default_state();
            block.properties.iter().fold(state, |state, (name, value)| {
                state.with_property(name, value).unwrap()
            })
        })
        .collect();
    let min_y = number(&world["min_y"]);
    let height = number(&world["height"]);
    let mut terrain_time = std::time::Duration::ZERO;
    let mut corners: [Vec<u16>; 9] = Default::default();
    let chunks = std::array::from_fn(|i| {
        let x = number(&world["center"][0]) + i as i32 % 3 - 1;
        let z = number(&world["center"][1]) + i as i32 / 3 - 1;
        let start = std::time::Instant::now();
        // A server keeps the quarts of a chunk for its neighbours: one is new each time.
        let around: [_; 9] = std::array::from_fn(|i| {
            let [dx, dz] = [i as i32 % 3 - 1, i as i32 / 3 - 1];
            terrain.noise_biomes(&source, x + dx, z + dz)
        });
        let quarts = start.elapsed();
        let start = std::time::Instant::now();
        let zoomed = terrain.biomes(x, z, around.each_ref());
        let mask = terrain.carving_mask(&carvers, &source, x, z);
        let blocks: ChunkBlocks = terrain.carved_blocks(&rules, x, z, &zoomed, &mask);
        terrain_time += start.elapsed() + quarts / 9;
        let count = biomes.len() as u16;
        let section = |index: i32| {
            let bottom = min_y + index * 16;
            let mut section = Section::new(zoomed.get(0, bottom, 0), count);
            for y in 0..16_usize {
                for z in 0..16 {
                    for x in 0..16 {
                        let height = bottom + y as i32;
                        let biome = zoomed.get(x as i32, height, z as i32);
                        section.biomes_mut().set(y << 8 | z << 4 | x, biome);
                        let terrain = blocks.terrain();
                        let above = height - terrain.min_y();
                        if above >= 0
                            && (above as u32) < terrain.height()
                            && blocks.block(x, height, z).0 != 0
                        {
                            let block = blocks.block(x, height, z);
                            section.set_block(x, y, z, states[usize::from(block.0)]);
                        }
                    }
                }
            }
            Arc::new(section)
        };
        let sections = (0..height / 16).map(section).collect();
        corners[i] = around[4].section_corners().collect();
        let pos = ChunkPos { x, z };
        let mut proto = ProtoChunk::new(Chunk::new(pos, min_y, sections));
        proto.list_biomes(around[4].section_corners());
        proto
    });
    Made {
        chunks,
        features,
        corners,
        terrain_time,
    }
}

/// Every block of the nine chunks, `y` first then `z`.
fn blocks(chunks: &mut [ProtoChunk; 9], mut each: impl FnMut(&Region<'_>, [i32; 3])) {
    let positions = chunks.each_ref().map(|proto| proto.chunk().pos());
    let region = Region::new(chunks);
    for pos in positions {
        for y in region.min_y()..=region.max_y() {
            for z in pos.z * 16..pos.z * 16 + 16 {
                for x in pos.x * 16..pos.x * 16 + 16 {
                    each(&region, [x, y, z]);
                }
            }
        }
    }
}

/// Every block, heightmap, mark and pending block entity of the nine chunks.
fn everything(chunks: &mut [ProtoChunk; 9]) -> u64 {
    let mut digest = Digest::new();
    for i in 0..9 {
        let pos = chunks[i].chunk().pos();
        let min_y = chunks[i].chunk().min_y();
        let sections = chunks[i].chunk().sections().len();
        let marks = chunks[i].post_processing.clone();
        let entities = chunks[i].block_entities.len();
        let bees = chunks[i].bees.clone();
        let asked = chunks[i].block_ticks.clone();
        let flowing = chunks[i].fluid_ticks.clone();
        let region = Region::new(chunks);
        for y in min_y..=region.max_y() {
            for z in pos.z * 16..pos.z * 16 + 16 {
                for x in pos.x * 16..pos.x * 16 + 16 {
                    digest.add(region.block([x, y, z]).id().into());
                }
            }
        }
        for z in pos.z * 16..pos.z * 16 + 16 {
            for x in pos.x * 16..pos.x * 16 + 16 {
                for map in HEIGHTMAPS {
                    digest.add(i64::from(region.height(map, x, z)) as u64);
                }
            }
        }
        for section in 0..sections as i32 {
            let here: Vec<_> = marks
                .iter()
                .filter(|mark| (mark[1] - min_y) >> 4 == section)
                .collect();
            digest.add(here.len() as u64);
            for &&[x, y, z] in &here {
                digest.add(((x & 15) | (y & 15) << 4 | (z & 15) << 8) as u64);
            }
        }
        digest.add(asked.len() as u64);
        for ([x, y, z], block) in asked {
            for value in [x, y, z, block.id().into()] {
                digest.add(i64::from(value) as u64);
            }
        }
        digest.add(flowing.len() as u64);
        for ([x, y, z], fluid) in flowing {
            for value in [x, y, z, fluid.id().into()] {
                digest.add(i64::from(value) as u64);
            }
        }
        digest.add(entities as u64);
        for nest in bees.into_values() {
            digest.add(nest.len() as u64);
            for ticks in nest {
                digest.add(i64::from(ticks) as u64);
            }
        }
    }
    digest.0
}

/// The same biomes as vanilla, listed and block by block, then the same nine chunks once
/// the middle one is decorated, in the three dimensions.
#[test]
fn decoration_matches_vanilla() {
    let cases = data("decoration_cases.json");
    let expected = data("decoration.json");
    let entries = without_them(entries());
    let registries = Registries::from_entries(&entries).unwrap();
    for (w, world) in cases["worlds"].as_array().unwrap().iter().enumerate() {
        let Made {
            mut chunks,
            features,
            corners,
            ..
        } = make(&entries, &registries, world);
        let expected = &expected["worlds"][w];
        for (i, proto) in chunks.iter().enumerate() {
            let listed: Vec<_> = proto.biomes().iter().collect();
            assert_eq!(expected["listed"][i], json!(listed), "world {w}, chunk {i}");
            let first = json!(corners[i]);
            assert_eq!(expected["first"][i], first, "world {w}, chunk {i}");
        }
        let mut biomes = Digest::new();
        let mut before = Vec::new();
        blocks(&mut chunks, |region, pos| {
            biomes.add(region.biome(pos).into());
            before.push(region.block(pos));
        });
        let biomes = format!("{:016x}", biomes.0);
        assert_eq!(expected["biomes"], biomes, "the biomes of world {w}");

        let seed = world["seed"].as_i64().unwrap();
        features
            .decorate(&mut Region::new(&mut chunks), seed)
            .unwrap();
        let mut before = before.iter();
        let mut changed = 0;
        blocks(&mut chunks, |region, pos| {
            changed += u64::from(before.next() != Some(&region.block(pos)));
        });
        assert_eq!(expected["changed"], changed, "world {w}");
        let digest = format!("{:016x}", everything(&mut chunks));
        assert_eq!(expected["chunks"], digest, "the chunks of world {w}");
    }
}

/// A region of chunks of air which list these biomes.
fn air(listed: &[u16]) -> [ProtoChunk; 9] {
    std::array::from_fn(|i| {
        let pos = ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        };
        let sections = (0..24).map(|_| Arc::new(Section::new(0, 1))).collect();
        let mut proto = ProtoChunk::new(Chunk::new(pos, -64, sections));
        proto.list_biomes(listed.iter().copied());
        proto
    })
}

/// The limit on a chunk is far above what vanilla asks, even where it lists every biome
/// of a dimension at once.
#[test]
fn every_vanilla_feature_of_a_dimension_runs_in_one_chunk() {
    let entries = entries();
    let registries = Registries::from_entries(&entries).unwrap();
    let biomes = biomes(&entries);
    let every: Vec<u16> = (0..biomes.len() as u16).collect();
    for (preset, settings) in [("overworld", "overworld"), ("nether", "nether")] {
        let settings = format!("minecraft:{settings}");
        let world = json!({"settings": settings, "min_y": -64, "height": 384});
        let terrain = terrain(&registries, &world, 0);
        let source = json!({
            "type": "minecraft:multi_noise",
            "preset": format!("minecraft:{preset}"),
        });
        let source = BiomeSource::from_json(&registries, &source, &biomes).unwrap();
        let features = terrain.features(&registries, &biomes, &source).unwrap();
        let mut chunks = air(&every);
        features.decorate(&mut Region::new(&mut chunks), 0).unwrap();
    }
}

/// A biome which only a neighbour lists has its features run here too: in vanilla's data
/// their biome filter then drops them, which `placement: []` does not.
#[test]
fn the_biomes_of_the_neighbours_choose_features_too() {
    let entries = entries();
    let void = biomes(&entries)
        .iter()
        .position(|biome| biome.name == "minecraft:the_void")
        .unwrap() as u16;
    let world = json!({"settings": "minecraft:overworld", "min_y": -64, "height": 384});
    let ore = json!({"placement": [], "feature": {"type": "minecraft:ore", "size": 32,
    "discard_chance_on_air_exposure": 0.0, "targets": [{
        "target": {"predicate_type": "minecraft:always_true"},
        "state": "minecraft:stone",
    }]}});
    let features = load(&world, json!([[ore]])).unwrap();
    for neighbour in 0..9 {
        let mut chunks = air(&[]);
        chunks[neighbour].list_biomes([void]);
        features.decorate(&mut Region::new(&mut chunks), 0).unwrap();
        let region = Region::new(&mut chunks);
        let built =
            (-8..8).any(|x| (-8..8).any(|z| (-64..-48).any(|y| region.block([x, y, z]).id() != 0)));
        assert!(built, "chunk {neighbour}");
    }
}

#[test]
fn a_chunk_of_too_costly_features_is_refused() {
    // Each is within its own limit, and drops every position before building.
    let costly = |i: u32| {
        json!({
            "feature": {"type": "minecraft:ore", "size": 64, "discard_chance_on_air_exposure": 0.0, "targets": [{
                "target": {"predicate_type": "minecraft:always_true"},
                "state": "minecraft:stone",
            }]},
            "placement": [
                {"type": "minecraft:count", "count": 256},
                {"type": "minecraft:count", "count": 32},
                {"type": "minecraft:rarity_filter", "chance": i32::MAX - i as i32},
            ],
        })
    };
    let entries = entries();
    let void = biomes(&entries)
        .iter()
        .position(|biome| biome.name == "minecraft:the_void")
        .unwrap() as u16;
    let world = json!({"settings": "minecraft:overworld", "min_y": -64, "height": 384});
    let few: Vec<Value> = (0..8).map(costly).collect();
    let many: Vec<Value> = (0..24).map(costly).collect();
    let mut chunks = air(&[void]);
    let few = load(&world, json!([few])).unwrap();
    few.decorate(&mut Region::new(&mut chunks), 0).unwrap();
    let many = load(&world, json!([[], many])).unwrap();
    let error = many.decorate(&mut Region::new(&mut chunks), 0).unwrap_err();
    assert_eq!((error.chunk, error.step), ([0, 0], 1));
    let message = error.to_string();
    assert!(
        message.contains("chunk 0 0") && message.contains("were not run"),
        "{message}"
    );
}

/// The time of a chunk, for `docs/PERF.md`: its terrain, then its decoration.
#[test]
#[ignore]
fn decoration_cost() {
    use std::time::{Duration, Instant};
    let entries = entries();
    let registries = Registries::from_entries(&entries).unwrap();
    for dimension in ["overworld", "nether"] {
        let (min_y, height) = if dimension == "nether" {
            (0, 256)
        } else {
            (-64, 384)
        };
        let [mut terrain, mut decoration] = [Duration::ZERO; 2];
        let [mut chunks_made, mut decorated] = [0_u32; 2];
        for i in 0..12 {
            let world = json!({
                "dimension": dimension,
                "settings": format!("minecraft:{dimension}"),
                "min_y": min_y,
                "height": height,
                "seed": 1,
                "center": [i * 37, i * -53],
            });
            let mut made = make(&entries, &registries, &world);
            terrain += made.terrain_time;
            chunks_made += 9;
            let start = Instant::now();
            made.features
                .decorate(&mut Region::new(&mut made.chunks), 1)
                .unwrap();
            decoration += start.elapsed();
            decorated += 1;
        }
        println!(
            "{dimension}: terrain {:.3} ms a chunk, decoration {:.3} ms a chunk",
            terrain.as_secs_f64() * 1e3 / f64::from(chunks_made),
            decoration.as_secs_f64() * 1e3 / f64::from(decorated),
        );
    }
}
