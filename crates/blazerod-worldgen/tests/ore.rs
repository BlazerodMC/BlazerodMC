//! `ore` and `scattered_ore` against vanilla 26.4.1: `data/ore.json` comes from a Java
//! program, outside the repository, which runs vanilla's features over vanilla's
//! `WorldGenRegion` and `ProtoChunk`s, filled with the made-up terrain below.

use blazerod_data::BlockState;
use blazerod_world::ChunkPos;
use blazerod_worldgen::{
    random::{Random, RandomSource, WorldgenRandom, XoroshiroRandom},
    region::{ProtoChunk, Region},
};
use serde_json::{Value, json};

mod common;
mod features;
use common::Digest;
use features::{around, chunk, data, everything, hash, load, number, state};

struct Terrain {
    palette: Vec<BlockState>,
    stones: Vec<BlockState>,
    min_y: i32,
    height: i32,
}

impl Terrain {
    /// Mostly stones by the pocket, holes and other blocks, hills up to the top.
    fn block(&self, x: i32, y: i32, z: i32) -> BlockState {
        let pick = |list: &[BlockState], h: u64| list[(h % list.len() as u64) as usize];
        let mut ground = self.min_y + self.height - 24 + (hash(x >> 2, -1000, z >> 2) % 32) as i32;
        if hash(x >> 4, -2000, z >> 4) % 3 == 0 {
            ground = self.min_y + 12;
        }
        // A section of air in every chunk.
        if (y - self.min_y) >> 4 == 2 {
            return self.palette[0];
        }
        let h = hash(x, y, z);
        let any = pick(&self.palette, h >> 8);
        if y > ground {
            let water = usize::from(y <= self.min_y + 20) * 2;
            return if h % 16 == 0 {
                any
            } else {
                self.palette[water]
            };
        }
        if h % 8 == 0 {
            return any;
        }
        pick(&self.stones, hash(x >> 3, y >> 3, (z >> 3) + 5))
    }

    fn chunk(&self, pos: ChunkPos) -> ProtoChunk {
        chunk(
            pos,
            self.min_y,
            self.height,
            self.palette[0],
            [0, 1],
            |x, y, z| self.block(x, y, z),
        )
    }
}

fn states(names: &Value) -> Vec<BlockState> {
    let names = names.as_array().unwrap().iter();
    let short = |name: &Value| state(name.as_str().unwrap().trim_start_matches("minecraft:"));
    names.map(short).collect()
}

/// The same blocks, heightmaps, marks and random draws as vanilla, in the three
/// dimensions, across chunk borders, under the bottom and over the top of the world.
#[test]
fn ores_match_vanilla() {
    let cases = data("ore_cases.json");
    let expected = data("ore.json");
    let list = cases["features"].as_array().unwrap();
    let list: Vec<Value> = list
        .iter()
        .map(|feature| json!({"feature": feature, "placement": []}))
        .collect();
    let seed = cases["seed"].as_i64().unwrap();
    for (w, world) in cases["worlds"].as_array().unwrap().iter().enumerate() {
        let features = load(world, json!([list])).unwrap();
        let terrain = Terrain {
            palette: states(&cases["palette"]),
            stones: states(&cases["stones"]),
            min_y: number(&world["min_y"]),
            height: number(&world["height"]),
        };
        let center = [0, 1].map(|a| number(&world["center"][a]));
        let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let [dx, dz] = [i as i32 % 3 - 1, i as i32 / 3 - 1];
            terrain.chunk(ChunkPos {
                x: center[0] + dx,
                z: center[1] + dz,
            })
        });
        let mut region = Region::new(&mut chunks);
        let results = &expected["worlds"][w];
        for (i, case) in world["cases"].as_array().unwrap().iter().enumerate() {
            let [index, x, y, z] = [0, 1, 2, 3].map(|a| number(&case[a]));
            let origin = [center[0] * 16 + x, y, center[1] * 16 + z];
            let placed = features.steps()[0][index as usize];
            let source = Random::Xoroshiro(XoroshiroRandom::new(0));
            let mut random = WorldgenRandom::new(source);
            let decoration = random.set_decoration_seed(seed, center[0] * 16, center[1] * 16);
            random.set_feature_seed(decoration, i as i32, i as i32 % 11);
            let built = features
                .kind(placed)
                .place(&mut region, &mut random, origin);
            let mut digest = Digest::new();
            digest.add(u64::from(built));
            digest.add(random.next_long() as u64);
            around(&region, center, origin, &mut digest);
            let digest = format!("{:016x}", digest.0);
            let feature = &cases["features"][index as usize];
            assert_eq!(
                results["cases"][i], digest,
                "world {w}, case {i}: {feature} at {origin:?}"
            );
        }
        let digest = format!("{:016x}", everything(&mut chunks, false));
        assert_eq!(results["chunks"], digest, "the chunks of world {w}");
    }
}

