//! Caves and canyons (`WorldCarver`): which blocks of a chunk they hollow out. A
//! carver starts in a chunk up to 8 chunks away, with the seed of that chunk and the
//! biome found there, and only what falls in the chunk being built is kept
//! (`NoiseBasedChunkGenerator.generateCarvingMask`).

mod shape;

use serde_json::Value;

use super::{Biome, Terrain};
use crate::{
    biome::{BiomeSource, SourceClimates},
    density::{LoadError, Registries},
    provider::{Anchors, FloatProvider, HeightProvider, IntProvider},
    random::{LegacyRandom, Random, RandomSource, WorldgenRandom},
};
use shape::{Canyon, Cave, Target};

/// Source chunks on each side of the chunk built.
const SOURCES: i32 = 8;
/// Blocks under the top of the generated height which stay whole.
const PROTECTED_ON_TOP: i32 = 7;

// Vanilla has none of these limits, and a datapack beyond them could hold a chunk
// worker for days. Vanilla's carvers start at most 14 caves, its canyons are at most
// 112 blocks long and its biomes have 3 carvers.
const MAX_CAVES: i32 = 256;
const MAX_DISTANCE_FACTOR: f32 = 16.0;
const MAX_CARVERS_OF_A_BIOME: usize = 32;

/// The carvers of a world, and those of each of its biomes.
#[derive(Debug)]
pub struct Carvers {
    carvers: Vec<Carver>,
    /// Indices in `carvers`, for each biome of the registry, in the order of its list.
    biomes: Vec<Vec<usize>>,
}

#[derive(Debug)]
struct Carver {
    probability: f32,
    kind: Kind,
}

#[derive(Debug)]
enum Kind {
    Cave(Cave),
    Canyon(Canyon),
}

/// The blocks of one chunk which carvers hollow out.
#[derive(Debug, PartialEq, Eq)]
pub struct CarvingMask {
    min_y: i32,
    height: u32,
    /// `y` first, then `z`, then `x`, one bit each.
    bits: Vec<u64>,
}

impl CarvingMask {
    fn new(min_y: i32, max_y: i32) -> Self {
        let height = u32::try_from(max_y - min_y + 1).unwrap_or(0);
        Self {
            min_y,
            height,
            bits: vec![0; (256 * height as usize).div_ceil(64)],
        }
    }

    /// A mask which hollows nothing out.
    pub(super) fn empty() -> Self {
        Self::new(0, -1)
    }

    /// The word and the bit of a block, if the mask covers its height.
    fn place(&self, x: usize, y: i32, z: usize) -> Option<(usize, u64)> {
        assert!(x < 16 && z < 16, "outside the chunk: {x}, {z}");
        let above = y.wrapping_sub(self.min_y) as u32;
        (above < self.height).then(|| {
            let index = above as usize + (z + x * 16) * self.height as usize;
            (index / 64, 1 << (index % 64))
        })
    }

    /// Whether the block at `x` and `z` within the chunk and at the height `y` of the
    /// world is hollowed out.
    pub fn is_carved(&self, x: usize, y: i32, z: usize) -> bool {
        self.place(x, y, z)
            .is_some_and(|(word, bit)| self.bits[word] & bit != 0)
    }

    fn carve(&mut self, x: usize, y: i32, z: usize) {
        if let Some((word, bit)) = self.place(x, y, z) {
            self.bits[word] |= bit;
        }
    }
}

fn invalid<T>(what: impl std::fmt::Display) -> Result<T, LoadError> {
    Err(LoadError(what.to_string()))
}

fn qualified(name: &str) -> String {
    if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    }
}

