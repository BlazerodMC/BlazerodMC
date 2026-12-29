//! The placement of features against vanilla 26.4.1: `data/placement.json` comes from a
//! Java program, outside the repository, which runs vanilla's `FeaturePlacer` over every
//! placed feature of its datapack and those of `data/placement_cases.json`, each with a
//! feature which only records where it is asked to build and draws there, in the made-up
//! world below. It also holds the order `FeatureSorter` gives the features.

use blazerod_data::BlockState;
use blazerod_worldgen::{
    biome::BiomeSource,
    density::Registries,
    feature::{Heightmap, Level},
    random::{Random, RandomSource, WorldgenRandom, XoroshiroRandom},
};
use serde_json::{Value, json};

mod common;
mod features;
use common::Digest;
use features::{biomes, data, entries, hash, load, number, state, terrain};

const PALETTE: [&str; 35] = [
    "stone",
    "deepslate",
    "dirt",
    "grass_block",
    "sand",
    "gravel",
    "water",
    "lava",
    "air",
    "cave_air",
    "oak_leaves",
    "oak_log",
    "short_grass",
    "seagrass",
    "snow",
    "soul_sand",
    "netherrack",
    "end_stone",
    "bedrock",
    "cactus",
    "sugar_cane",
    "glass",
    "oak_slab",
    "ice",
    "clay",
    "mud",
    "moss_block",
    "crimson_nylium",
    "tuff",
    "obsidian",
    "powder_snow",
    "mangrove_roots",
    "farmland",
    "podzol",
    "terracotta",
];
/// The entries of [`PALETTE`] found on the ground.
const TOPS: [usize; 18] = [
    0, 2, 3, 4, 5, 15, 16, 17, 24, 25, 26, 27, 32, 33, 6, 4, 3, 3,
];

/// The same world as the Java program's: rough ground, pockets of any block, water in
/// the hollows.
struct World {
    min_y: i32,
    height: i32,
    palette: Vec<BlockState>,
    /// The indices of the biomes found in the world.
    biomes: Vec<u16>,
}

impl Level for World {
    fn block(&self, [x, y, z]: [i32; 3]) -> BlockState {
        if !self.holds(y) {
            return state("void_air");
        }
        // Columns with nothing, and columns with a block at the very bottom only.
        let column = hash(x >> 2, -3000, z >> 2) % 16;
        if column < 2 {
            let floor = column == 1 && y == self.min_y;
            return state(if floor { "stone" } else { "air" });
        }
        let ground = self.min_y + 70 + (hash(x >> 2, -1000, z >> 2) % 20) as i32;
        let h = hash(x, y, z);
        let any = self.palette[((h >> 8) % PALETTE.len() as u64) as usize];
        if y > ground {
            if h % 12 == 0 {
                return any;
            }
            return state(if y <= self.min_y + 78 { "water" } else { "air" });
        }
        if y == ground {
            return self.palette[TOPS[(h % TOPS.len() as u64) as usize]];
        }
        if h % 6 == 0 { any } else { state("stone") }
    }

    fn height(&self, map: Heightmap, x: i32, z: i32) -> i32 {
        let counts = |state: BlockState| {
            let fluid = state.fluid() != blazerod_data::Fluid::EMPTY;
            match map {
                Heightmap::WorldSurfaceWg | Heightmap::WorldSurface => !state.air(),
                Heightmap::OceanFloorWg | Heightmap::OceanFloor => {
                    state.blocks_motion_in_heightmap()
                }
                Heightmap::MotionBlocking => state.blocks_motion_in_heightmap() || fluid,
                Heightmap::MotionBlockingNoLeaves => {
                    state.blocks_motion_in_heightmap_no_leaves() || fluid
                }
            }
        };
        let top = (self.min_y..=self.max_y())
            .rev()
            .find(|&y| counts(self.block([x, y, z])));
        top.map_or(self.min_y, |y| y + 1)
    }

    fn biome(&self, [x, y, z]: [i32; 3]) -> u16 {
        let y = y.clamp(self.min_y, self.max_y());
        let h = hash(x >> 3, y >> 3, (z >> 3).wrapping_add(77));
        self.biomes[(h % self.biomes.len() as u64) as usize]
    }

