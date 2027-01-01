//! Structure sets and structures (`worldgen/structure_set`, `worldgen/structure`): in
//! which chunks each set tries to start, and the pieces of those which are written.
//!
//! Of a structure, only what all types share is read; the fields of its type are not.

pub mod alias;
mod choice;
pub mod decay;
mod entities;
pub mod ground;
pub mod jigsaw;
pub mod layout;
pub mod nbt;
pub(crate) mod piece;
mod placement;
pub mod pool;
mod start;
mod state;
pub mod template;

use serde_json::Value;

use crate::{
    density::{LoadError, Registries},
    random::RandomSource,
    terrain::Biome,
};
use blazerod_data::synced::{TAGS, WORLDGEN_BIOME};

pub use choice::{Attempt, Chosen};
pub use entities::sheep_color;
pub use piece::fortress::{Part as FortressPart, fortress};
pub use piece::igloo::Igloo;
pub use piece::mineshaft::{Shaft, mineshaft};
pub use piece::nether_fossil::Fossil;
pub use piece::ocean_ruin::{Config as RuinConfig, Ruin};
pub use piece::ruined_portal::{Config as PortalConfig, Portal, Site};
pub use piece::shipwreck::Wreck;
pub use piece::stronghold::{Door, Laid, Room, stronghold};
pub use piece::{BoundingBox, Facing, Piece, PieceKind};
pub use placement::{Exclusion, Placement, RandomSpread, Reduction, Rings, Spread, Spreading};
pub use start::Start;
pub use state::StructureState;

/// The values of `GenerationStep.Decoration`, in order.
const STEPS: [&str; 11] = [
    "raw_generation",
    "lakes",
    "local_modifications",
    "underground_structures",
    "surface_structures",
    "strongholds",
    "underground_ores",
    "underground_decoration",
    "fluid_springs",
    "vegetal_decoration",
    "top_layer_modification",
];

/// The values of `MobCategory`, the keys of `spawn_overrides`.
const MOB_CATEGORIES: [&str; 8] = [
    "monster",
    "creature",
    "ambient",
    "axolotls",
    "underground_water_creature",
    "water_creature",
    "water_ambient",
    "misc",
];

/// The registry `worldgen/structure_type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructureType {
    BuriedTreasure,
    DesertPyramid,
    EndCity,
    Fortress,
    Igloo,
    Jigsaw,
    JungleTemple,
    Mineshaft,
    NetherFossil,
    OceanMonument,
    OceanRuin,
    RuinedPortal,
    Shipwreck,
    Stronghold,
    SwampHut,
    WoodlandMansion,
}

impl StructureType {
    /// Every type, with its name without the namespace.
    pub const ALL: [(Self, &str); 16] = [
        (Self::BuriedTreasure, "buried_treasure"),
        (Self::DesertPyramid, "desert_pyramid"),
        (Self::EndCity, "end_city"),
        (Self::Fortress, "fortress"),
        (Self::Igloo, "igloo"),
        (Self::Jigsaw, "jigsaw"),
        (Self::JungleTemple, "jungle_temple"),
        (Self::Mineshaft, "mineshaft"),
        (Self::NetherFossil, "nether_fossil"),
        (Self::OceanMonument, "ocean_monument"),
        (Self::OceanRuin, "ocean_ruin"),
        (Self::RuinedPortal, "ruined_portal"),
        (Self::Shipwreck, "shipwreck"),
        (Self::Stronghold, "stronghold"),
        (Self::SwampHut, "swamp_hut"),
        (Self::WoodlandMansion, "woodland_mansion"),
    ];

    /// Whether the pieces of this type are written: the others start nowhere yet.
    #[must_use]
    pub fn is_written(self) -> bool {
        matches!(
            self,
            Self::SwampHut
                | Self::RuinedPortal
                | Self::DesertPyramid
                | Self::JungleTemple
                | Self::BuriedTreasure
                | Self::Mineshaft
                | Self::NetherFossil
                | Self::Shipwreck
                | Self::OceanRuin
                | Self::Igloo
                | Self::Stronghold
                | Self::Fortress
        )
    }

    fn from_name(name: &str) -> Option<Self> {
        let name = name.strip_prefix("minecraft:").unwrap_or(name);
        Self::ALL
            .iter()
            .find(|kind| kind.1 == name)
            .map(|kind| kind.0)
    }
}

