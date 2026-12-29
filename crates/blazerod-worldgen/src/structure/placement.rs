//! `StructurePlacement`: the three ways a set chooses the chunks it starts in, and what
//! takes some of them away (`AbstractSpreadingStructurePlacement`).

use serde_json::Value;

use super::{biome_set, integer, invalid, qualified};
use crate::{
    density::LoadError,
    random::{LegacyRandom, Random, RandomSource, WorldgenRandom},
    terrain::Biome,
};

/// The salt `legacy_type_2` puts in place of the set's.
const ARBITRARY_SALT: i32 = 10_387_320;

#[derive(Debug)]
pub enum Placement {
    /// `random_spread`: one chunk of each square of a grid.
    RandomSpread(Spreading, RandomSpread),
    /// `concentric_rings`: chunks computed once, on rings around the origin.
    ConcentricRings(Spreading, Rings),
    /// `dimension_origin`: the chunk the dimension starts from, and no other.
    DimensionOrigin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spread {
    Linear,
    Triangular,
}

#[derive(Clone, Copy, Debug)]
pub struct RandomSpread {
    pub spacing: i32,
    pub separation: i32,
    pub spread: Spread,
}

#[derive(Debug)]
pub struct Rings {
    pub distance: i32,
    pub spread: i32,
    pub count: i32,
    /// The biomes a position is moved to if one is near, sorted.
    pub preferred_biomes: Vec<u16>,
}

/// `FrequencyReductionMethod`: which of the chunks a frequency below 1 keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reduction {
    Default,
    /// That of pillager outposts, the same for a square of 16 x 16 chunks.
    LegacyType1,
    LegacyType2,
    LegacyType3,
}

/// No chunk within `chunk_count` of one where `set` starts.
#[derive(Clone, Copy, Debug)]
pub struct Exclusion {
    /// An index in [`super::Structures::sets`].
    pub set: usize,
    pub chunk_count: i32,
}

/// What `random_spread` and `concentric_rings` share.
#[derive(Debug)]
pub struct Spreading {
    /// Added to the position `/locate` answers.
    pub locate_offset: [i32; 3],
    pub reduction: Reduction,
    pub frequency: f32,
    pub salt: i32,
    pub exclusion: Option<Exclusion>,
}

impl Spreading {
    /// `applyAdditionalChunkRestrictions`: whether the frequency keeps this chunk.
    pub fn keeps(&self, seed: i64, [x, z]: [i32; 2]) -> bool {
        if self.frequency >= 1.0 {
            return true;
        }
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
        match self.reduction {
            // Vanilla passes the salt and the position one place further than the names
            // of the parameters say.
            Reduction::Default => {
                random.set_large_feature_with_salt(seed, self.salt, x, z);
                random.next_float() < self.frequency
            }
            Reduction::LegacyType1 => {
                let square = (x >> 4) ^ ((z >> 4) << 4);
                random.set_seed(i64::from(square) ^ seed);
                random.next_int();
                random.next_int_bounded((1.0 / self.frequency) as i32) == 0
            }
            Reduction::LegacyType2 => {
                random.set_large_feature_with_salt(seed, x, z, ARBITRARY_SALT);
                random.next_float() < self.frequency
            }
            Reduction::LegacyType3 => {
                random.set_large_feature_seed(seed, x, z);
                random.next_double() < f64::from(self.frequency)
            }
        }
    }
}

impl RandomSpread {
    /// `getPotentialStructureChunk`: the chunk of the square of the grid which holds
    /// `[x, z]`.
    pub fn potential_chunk(&self, seed: i64, salt: i32, [x, z]: [i32; 2]) -> [i32; 2] {
        let square = [x, z].map(|c| c.div_euclid(self.spacing));
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
        random.set_large_feature_with_salt(seed, square[0], square[1], salt);
        let limit = self.spacing - self.separation;
        square.map(|square| {
            let offset = match self.spread {
                Spread::Linear => random.next_int_bounded(limit),
                Spread::Triangular => {
                    let first = random.next_int_bounded(limit);
                    (first + random.next_int_bounded(limit)) / 2
                }
            };
            square.wrapping_mul(self.spacing).wrapping_add(offset)
        })
    }
}