/// An ore costs what its spheres cover: fewer positions are allowed to it than to a
/// feature which builds nothing. A datapack cannot give it more than vanilla's sizes, or
/// rules without end.
#[test]
fn hostile_ores_are_refused() {
    let dimension = json!({"settings": "overworld", "min_y": -64, "height": 384});
    let always = json!({"predicate_type": "always_true"});
    let ore = |size: i64, discard: f64, rule: &Value| {
        let target = json!({"target": rule, "state": "stone"});
        json!({"type": "ore", "size": size, "discard_chance_on_air_exposure": discard,
            "targets": [target]})
    };
    let count = |count: i32| json!({"type": "count", "count": count});
    let refused = |feature: Value, placement: Value, why: &str| {
        let placed = json!({"feature": feature, "placement": placement});
        let Err(error) = load(&dimension, json!([[placed]])) else {
            panic!("loaded, expected {why}");
        };
        let error = error.to_string();
        assert!(error.contains(why), "{error}");
    };
    let many = json!([count(4096), count(32)]);
    let placed = json!({"feature": {"type": "no_op"}, "placement": many});
    assert!(load(&dimension, json!([[placed]])).is_ok());
    refused(ore(64, 0.0, &always), many, "feature may take too long");
    refused(ore(65, 0.0, &always), json!([]), "invalid size");
    refused(ore(4, 1.5, &always), json!([]), "invalid size");
    let any = json!({"predicate_type": "any_of", "rules": vec![always.clone(); 256]});
    refused(ore(4, 0.0, &any), json!([]), "too many rule tests");
    let unknown = json!({"predicate_type": "sometimes"});
    refused(ore(4, 0.0, &unknown), json!([]), "unknown rule test");
}

/// A `fixed_placement` may put a vein at any height: nothing is built, and nothing
/// overflows, which Java's arithmetic does not either.
#[test]
fn a_vein_at_the_ends_of_the_heights_builds_nothing() {
    let world = json!({"settings": "minecraft:overworld", "min_y": -64, "height": 384});
    let ore = |kind: &str| {
        json!({"placement": [], "feature": {"type": kind, "size": 64, "discard_chance_on_air_exposure": 0.0, "targets": [{
            "target": {"predicate_type": "minecraft:always_true"},
            "state": "minecraft:glass",
        }]}})
    };
    let list = [ore("minecraft:ore"), ore("minecraft:scattered_ore")];
    let features = load(&world, json!([list])).unwrap();
    let terrain = Terrain {
        palette: vec![state("air"), state("cave_air"), state("water")],
        stones: vec![state("stone")],
        min_y: -64,
        height: 384,
    };
    let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
        terrain.chunk(ChunkPos {
            x: i as i32 % 3 - 1,
            z: i as i32 / 3 - 1,
        })
    });
    let before = everything(&mut chunks, false);
    let mut region = Region::new(&mut chunks);
    let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
    for y in [i32::MIN, i32::MIN + 1, i32::MIN + 2, i32::MAX - 1, i32::MAX] {
        for &placed in &features.steps()[0] {
            features
                .kind(placed)
                .place(&mut region, &mut random, [8, y, 8]);
        }
    }
    assert_eq!(everything(&mut chunks, false), before);
}
