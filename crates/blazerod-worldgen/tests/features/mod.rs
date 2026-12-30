//! What the tests of the features share.

#![allow(dead_code)]

use std::{
    path::Path,
    sync::{Arc, LazyLock},
};

use blazerod_data::{Block, BlockState};
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
use blazerod_worldgen::{
    biome::BiomeSource,
    density::{LoadError, Registries},
    feature::{Features, Heightmap, Level},
    random::{Random, RandomSource, WorldgenRandom, XoroshiroRandom},
    region::{ProtoChunk, Region},
    terrain::{Biome, Terrain},
};
use serde_json::{Value, json};

use crate::common::{Digest, mix};

#[path = "../vanilla/mod.rs"]
mod vanilla;

pub fn data(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name);
    let mut data = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    static ENTRIES: LazyLock<Value> = LazyLock::new(entries);
    vanilla::resolve(&mut data, &ENTRIES);
    data
}

pub fn entries() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    serde_json::from_str(&text).unwrap()
}

/// The biomes of the datapack in the order of their names.
pub fn biomes(entries: &Value) -> Vec<Biome> {
    let names = entries["worldgen/biome"].as_object().unwrap().keys();
    let biome = |name: &String| {
        let text = entries["worldgen/biome"][name].as_str().unwrap();
        let json: Value = serde_json::from_str(text).unwrap();
        Biome {
            name: name.clone(),
            temperature: json["temperature"].as_f64().unwrap() as f32,
            frozen: json["temperature_modifier"] == "frozen",
        }
    };
    names.map(biome).collect()
}

pub fn state(name: &str) -> BlockState {
    Block::from_name(&format!("minecraft:{name}"))
        .unwrap()
        .default_state()
}

pub fn hash(x: i32, y: i32, z: i32) -> u64 {
    let [x, y, z] = [x, y, z].map(|v| i64::from(v) as u64);
    mix(mix(mix(x) ^ y) ^ z)
}

pub fn number(value: &Value) -> i32 {
    value.as_i64().unwrap().try_into().unwrap()
}

pub fn terrain(registries: &Registries, dimension: &Value, seed: i64) -> Terrain {
    let settings = dimension["settings"].as_str().unwrap();
    let height = number(&dimension["height"]) as u32;
    Terrain::new(
        registries,
        settings,
        seed,
        number(&dimension["min_y"]),
        height,
    )
    .unwrap()
}

/// The biome of a world of the case file, `the_void` if it names none.
pub fn biome_of(dimension: &Value) -> String {
    let name = dimension.get("biome").and_then(Value::as_str);
    format!("minecraft:{}", name.unwrap_or("the_void"))
}

/// The features of a world whose only biome lists `lists` as its features.
pub fn load(dimension: &Value, lists: Value) -> Result<Features, LoadError> {
    let mut entries = entries();
    let name = biome_of(dimension);
    let biome = &mut entries["worldgen/biome"][&name];
    let mut json: Value = serde_json::from_str(biome.as_str().unwrap()).unwrap();
    json["features"] = lists;
    *biome = Value::String(json.to_string());
    load_world(&entries, dimension, &name)
}

/// The same from a whole datapack, the only biome being `name`.
pub fn load_entries(entries: &Value, name: &str) -> Result<Features, LoadError> {
    let dimension = json!({"settings": "minecraft:overworld", "min_y": -64, "height": 384});
    load_world(entries, &dimension, name)
}

fn load_world(entries: &Value, dimension: &Value, name: &str) -> Result<Features, LoadError> {
    let registries = Registries::from_entries(entries).unwrap();
    let biomes = biomes(entries);
    let source = json!({"type": "fixed", "biome": name});
    let source = BiomeSource::from_json(&registries, &source, &biomes).unwrap();
    terrain(&registries, dimension, 1).features(&registries, &biomes, &source)
}