impl Placement {
    pub fn exclusion(&self) -> Option<Exclusion> {
        match self {
            Self::RandomSpread(spreading, _) | Self::ConcentricRings(spreading, _) => {
                spreading.exclusion
            }
            Self::DimensionOrigin => None,
        }
    }

    /// `getLocatePos`.
    pub fn locate_pos(&self, [x, z]: [i32; 2]) -> [i32; 3] {
        let [dx, dy, dz] = match self {
            Self::RandomSpread(spreading, _) | Self::ConcentricRings(spreading, _) => {
                spreading.locate_offset
            }
            Self::DimensionOrigin => [0; 3],
        };
        [
            x.wrapping_mul(16).wrapping_add(dx),
            dy,
            z.wrapping_mul(16).wrapping_add(dz),
        ]
    }

    /// `sets` are the names of the registry, in its order.
    pub(super) fn from_json(
        json: &Value,
        sets: &[&str],
        biomes: &[Biome],
    ) -> Result<Self, LoadError> {
        let kind = json["type"].as_str().map(qualified).unwrap_or_default();
        Ok(match kind.as_str() {
            "minecraft:random_spread" => {
                let spread = match json.get("spread_type").map(Value::as_str) {
                    None | Some(Some("linear")) => Spread::Linear,
                    Some(Some("triangular")) => Spread::Triangular,
                    _ => return invalid("unknown spread_type"),
                };
                let spacing = integer(&json["spacing"], 0, 4096)?;
                let separation = integer(&json["separation"], 0, 4096)?;
                if spacing <= separation {
                    return invalid("spacing has to be larger than separation");
                }
                let random_spread = RandomSpread {
                    spacing,
                    separation,
                    spread,
                };
                Self::RandomSpread(Spreading::from_json(json, sets)?, random_spread)
            }
            "minecraft:concentric_rings" => {
                let rings = Rings {
                    distance: integer(&json["distance"], 0, 1023)?,
                    spread: integer(&json["spread"], 0, 1023)?,
                    count: integer(&json["count"], 1, 4095)?,
                    preferred_biomes: biome_set(&json["preferred_biomes"], biomes)?,
                };
                Self::ConcentricRings(Spreading::from_json(json, sets)?, rings)
            }
            "minecraft:dimension_origin" => Self::DimensionOrigin,
            _ => return invalid(format!("unknown placement type {}", json["type"])),
        })
    }
}

impl Spreading {
    fn from_json(json: &Value, sets: &[&str]) -> Result<Self, LoadError> {
        let locate_offset = match json.get("locate_offset") {
            None => [0; 3],
            Some(value) => match value.as_array().map(Vec::as_slice) {
                Some([x, y, z]) => [
                    integer(x, -15, 15)?,
                    integer(y, -15, 15)?,
                    integer(z, -15, 15)?,
                ],
                _ => return invalid("locate_offset is not three integers"),
            },
        };
        let method = json.get("frequency_reduction_method").map(Value::as_str);
        let reduction = match method {
            None | Some(Some("default")) => Reduction::Default,
            Some(Some("legacy_type_1")) => Reduction::LegacyType1,
            Some(Some("legacy_type_2")) => Reduction::LegacyType2,
            Some(Some("legacy_type_3")) => Reduction::LegacyType3,
            _ => return invalid("unknown frequency_reduction_method"),
        };
        let frequency = match json.get("frequency") {
            None => Some(1.0),
            Some(value) => value.as_f64().map(|value| value as f32),
        };
        // `Codec.floatRange` compares as `Float.compareTo`, for which `-0.0` is below 0.
        let Some(frequency) = frequency.filter(|f| f.is_sign_positive() && *f <= 1.0) else {
            return invalid("frequency is not a number from 0 to 1");
        };
        let exclusion = match json.get("exclusion_zone") {
            None => None,
            Some(zone) => {
                let other = zone["other_set"].as_str().map(qualified);
                let set = other.and_then(|other| sets.iter().position(|&set| set == other));
                let Some(set) = set else {
                    return invalid(format!("unknown structure set {}", zone["other_set"]));
                };
                Some(Exclusion {
                    set,
                    chunk_count: integer(&zone["chunk_count"], 1, 16)?,
                })
            }
        };
        Ok(Self {
            locate_offset,
            reduction,
            frequency,
            salt: integer(&json["salt"], 0, i32::MAX)?,
            exclusion,
        })
    }
}