/// `TerrainAdjustment`: how the terrain makes room for a structure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TerrainAdjustment {
    #[default]
    None,
    Bury,
    BeardThin,
    BeardBox,
    Encapsulate,
}

/// The structures whose pieces are read, and which start nowhere until a comparison with
/// vanilla has been made.
const NOT_COMPARED: [&str; 3] = [
    "minecraft:bastion_remnant",
    "minecraft:fortress",
    "minecraft:ruined_portal_nether",
];

/// A `VerticalAnchor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchor {
    Absolute(i32),
    AboveBottom(i32),
    BelowTop(i32),
}

impl Anchor {
    fn from_json(json: &Value) -> Result<Self, LoadError> {
        let held = ["absolute", "above_bottom", "below_top"]
            .into_iter()
            .find_map(|key| Some((key, json[key].as_i64()?)));
        let Some((key, value)) = held else {
            return invalid(format!("unknown height {json}"));
        };
        let value = i32::try_from(value).ok();
        let Some(value) = value.filter(|value| value.unsigned_abs() <= 4096) else {
            return invalid("a height out of the world");
        };
        Ok(match key {
            "absolute" => Self::Absolute(value),
            "above_bottom" => Self::AboveBottom(value),
            _ => Self::BelowTop(value),
        })
    }

    /// In a dimension which generates `height` blocks from `min_y`.
    fn resolve(self, min_y: i32, height: i32) -> i32 {
        match self {
            Self::Absolute(y) => y,
            Self::AboveBottom(above) => min_y + above,
            Self::BelowTop(below) => min_y + height - 1 - below,
        }
    }
}

/// The `uniform` height of a nether fossil, both ends included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FossilHeight {
    min: Anchor,
    max: Anchor,
}

impl FossilHeight {
    fn from_json(json: &Value) -> Result<Self, LoadError> {
        if json["type"].as_str().map(qualified).as_deref() != Some("minecraft:uniform") {
            return invalid(format!("unknown height provider {}", json["type"]));
        }
        Ok(Self {
            min: Anchor::from_json(&json["min_inclusive"])?,
            max: Anchor::from_json(&json["max_inclusive"])?,
        })
    }

    /// `UniformHeight.sample`: nothing is drawn for a range which holds none.
    pub(crate) fn sample(self, random: &mut impl RandomSource, min_y: i32, height: i32) -> i32 {
        let [min, max] = [self.min, self.max].map(|anchor| anchor.resolve(min_y, height));
        if min > max {
            return min;
        }
        random.next_int_bounded(max - min + 1) + min
    }
}

/// A `worldgen/structure`.
#[derive(Debug)]
pub struct Structure {
    pub name: String,
    pub kind: StructureType,
    /// The biomes it may start in, as indices in the registry of the world, sorted.
    pub biomes: Vec<u16>,
    /// The index of its step in `GenerationStep.Decoration`.
    pub step: usize,
    pub terrain_adaptation: TerrainAdjustment,
    /// The `mineshaft_type` of a mineshaft: the dark wood one of badlands.
    pub mesa: bool,
    /// The `height` of a nether fossil.
    pub fossil_height: Option<FossilHeight>,
    /// The `is_beached` of a shipwreck.
    pub beached: bool,
    /// What an ocean ruin asks for.
    pub ruin: Option<RuinConfig>,
    /// What a ruined portal asks for.
    pub portal: Option<PortalConfig>,
    /// What a jigsaw structure asks for, none if part of it is not written.
    pub jigsaw: Option<jigsaw::Config>,
    /// Whether it starts in a new world and its pieces are read and written.
    pub written: bool,
}

/// A structure of a set, as an index in [`Structures::structures`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub structure: usize,
    pub weight: i32,
}

/// A `worldgen/structure_set`: structures which share the chunks they start in.
#[derive(Debug)]
pub struct StructureSet {
    pub name: String,
    pub entries: Vec<Entry>,
    pub placement: Placement,
}

/// The two registries of a world, each sorted by name.
#[derive(Debug)]
pub struct Structures {
    pub structures: Vec<Structure>,
    pub sets: Vec<StructureSet>,
    /// The template pools of the jigsaw structures.
    pub pools: pool::Pools,
}