impl Carver {
    fn from_json(json: &Value, anchors: Anchors) -> Result<Self, LoadError> {
        let field = |json: &Value, key: &str| match json.get(key) {
            Some(value) => Ok(value.clone()),
            None => invalid(format!("no {key}")),
        };
        let floats = |json: &Value, key: &str| {
            let provider = FloatProvider::from_json(&field(json, key)?);
            provider.map_or_else(|| invalid(format!("invalid {key}")), Ok)
        };
        let float = |json: &Value, key: &str| {
            let value = field(json, key)?.as_f64().map(|v| v as f32);
            let value = value.filter(|v| v.is_finite());
            value.map_or_else(|| invalid(format!("invalid {key}")), Ok)
        };
        let probability = float(json, "probability")?;
        if !(0.0..=1.0).contains(&probability) {
            return invalid("invalid probability");
        }
        let y = HeightProvider::from_json(&field(json, "y")?, anchors);
        let Some(y) = y else {
            return invalid("invalid y");
        };
        let kind = json["type"].as_str().unwrap_or_default();
        let kind = match kind.strip_prefix("minecraft:").unwrap_or(kind) {
            "cave" => {
                let count = IntProvider::from_json(&field(json, "count")?);
                // Vanilla's check, then our limit on what can really be drawn.
                let count =
                    count.filter(|count| count.bounds()[0] >= 0 && count.most() <= MAX_CAVES);
                let Some(count) = count else {
                    return invalid(format!("invalid count, or more than {MAX_CAVES} caves"));
                };
                let thickness = floats(json, "thickness")?;
                if thickness.bounds()[0] < 0.0 {
                    return invalid("invalid thickness");
                }
                let floor_level = floats(json, "floor_level")?;
                let [low, high] = floor_level.bounds();
                if low < -1.0 || high > 1.0 {
                    return invalid("invalid floor_level");
                }
                let bias = match json.get("weird_thickness_bias") {
                    None => Some(false),
                    Some(bias) => bias.as_bool(),
                };
                let Some(weird_thickness_bias) = bias else {
                    return invalid("invalid weird_thickness_bias");
                };
                Kind::Cave(Cave {
                    y,
                    count,
                    thickness,
                    weird_thickness_bias,
                    floor_level,
                    room_vertical_radius: floats(json, "room_vertical_radius_multiplier")?,
                    horizontal_radius: floats(json, "horizontal_radius_multiplier")?,
                    vertical_radius: floats(json, "vertical_radius_multiplier")?,
                    start_vertical_radius: match json.get("start_vertical_radius_multiplier") {
                        Some(_) => floats(json, "start_vertical_radius_multiplier")?,
                        None => FloatProvider::Constant(1.0),
                    },
                })
            }
            "canyon" => {
                let shape = field(json, "shape")?;
                let distance_factor = floats(&shape, "distance_factor")?;
                if distance_factor.most() > MAX_DISTANCE_FACTOR {
                    return invalid(format!("distance_factor above {MAX_DISTANCE_FACTOR}"));
                }
                // `ExtraCodecs.POSITIVE_INT`.
                let smoothness = field(&shape, "width_smoothness")?.as_i64();
                let smoothness = smoothness.and_then(|s| i32::try_from(s).ok());
                let Some(width_smoothness) = smoothness.filter(|&s| s > 0) else {
                    return invalid("invalid width_smoothness");
                };
                Kind::Canyon(Canyon {
                    y,
                    vertical_rotation: floats(json, "vertical_rotation")?,
                    distance_factor,
                    width_smoothness,
                    thickness: floats(&shape, "thickness")?,
                    horizontal_radius: floats(&shape, "horizontal_radius_factor")?,
                    vertical_radius_default: float(&shape, "vertical_radius_default_factor")?,
                    vertical_radius_center: float(&shape, "vertical_radius_center_factor")?,
                    y_scale: floats(&shape, "y_scale")?,
                })
            }
            _ => return invalid("unknown carver type"),
        };
        Ok(Self { probability, kind })
    }
}