    fn min_y(&self) -> i32 {
        self.min_y
    }

    fn max_y(&self) -> i32 {
        self.min_y + self.height - 1
    }
}

/// Every placed feature goes where vanilla puts it, and draws as much.
#[test]
fn placements_match_vanilla() {
    let cases = data("placement_cases.json");
    let expected = data("placement.json");
    let labels = expected["features"].as_array().unwrap();
    let custom = cases["custom"].as_array().unwrap();
    let list: Vec<Value> = labels
        .iter()
        .map(
            |label| match label.as_str().unwrap().strip_prefix("custom ") {
                Some(index) => json!({
                    "feature": {"type": "minecraft:no_op"},
                    "placement": custom[index.parse::<usize>().unwrap()],
                }),
                None => label.clone(),
            },
        )
        .collect();
    let seed = cases["seed"].as_i64().unwrap();
    let names = biomes(&entries());
    for (name, dimension) in cases["dimensions"].as_object().unwrap() {
        let features = load(dimension, json!([list])).unwrap();
        let mut world = World {
            min_y: number(&dimension["min_y"]),
            height: number(&dimension["height"]),
            palette: PALETTE.iter().map(|name| state(name)).collect(),
            biomes: (0..names.len() as u16)
                .filter(|&i| names[usize::from(i)].name != "minecraft:the_void")
                .collect(),
        };
        let digests = &expected["dimensions"][name]["digests"];
        let mut total = 0;
        let mut wrong = Vec::new();
        assert_eq!(features.steps()[0].len(), labels.len());
        for (i, &placed) in features.steps()[0].iter().enumerate() {
            let mut digest = Digest::new();
            for chunk in cases["chunks"].as_array().unwrap() {
                let [x, z] = [0, 1].map(|a| number(&chunk[a]) * 16);
                let source = Random::Xoroshiro(XoroshiroRandom::new(0));
                let mut random = WorldgenRandom::new(source);
                let decoration = random.set_decoration_seed(seed, x, z);
                random.set_feature_seed(decoration, i as i32, i as i32 % 11);
                let mut built = Vec::new();
                let origin = [x, world.min_y, z];
                let any = features.place(
                    placed,
                    &mut world,
                    &mut random,
                    origin,
                    |_, random, _, [x, y, z]| {
                        built.extend([x, y, z, random.next_int_bounded(1000)]);
                        random.next_bool()
                    },
                );
                digest.add(built.len() as u64 / 4);
                digest.add(u64::from(any));
                for &value in &built {
                    digest.add(i64::from(value) as u64);
                }
                digest.add(random.next_long() as u64);
                total += built.len() / 4;
            }
            if digests[i] != format!("{:016x}", digest.0).as_str() {
                wrong.push(labels[i].as_str().unwrap());
            }
        }
        assert!(wrong.is_empty(), "{name}: {wrong:?} differ");
        assert_eq!(total as u64, expected["dimensions"][name]["positions"]);
    }
}

#[test]
fn feature_order_matches_vanilla() {
    let expected = data("placement.json");
    let entries = entries();
    let registries = Registries::from_entries(&entries).unwrap();
    let biomes = biomes(&entries);
    let cases = data("placement_cases.json");
    for (name, source) in [
        (
            "overworld",
            json!({"type": "multi_noise", "preset": "overworld"}),
        ),
        ("nether", json!({"type": "multi_noise", "preset": "nether"})),
        ("end", json!({"type": "the_end"})),
    ] {
        let source = BiomeSource::from_json(&registries, &source, &biomes).unwrap();
        let terrain = terrain(&registries, &cases["dimensions"][name], 0);
        let features = terrain.features(&registries, &biomes, &source).unwrap();
        let order: Vec<Vec<&str>> = features
            .steps()
            .iter()
            .map(|step| step.iter().map(|&placed| features.name(placed)).collect())
            .collect();
        assert_eq!(json!(order), expected["orders"][name], "{name}");
    }
}