impl Structures {
    /// In a world whose biomes are `biomes`. A tag is one of the vanilla datapack.
    pub fn load(registries: &Registries, biomes: &[Biome]) -> Result<Self, LoadError> {
        let mut structures = Vec::new();
        for (name, json) in registries.structures() {
            let structure = Structure::from_json(name, json, biomes)
                .map_err(|e| LoadError(format!("{name}: {e}")))?;
            structures.push(structure);
        }
        let entries = registries.structure_sets();
        let names: Vec<&str> = entries.iter().map(|&(name, _)| name).collect();
        let mut sets = Vec::new();
        for &(name, json) in &entries {
            let set = StructureSet::from_json(name, json, &structures, &names, biomes)
                .map_err(|e| LoadError(format!("{name}: {e}")))?;
            sets.push(set);
        }
        // Vanilla follows a chain of exclusion zones without end: it overflows its stack
        // on a cycle, and each link multiplies the work by up to 1089.
        for set in &sets {
            let other = set.placement.exclusion().map(|zone| &sets[zone.set]);
            if other.is_some_and(|other| other.placement.exclusion().is_some()) {
                let name = &set.name;
                return invalid(format!(
                    "{name}: an exclusion zone of a set which has one is not supported"
                ));
            }
        }
        // A structure whose pools hold what is not written is left without them.
        for structure in &mut structures {
            let readable = |config: &jigsaw::Config| {
                let pools = pool::Pools::load(registries, &config.pools());
                pools.is_ok_and(|pools| pools.can_be_saved())
            };
            structure.jigsaw = structure.jigsaw.take().filter(readable);
            // What is read starts, but for those not yet compared with vanilla.
            structure.written |= structure.jigsaw.is_some();
            structure.written &= !NOT_COMPARED.contains(&structure.name.as_str());
        }
        let starts: Vec<&str> = structures
            .iter()
            .filter_map(|structure| structure.jigsaw.as_ref())
            .flat_map(jigsaw::Config::pools)
            .collect();
        let pools = pool::Pools::load(registries, &starts)?;
        Ok(Self {
            structures,
            sets,
            pools,
        })
    }
}

impl Structure {
    fn from_json(name: &str, json: &Value, biomes: &[Biome]) -> Result<Self, LoadError> {
        let kind = json["type"].as_str().and_then(StructureType::from_name);
        let Some(kind) = kind else {
            return invalid(format!("unknown structure type {}", json["type"]));
        };
        let step = json["step"].as_str();
        let Some(step) = step.and_then(|step| STEPS.iter().position(|&s| s == step)) else {
            return invalid(format!("unknown step {}", json["step"]));
        };
        let terrain_adaptation = match json.get("terrain_adaptation") {
            None => TerrainAdjustment::None,
            Some(value) => match value.as_str() {
                Some("none") => TerrainAdjustment::None,
                Some("bury") => TerrainAdjustment::Bury,
                Some("beard_thin") => TerrainAdjustment::BeardThin,
                Some("beard_box") => TerrainAdjustment::BeardBox,
                Some("encapsulate") => TerrainAdjustment::Encapsulate,
                _ => return invalid(format!("unknown terrain_adaptation {value}")),
            },
        };
        // Nothing spawns from them yet: only their shape is checked.
        let Some(overrides) = json["spawn_overrides"].as_object() else {
            return invalid("no spawn_overrides");
        };
        for (category, value) in overrides {
            let bounding_box = value["bounding_box"].as_str();
            if !MOB_CATEGORIES.contains(&category.as_str())
                || !matches!(bounding_box, Some("piece" | "full"))
            {
                return invalid(format!("unknown spawn override {category}"));
            }
        }
        let mineshaft = kind == StructureType::Mineshaft;
        let mesa = match json["mineshaft_type"].as_str() {
            Some("mesa") if mineshaft => true,
            Some("normal") if mineshaft => false,
            _ if !mineshaft => false,
            _ => return invalid(format!("unknown mineshaft_type {}", json["mineshaft_type"])),
        };
        let fossil_height = (kind == StructureType::NetherFossil)
            .then(|| FossilHeight::from_json(&json["height"]))
            .transpose()?;
        let ruin = match kind {
            StructureType::OceanRuin => Some(ruin_config(json)?),
            _ => None,
        };
        let portal = (kind == StructureType::RuinedPortal)
            .then(|| PortalConfig::from_json(&json["setups"], biomes))
            .transpose()?;
        let jigsaw = match kind {
            StructureType::Jigsaw => jigsaw::Config::from_json(json, terrain_adaptation)?,
            _ => None,
        };
        Ok(Self {
            jigsaw,
            written: kind.is_written(),
            portal,
            mesa,
            fossil_height,
            beached: json["is_beached"].as_bool() == Some(true),
            ruin,
            name: name.to_owned(),
            kind,
            biomes: biome_set(&json["biomes"], biomes)?,
            step,
            terrain_adaptation,
        })
    }
}