/// A chunk of the blocks `block` gives, `air` where it gives it.
pub fn chunk(
    pos: ChunkPos,
    min_y: i32,
    height: i32,
    air: BlockState,
    [biome, biomes]: [u16; 2],
    block: impl Fn(i32, i32, i32) -> BlockState,
) -> ProtoChunk {
    let section = |index: i32| {
        let mut section = Section::new(biome, biomes);
        for x in 0..16 {
            for z in 0..16 {
                for y in 0..16 {
                    let state = block(pos.x * 16 + x, min_y + index * 16 + y, pos.z * 16 + z);
                    if state != air {
                        section.set_block(x as usize, y as usize, z as usize, state);
                    }
                }
            }
        }
        Arc::new(section)
    };
    let sections = (0..height / 16).map(section).collect();
    ProtoChunk::new(Chunk::new(pos, min_y, sections))
}

/// The blocks around what a case built.
pub fn around(region: &Region<'_>, center: [i32; 2], origin: [i32; 3], digest: &mut Digest) {
    for x in -16..=16 {
        for z in -16..=16 {
            for y in -12..=12 {
                let [x, y, z] = [origin[0] + x, origin[1] + y, origin[2] + z];
                if ((x >> 4) - center[0]).abs() <= 1 && ((z >> 4) - center[1]).abs() <= 1 {
                    digest.add(region.block([x, y, z]).id().into());
                }
            }
        }
    }
}

const HEIGHTMAPS: [Heightmap; 6] = [
    Heightmap::WorldSurfaceWg,
    Heightmap::WorldSurface,
    Heightmap::OceanFloorWg,
    Heightmap::OceanFloor,
    Heightmap::MotionBlocking,
    Heightmap::MotionBlockingNoLeaves,
];