impl Terrain {
    /// The carvers of the datapack for the biomes of a world: the list given to
    /// [`Terrain::rules`]. Carver tags are not read.
    pub fn carvers(&self, registries: &Registries, biomes: &[Biome]) -> Result<Carvers, LoadError> {
        let mut carvers = Vec::new();
        let mut named = std::collections::HashMap::new();
        let mut lists = Vec::with_capacity(biomes.len());
        for biome in biomes {
            let name = &biome.name;
            let context = |e: LoadError| LoadError(format!("{name}: {e}"));
            let Some(json) = registries.biome(name) else {
                return invalid(format!("unknown biome: {name}"));
            };
            let list = match json.get("carvers") {
                Some(Value::Array(list)) => list.iter().collect(),
                Some(one @ (Value::String(_) | Value::Object(_))) => vec![one],
                _ => return invalid(format!("{name}: no carvers")),
            };
            if list.len() > MAX_CARVERS_OF_A_BIOME {
                return invalid(format!(
                    "{name}: more than {MAX_CARVERS_OF_A_BIOME} carvers"
                ));
            }
            let mut indices = Vec::with_capacity(list.len());
            for entry in list {
                let reference = entry.as_str().map(qualified);
                if let Some(index) = reference.as_ref().and_then(|name| named.get(name)) {
                    indices.push(*index);
                    continue;
                }
                let json = match &reference {
                    Some(carver) => match registries.carver(carver) {
                        Some(json) => json,
                        None => return invalid(format!("{name}: unknown carver {carver}")),
                    },
                    None => entry,
                };
                let carver = Carver::from_json(json, self.anchors).map_err(context)?;
                if let Some(name) = reference {
                    named.insert(name, carvers.len());
                }
                indices.push(carvers.len());
                carvers.push(carver);
            }
            lists.push(indices);
        }
        Ok(Carvers {
            carvers,
            biomes: lists,
        })
    }

    /// The blocks of a chunk which the carvers hollow out. The carvers of a source
    /// chunk are those of its biome in `source`, at the height 0.
    pub fn carving_mask(
        &self,
        carvers: &Carvers,
        source: &BiomeSource,
        chunk_x: i32,
        chunk_z: i32,
    ) -> CarvingMask {
        let kept = SourceClimates::default();
        self.carving_mask_kept(carvers, source, &kept, chunk_x, chunk_z)
    }

    /// [`Self::carving_mask`], keeping in `kept` what the next chunks ask again: `kept`
    /// must serve this terrain and this `source` only.
    pub fn carving_mask_kept(
        &self,
        carvers: &Carvers,
        source: &BiomeSource,
        kept: &SourceClimates,
        chunk_x: i32,
        chunk_z: i32,
    ) -> CarvingMask {
        // The blocks generated, but their lowest layer and the highest ones.
        let top = self.anchors.min_y + self.anchors.height - 1;
        let dimension_top = self.dimension.0 + self.dimension.1 as i32 - 1;
        let mut mask = CarvingMask::new(
            self.anchors.min_y + 1,
            top.min(dimension_top) - PROTECTED_ON_TOP,
        );
        if mask.height == 0 || carvers.biomes.iter().all(Vec::is_empty) {
            return mask;
        }
        let chunks: Vec<[i32; 2]> = (-SOURCES..=SOURCES)
            .flat_map(|dx| {
                (-SOURCES..=SOURCES)
                    .map(move |dz| [chunk_x.wrapping_add(dx), chunk_z.wrapping_add(dz)])
            })
            .collect();
        let biomes = source.at_corners(&self.router, &chunks, kept);
        let target = Target {
            chunk: [chunk_x, chunk_z],
            anchors: self.anchors,
        };
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
        for (&chunk, biome) in chunks.iter().zip(biomes) {
            let list = carvers.biomes.get(usize::from(biome));
            for (index, &carver) in (0..).zip(list.into_iter().flatten()) {
                let carver = &carvers.carvers[carver];
                let seed = self.seed.wrapping_add(index);
                random.set_large_feature_seed(seed, chunk[0], chunk[1]);
                if random.next_float() <= carver.probability {
                    match &carver.kind {
                        Kind::Cave(cave) => cave.carve(&mut random, &target, chunk, &mut mask),
                        Kind::Canyon(canyon) => {
                            canyon.carve(&mut random, &target, chunk, &mut mask);
                        }
                    }
                }
            }
        }
        mask
    }
}