impl StructureSet {
    fn from_json(
        name: &str,
        json: &Value,
        structures: &[Structure],
        sets: &[&str],
        biomes: &[Biome],
    ) -> Result<Self, LoadError> {
        let Some(list) = json["structures"].as_array() else {
            return invalid("no structures");
        };
        let mut entries = Vec::with_capacity(list.len());
        let mut total = 0_i32;
        for entry in list {
            // Vanilla also takes a structure written out in the set.
            let structure = entry["structure"].as_str().map(qualified);
            let structure = structure.and_then(|s| structures.iter().position(|o| o.name == s));
            let Some(structure) = structure else {
                return invalid(format!("unknown structure {}", entry["structure"]));
            };
            let weight = integer(&entry["weight"], 1, i32::MAX)?;
            total = match total.checked_add(weight) {
                Some(total) => total,
                None => return invalid("the weights pass the largest integer"),
            };
            entries.push(Entry { structure, weight });
        }
        Ok(Self {
            name: name.to_owned(),
            entries,
            placement: Placement::from_json(&json["placement"], sets, biomes)?,
        })
    }
}

/// The fields of `OceanRuinStructure`, all of which its codec asks for.
fn ruin_config(json: &Value) -> Result<RuinConfig, LoadError> {
    let warm = match json["biome_temp"].as_str() {
        Some("warm") => true,
        Some("cold") => false,
        _ => return invalid(format!("unknown biome_temp {}", json["biome_temp"])),
    };
    let probability = |key: &str| {
        let value = json[key].as_f64().map(|value| value as f32);
        match value.filter(|value| (0.0..=1.0).contains(value)) {
            Some(value) => Ok(value),
            None => invalid(format!("{} is not a {key} from 0 to 1", json[key])),
        }
    };
    Ok(RuinConfig {
        warm,
        large_probability: probability("large_probability")?,
        cluster_probability: probability("cluster_probability")?,
    })
}

fn invalid<T>(what: impl Into<String>) -> Result<T, LoadError> {
    Err(LoadError(what.into()))
}

pub(super) fn qualified(name: &str) -> String {
    if name.contains(':') {
        name.to_owned()
    } else {
        format!("minecraft:{name}")
    }
}

/// `Codec.intRange`, which reads any number as an `int`.
fn integer(json: &Value, min: i32, max: i32) -> Result<i32, LoadError> {
    let value = json.as_f64().map(|value| value as i64);
    match value.filter(|v| (i64::from(min)..=i64::from(max)).contains(v)) {
        Some(value) => Ok(value as i32),
        None => invalid(format!("{json} is not an integer from {min} to {max}")),
    }
}

/// A `HolderSet` of biomes (a name, a `#` tag or a list of names), sorted.
fn biome_set(json: &Value, biomes: &[Biome]) -> Result<Vec<u16>, LoadError> {
    let index = |name: &str| {
        let index = biomes.iter().position(|biome| biome.name == name);
        index.and_then(|index| u16::try_from(index).ok())
    };
    let one = |value: &Value| {
        let found = value.as_str().map(qualified).and_then(|name| index(&name));
        found.map_or_else(|| invalid(format!("unknown biome {value}")), Ok)
    };
    let mut found = match json {
        Value::Array(list) => list.iter().map(one).collect::<Result<Vec<_>, _>>()?,
        Value::String(tag) if tag.starts_with('#') => {
            let tag = qualified(&tag[1..]);
            let registry = TAGS
                .iter()
                .find(|tags| tags.registry == "minecraft:worldgen/biome");
            let ids = registry.and_then(|r| r.tags.iter().find(|t| t.0 == tag));
            let Some((_, ids)) = ids else {
                return invalid(format!("unknown biome tag {tag}"));
            };
            let names = ids
                .iter()
                .filter_map(|&id| WORLDGEN_BIOME.registry.entries.get(usize::from(id)));
            names.filter_map(|name| index(name)).collect()
        }
        _ => vec![one(json)?],
    };
    found.sort_unstable();
    found.dedup();
    Ok(found)
}