/// What vanilla refuses, and what could hold a worker for ever.
#[test]
fn hostile_features_are_refused() {
    let dimension = json!({"settings": "overworld", "min_y": -64, "height": 384});
    let placed = |placement: Value| json!({"feature": {"type": "no_op"}, "placement": placement});
    let refused = |lists: Value, why: &str| {
        let Err(error) = load(&dimension, lists) else {
            panic!("loaded, expected {why}");
        };
        let error = error.to_string();
        assert!(error.contains(why), "{error}");
    };
    let one = |placement: Value| json!([[placed(placement)]]);
    let count = json!({"type": "count", "count": 4096});
    refused(one(json!([count, count])), "too long");
    let cuboid = json!({"type": "cuboid", "xz_size": 16, "y_size": 16});
    refused(one(json!([cuboid, cuboid])), "too long");
    let volume = |inner: Value| json!({"type": "volume_match", "min": [-16, -16, -16], "max": [16, 16, 16], "match": inner});
    let predicate = volume(volume(json!({"type": "true"})));
    let filter = json!({"type": "block_predicate_filter", "predicate": predicate});
    refused(one(json!([filter])), "too long");
    let square = json!({"type": "in_square"});
    refused(one(json!([square, square, square])), "XZ");
    let offset = json!({"type": "offset", "x": -16, "y": 0, "z": 0});
    refused(one(json!([offset, offset])), "XZ");
    // What `Biome.validateRegistry` lets through, and no more: the last block of a chunk
    // next to it may be reached, the one after may not. Every modifier which moves.
    for case in data("placement_domain.json").as_array().unwrap() {
        let placement = case["placement"].clone();
        let loads = load(&dimension, one(placement.clone())).is_ok();
        assert_eq!(json!(loads), case["loads"], "{placement}");
    }
    refused(
        one(json!([{"type": "count", "count": 4097}])),
        "invalid count",
    );
    refused(one(json!([{"type": "nothing"}])), "unknown placement");
    refused(json!([["#minecraft:ores"]]), "tags");
    refused(json!([["minecraft:no_such_thing"]]), "unknown placed");
    // The biome is named, for a feature written in it too.
    let odd = one(json!([{"type": "count", "count": -1}]));
    refused(odd, "minecraft:the_void: count");
    let wrong = json!({"feature": {"type": "no_such_kind"}, "placement": []});
    refused(json!([[wrong]]), "unknown feature type");
    let [a, b] = ["minecraft:ore_dirt", "minecraft:ore_gravel"];
    refused(json!([[a, b, a]]), "cycle");
    refused(json!([[a, a]]), "cycle");
    // A later step is after an earlier one, not a cycle with it.
    assert!(load(&dimension, json!([[a, b], [a]])).is_ok());
}

/// The kinds which are not written yet are named, and still placed.
#[test]
fn unwritten_kinds_are_listed() {
    let dimension = json!({"settings": "overworld", "min_y": -64, "height": 384});
    let lists = json!([["minecraft:ore_dirt", "minecraft:trees_mangrove"]]);
    let features = load(&dimension, lists).unwrap();
    // The selector of the mangroves is written, their trunk is not.
    assert!(features.unwritten().contains(&"minecraft:tree"));
    assert!(features.named("trees_mangrove").is_some());
}

/// `height_range` needs a server level in vanilla, which the Java program has not: its
/// bounds are both part of the range, from anchors resolved as for the providers.
#[test]
fn height_range_predicate_keeps_both_ends() {
    let dimension = json!({"settings": "overworld", "min_y": -64, "height": 384});
    let range = json!({
        "type": "height_range",
        "min_inclusive": {"above_bottom": 4},
        "max_inclusive": {"absolute": -50},
    });
    let placement = json!([
        {"type": "cuboid", "xz_size": 1, "y_size": 16},
        {"type": "block_predicate_filter", "predicate": range},
    ]);
    let feature = json!({"feature": {"type": "no_op"}, "placement": placement});
    let features = load(&dimension, json!([[feature]])).unwrap();
    let mut world = World {
        min_y: -64,
        height: 384,
        palette: Vec::new(),
        biomes: Vec::new(),
    };
    let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
    let mut heights = Vec::new();
    let placed = features.steps()[0][0];
    features.place(
        placed,
        &mut world,
        &mut random,
        [0, -64, 0],
        |_, _, _, pos| {
            heights.push(pos[1]);
            true
        },
    );
    assert_eq!(heights, (-60..=-50).collect::<Vec<_>>());
}