/// Every block, heightmap, mark, tick (if `ticks`) and pending block entity of the nine
/// chunks.
pub fn everything(chunks: &mut [ProtoChunk; 9], ticks: bool) -> u64 {
    let mut digest = Digest::new();
    for i in 0..9 {
        let pos = chunks[i].chunk().pos();
        let min_y = chunks[i].chunk().min_y();
        let sections = chunks[i].chunk().sections().len();
        let marks = chunks[i].post_processing.clone();
        let entities = chunks[i].block_entities.clone();
        let bees = chunks[i].bees.clone();
        let loot = chunks[i].loot.clone();
        let spawners = chunks[i].spawners.clone();
        let asked = chunks[i].block_ticks.clone();
        let flowing = chunks[i].fluid_ticks.clone();
        let region = Region::new(chunks);
        for x in pos.x * 16..pos.x * 16 + 16 {
            for z in pos.z * 16..pos.z * 16 + 16 {
                for y in min_y..=region.max_y() {
                    digest.add(region.block([x, y, z]).id().into());
                }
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
        if ticks {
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
        }
        digest.add(entities.len() as u64);
        for value in entities.into_iter().flatten() {
            digest.add(i64::from(value) as u64);
        }
        // Nothing is added where there is none.
        for ([x, y, z], loot) in loot {
            for value in [x.into(), y.into(), z.into(), loot.seed] {
                digest.add(value as u64);
            }
        }
        for ([x, y, z], entity) in spawners {
            for value in [x, y, z].map(i64::from) {
                digest.add(value as u64);
            }
            for byte in entity.bytes() {
                digest.add(byte.into());
            }
        }
        for nest in bees.into_values() {
            digest.add(nest.len() as u64);
            for ticks in nest {
                digest.add(i64::from(ticks) as u64);
            }
        }
    }
    digest.0
}

struct Made {
    palette: Vec<BlockState>,
    surfaces: Vec<BlockState>,
    min_y: i32,
    rarity: u64,
    /// Flat floors with nothing above them, so that trees are built to their full
    /// height.
    open: bool,
    /// Stone under flat grass with few other blocks, so that hollows hold a fluid.
    solid: bool,
    /// Stone with low narrow caves every eight blocks, for rooms to open onto.
    caves: bool,
    /// Rock around rooms of uneven floors and ceilings, with small pockets in it, more of
    /// them near the rooms, and here and there a thin roof of dirt under the sky.
    halls: bool,
    /// A sea up to the sea level of the overworld, with lumps of ice in it.
    ocean: bool,
}

impl Made {
    fn ground(&self, x: i32, z: i32) -> i32 {
        if self.open {
            return self.min_y + 2;
        }
        if self.caves {
            return self.min_y + 72;
        }
        if self.halls {
            return self.min_y + 8;
        }
        if self.ocean {
            return self.min_y + 126;
        }
        self.min_y + 70 + (hash(x >> 2, -1000, z >> 2) % 5) as i32
    }

    /// Rough ground of many soils with ponds and holes, things above it, and here and
    /// there a ceiling.
    fn block(&self, x: i32, y: i32, z: i32) -> BlockState {
        let pick = |list: &[BlockState], h: u64| list[(h % list.len() as u64) as usize];
        let ground = self.ground(x, z);
        let h = hash(x, y, z);
        let any = pick(&self.surfaces, h >> 8);
        let [air, stone] = [self.palette[0], self.surfaces[6]];
        if self.open {
            // A floor of grass over two blocks of dirt every 48 blocks.
            let [grass, dirt] = [self.surfaces[0], self.surfaces[1]];
            return match (y - ground).rem_euclid(48) {
                0 if y >= ground => grass,
                46 | 47 => dirt,
                _ if y < ground => dirt,
                _ => air,
            };
        }
        if self.halls {
            let floor = self.min_y + 8 + (hash(x >> 2, -8000, z >> 2) % 4) as i32;
            let ceiling = floor + 3 + (hash(x >> 4, -8500, z >> 4) % 30) as i32;
            let loose = (hash(x >> 4, -8600, z >> 4) % 14) as i32;
            if hash(x >> 4, -8700, z >> 4) % 3 == 0 && y >= ceiling {
                return if y < ceiling + 2 {
                    self.surfaces[1]
                } else {
                    air
                };
            }
            if h.is_multiple_of(self.rarity) {
                return pick(&self.palette, h >> 8);
            }
            if y > floor && y < ceiling {
                return air;
            }
            return if y > floor - loose && y < ceiling + loose && h % 3 == 1 {
                pick(&self.palette[..4], h >> 8)
            } else {
                stone
            };
        }
        if self.ocean {
            if y < self.min_y + 100 {
                return stone;
            }
            if h.is_multiple_of(self.rarity) {
                return pick(&self.palette, h >> 8);
            }
            if hash(x >> 2, y >> 2, z >> 2) % 7 == 0 {
                return pick(&self.surfaces[..3], h >> 8);
            }
            return if y <= ground { self.surfaces[10] } else { air };
        }
        if self.caves {
            if h.is_multiple_of(self.rarity) {
                return pick(&self.palette, h >> 8);
            }
            let cave = match y.rem_euclid(8) {
                0 | 1 => hash(x >> 1, -6000, z >> 1) % 6 == 0,
                6 => hash(x, -7000, z) % 3 == 0,
                _ => false,
            };
            return if cave { air } else { stone };
        }
        if self.solid {
            if h.is_multiple_of(self.rarity) {
                return pick(&self.palette, h >> 8);
            }
            return match y.cmp(&ground) {
                std::cmp::Ordering::Greater => air,
                std::cmp::Ordering::Equal if h.is_multiple_of(6) => any,
                std::cmp::Ordering::Equal => self.surfaces[0],
                std::cmp::Ordering::Less => stone,
            };
        }
        if y > ground {
            if y == ground + 6 && hash(x >> 3, -4000, z >> 3) % 3 == 0 {
                return stone;
            }
            return if h.is_multiple_of(self.rarity) {
                pick(&self.palette, h >> 8)
            } else {
                air
            };
        }
        if y == ground {
            let patch = pick(&self.surfaces, hash(x >> 1, -3000, z >> 1));
            return if h % 4 == 0 { any } else { patch };
        }
        if y < ground - 12 {
            return stone;
        }
        match h % 6 {
            0 => any,
            1 => air,
            _ => stone,
        }
    }
}

fn states(list: &Value) -> Vec<BlockState> {
    let state = |json: &Value| {
        let block = Block::from_name(json["id"].as_str().unwrap()).unwrap();
        let properties = json.get("properties").and_then(Value::as_object);
        let mut state = block.default_state();
        for (name, value) in properties.into_iter().flatten() {
            state = state.with_property(name, value.as_str().unwrap()).unwrap();
        }
        state
    };
    list.as_array().unwrap().iter().map(state).collect()
}

/// Places the features of `data/<name>_cases.json` one after another over the made-up
/// terrain and compares with what vanilla did: the answer and the random stream of each
/// with the blocks around it, then everything in the chunks.
pub fn places_as_vanilla(name: &str) {
    let cases = data(&format!("{name}_cases.json"));
    let expected = data(&format!("{name}.json"));
    // One block above the ground in so many is not air.
    let rarity = cases.get("rarity").and_then(Value::as_u64).unwrap_or(8);
    let list = cases["features"].as_array().unwrap();
    let list: Vec<Value> = list
        .iter()
        .map(|feature| json!({"feature": feature, "placement": []}))
        .collect();
    let seed = cases["seed"].as_i64().unwrap();
    for (w, world) in cases["worlds"].as_array().unwrap().iter().enumerate() {
        let features = load(world, json!([list])).unwrap();
        assert_eq!(features.unwritten(), [""; 0]);
        let made = Made {
            palette: states(&cases["palette"]),
            surfaces: states(&cases["surfaces"]),
            min_y: number(&world["min_y"]),
            // A world may have its own.
            rarity: world
                .get("rarity")
                .and_then(Value::as_u64)
                .unwrap_or(rarity),
            open: world.get("open").is_some(),
            halls: world.get("halls").is_some(),
            ocean: world.get("ocean").is_some(),
            solid: world.get("solid").is_some(),
            caves: world.get("caves").is_some(),
        };
        let height = number(&world["height"]);
        let names = biomes(&entries());
        let here = names
            .iter()
            .position(|b| b.name == biome_of(world))
            .unwrap();
        let biome = [here as u16, names.len() as u16];
        let center = [0, 1].map(|a| number(&world["center"][a]));
        let mut chunks: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let pos = ChunkPos {
                x: center[0] + i as i32 % 3 - 1,
                z: center[1] + i as i32 / 3 - 1,
            };
            chunk(
                pos,
                made.min_y,
                height,
                // Only air may be left unwritten; the first of the palette may be water.
                state("air"),
                biome,
                |x, y, z| made.block(x, y, z),
            )
        });
        let mut region = Region::new(&mut chunks);
        let results = &expected["worlds"][w];
        for (i, case) in world["cases"].as_array().unwrap().iter().enumerate() {
            let [index, x, dy, z] = [0, 1, 2, 3].map(|a| number(&case[a]));
            let [x, z] = [center[0] * 16 + x, center[1] * 16 + z];
            let origin = [x, made.ground(x, z) + dy, z];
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
        let digest = format!("{:016x}", everything(&mut chunks, true));
        assert_eq!(results["chunks"], digest, "the chunks of world {w}");
    }
}

/// The features of a world with these features and placed features added to the
/// datapack, the only biome listing `feature`.
pub fn with(added: &[(&str, &str, Value)], feature: Value) -> Result<Features, LoadError> {
    let mut entries = entries();
    for (registry, name, json) in added {
        entries[*registry][*name] = Value::String(json.to_string());
    }
    let biome = &mut entries["worldgen/biome"]["minecraft:the_void"];
    let mut json: Value = serde_json::from_str(biome.as_str().unwrap()).unwrap();
    json["features"] = json!([[{"feature": feature, "placement": []}]]);
    *biome = Value::String(json.to_string());
    let registries = Registries::from_entries(&entries).unwrap();
    let biomes = biomes(&entries);
    let source = json!({"type": "fixed", "biome": "the_void"});
    let source = BiomeSource::from_json(&registries, &source, &biomes).unwrap();
    let dimension = json!({"settings": "minecraft:overworld", "min_y": -64, "height": 384});
    terrain(&registries, &dimension, 1).features(&registries, &biomes, &source)
}

#[track_caller]
pub fn refused(added: &[(&str, &str, Value)], feature: Value, why: &str) {
    let Err(error) = with(added, feature) else {
        panic!("loaded, expected {why}");
    };
    let error = error.to_string();
    assert!(error.contains(why), "{error}");
}
