//! The dimensions of a world, as the NBT of `world_gen_settings.dat`: those of a new world
//! (`DedicatedServerProperties.WorldDimensionData`, `FlatLevelGeneratorSettings.CODEC`), and
//! what the stored ones ask of the terrain.

use blazerod_data::synced::{DIMENSION_TYPE, WORLDGEN_BIOME};
use blazerod_data::{Block, STRUCTURE_SETS, WORLD_PRESETS};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::flat::{FlatSettings, Layer};

use blazerod_text::json::{self, Json};

/// `DimensionType.Y_SIZE`.
pub const MAX_HEIGHT: i32 = 4064;
pub const OVERWORLD: &str = "minecraft:overworld";
const PLAINS: &str = "minecraft:plains";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Terrain {
    Flat(FlatSettings),
    /// A generator that does not exist yet. It is never replaced by a flat one.
    Unavailable(String),
}

/// A number whose integer value Java cannot take: vanilla fails to load the datapacks.
#[derive(Debug, PartialEq, Eq)]
pub struct BadNumber(pub String);

/// The `dimensions` of the preset `level_type`. Only the `flat` preset reads `settings`.
pub fn dimensions(level_type: &str, settings: &Json) -> Result<Compound, BadNumber> {
    let preset = |id: &str| WORLD_PRESETS.iter().find(|p| p.0 == id);
    let found = identifier(level_type).and_then(|id| preset(&id));
    let (name, text) = *found.unwrap_or_else(|| {
        log::warn!("Failed to parse level-type {level_type}, defaulting to minecraft:normal");
        preset("minecraft:normal").expect("vanilla preset")
    });
    let json = json::parse_object(text).expect("vanilla preset");
    let Tag::Compound(preset) = to_nbt(&json) else {
        unreachable!("vanilla preset");
    };
    let mut dimensions = compound(preset.get("dimensions"));
    if name == "minecraft:flat"
        && let Some(flat) = flat_settings(settings)?
    {
        let mut generator = Compound::new();
        generator.insert("type", string("minecraft:flat"));
        generator.insert("settings", Tag::Compound(flat));
        let mut overworld = compound(dimensions.get(OVERWORLD));
        overworld.insert("generator", Tag::Compound(generator));
        dimensions.insert(OVERWORLD, Tag::Compound(overworld));
    }
    Ok(dimensions)
}

/// The presets hold only integers, booleans, strings, lists and objects.
fn to_nbt(json: &Json) -> Tag {
    match json {
        Json::Null => unreachable!("vanilla preset"),
        Json::Bool(value) => Tag::Byte((*value).into()),
        Json::Number(text) => Tag::Int(text.parse().expect("vanilla preset")),
        Json::String(text) => string(text),
        Json::Array(elements) => Tag::List(elements.iter().map(to_nbt).collect()),
        Json::Object(entries) => {
            let mut compound = Compound::new();
            for (key, value) in entries {
                compound.insert(key.as_str(), to_nbt(value));
            }
            Tag::Compound(compound)
        }
    }
}

/// `FlatLevelGeneratorSettings.CODEC` as `resultOrPartial` leaves it: an invalid layer is
/// dropped and an invalid option takes its default. `None`, without a list of layers, keeps
/// the settings of the preset.
fn flat_settings(settings: &Json) -> Result<Option<Compound>, BadNumber> {
    let Some(Json::Array(elements)) = settings.get("layers") else {
        log::error!("No key layers in {settings}");
        return Ok(None);
    };
    let (mut layers, mut total) = (Vec::new(), 0i32);
    for element in elements {
        let height = match element.get("height") {
            Some(Json::Number(text)) => Some(int_value(text)?),
            _ => None,
        };
        let height = height.filter(|h| (0..=MAX_HEIGHT).contains(h));
        let block = element.get("block").and_then(json_identifier);
        match (height, block.filter(|id| Block::from_name(id).is_some())) {
            (Some(height), Some(block)) => {
                // Java's `int` sum wraps.
                total = total.wrapping_add(height);
                let mut layer = Compound::new();
                layer.insert("block", string(&block));
                layer.insert("height", Tag::Int(height));
                layers.push(Tag::Compound(layer));
            }
            _ => log::error!("Invalid flat layer: {element}"),
        }
    }
    if total > MAX_HEIGHT {
        // Used all the same, although vanilla cannot read such a world back.
        log::error!("Sum of layer heights is > {MAX_HEIGHT}");
    }

    let mut out = Compound::new();
    out.insert("layers", Tag::List(layers));
    for key in ["lakes", "features"] {
        let value = settings.get(key) == Some(&Json::Bool(true));
        out.insert(key, Tag::Byte(value.into()));
    }
    let biome = settings.get("biome").and_then(json_identifier);
    let biome = biome.filter(|id| WORLDGEN_BIOME.registry.id(id).is_some());
    let biome = biome.unwrap_or_else(|| {
        log::error!("Unknown biome, defaulting to plains");
        PLAINS.to_owned()
    });
    out.insert("biome", string(&biome));

    // A set, a list of sets, or nothing if any of them is unknown. There is no set tag.
    let set =
        |json: &Json| json_identifier(json).filter(|id| STRUCTURE_SETS.contains(&id.as_str()));
    let sets: Option<Vec<String>> = match settings.get("structure_overrides") {
        Some(Json::Array(elements)) => elements.iter().map(set).collect(),
        Some(single) => set(single).map(|set| vec![set]),
        None => None,
    };
    if let Some(sets) = sets {
        let value = match sets.as_slice() {
            [single] => string(single),
            _ => Tag::List(sets.iter().map(|set| string(set)).collect()),
        };
        out.insert("structure_overrides", value);
    }
    Ok(Some(out))
}

/// `LazilyParsedNumber.intValue`: the low 32 bits of the integer part.
fn int_value(text: &str) -> Result<i32, BadNumber> {
    if let Ok(value) = text.parse::<i64>() {
        return Ok(value as i32);
    }
    // `NumberLimits.parseBigDecimal`: the scale must stay under 10 000.
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let bad = || BadNumber(text.to_owned());
    let exponent: i64 = exponent.parse::<i32>().map_err(|_| bad())?.into();
    let scale = fraction.len() as i64 - exponent;
    if scale.abs() >= 10_000 {
        return Err(bad());
    }
    let digits = whole
        .trim_start_matches('-')
        .bytes()
        .chain(fraction.bytes());
    let count = (whole.trim_start_matches('-').len() + fraction.len()) as i64;
    // The digits left of the point, then the zeros the exponent adds.
    let value = digits
        .take((count - scale).clamp(0, count) as usize)
        .chain(std::iter::repeat_n(b'0', (-scale).max(0) as usize))
        .fold(0i32, |v, d| {
            v.wrapping_mul(10).wrapping_add(i32::from(d - b'0'))
        });
    Ok(if whole.starts_with('-') {
        value.wrapping_neg()
    } else {
        value
    })
}

/// `Identifier.tryParse`, with the namespace written out.
fn identifier(text: &str) -> Option<String> {
    let (namespace, path) = text.split_once(':').unwrap_or(("", text));
    let namespace = if namespace.is_empty() {
        "minecraft"
    } else {
        namespace
    };
    let valid = |part: &str, slash: bool| {
        part.bytes().all(|b| {
            matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-') || (slash && b == b'/')
        })
    };
    let ok = namespace != ".." && valid(namespace, false) && valid(path, true);
    ok.then(|| format!("{namespace}:{path}"))
}

fn json_identifier(json: &Json) -> Option<String> {
    match json {
        Json::String(text) => identifier(text),
        _ => None,
    }
}

/// The terrain of the overworld. `None` where vanilla's codecs refuse the stored dimensions;
/// noise settings are not checked yet, nothing reads them.
pub fn terrain(dimensions: &Compound) -> Option<Terrain> {
    let mut overworld = None;
    for (key, stem) in dimensions.iter() {
        let Tag::Compound(stem) = stem else {
            return None;
        };
        let kind = text(stem, "type")?;
        DIMENSION_TYPE.registry.id(&kind)?;
        let Some(Tag::Compound(generator)) = stem.get("generator") else {
            return None;
        };
        let terrain = match text(generator, "type")?.as_str() {
            "minecraft:flat" => Terrain::Flat(stored_flat(generator.get("settings")?)?),
            other @ ("minecraft:noise" | "minecraft:debug") => {
                Terrain::Unavailable(other.to_owned())
            }
            _ => return None,
        };
        if key.to_string_lossy() == OVERWORLD {
            overworld = Some(terrain);
        }
    }
    overworld
}

fn stored_flat(settings: &Tag) -> Option<FlatSettings> {
    let Tag::Compound(settings) = settings else {
        return None;
    };
    for key in ["lakes", "features"] {
        if settings.get(key).is_some() {
            number(settings, key)?;
        }
    }
    let Tag::List(layers) = settings.get("layers")? else {
        return None;
    };
    let layers = layers.iter().map(|layer| {
        let Tag::Compound(layer) = layer else {
            return None;
        };
        let height = number(layer, "height")? as i32;
        let height = u16::try_from(height)
            .ok()
            .filter(|&h| i32::from(h) <= MAX_HEIGHT)?;
        let block = Block::from_name(&identifier(&text(layer, "block")?)?)?;
        Some(Layer { height, block })
    });
    let biome_id = |name: &str| WORLDGEN_BIOME.registry.id(name);
    let biome = text(settings, "biome").and_then(|b| biome_id(&identifier(&b)?));
    Some(FlatSettings {
        layers: layers.collect::<Option<_>>()?,
        biome: biome.or_else(|| biome_id(PLAINS))?,
    })
}

/// Any numeric tag, as `NbtOps.getNumberValue`.
pub fn number(compound: &Compound, key: &str) -> Option<i64> {
    match compound.get(key)? {
        Tag::Byte(value) => Some((*value).into()),
        Tag::Short(value) => Some((*value).into()),
        Tag::Int(value) => Some((*value).into()),
        Tag::Long(value) => Some(*value),
        Tag::Float(value) => Some(*value as i64),
        Tag::Double(value) => Some(*value as i64),
        _ => None,
    }
}

fn text(compound: &Compound, key: &str) -> Option<String> {
    match compound.get(key)? {
        Tag::String(value) => Some(value.to_string_lossy()),
        _ => None,
    }
}

fn string(text: &str) -> Tag {
    Tag::String(text.into())
}

fn compound(tag: Option<&Tag>) -> Compound {
    match tag {
        Some(Tag::Compound(compound)) => compound.clone(),
        _ => Compound::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `WorldDimensionData.create`: an identifier of a preset, or else the normal one. The
    /// legacy names `default` and `largebiomes` are identifiers too, of no preset: vanilla
    /// never reaches its table of them.
    #[test]
    fn level_types_are_presets_or_legacy_names() {
        let made = |level_type: &str| dimensions(level_type, &Json::Null).unwrap();
        let normal = made("minecraft:normal");
        for (name, _) in WORLD_PRESETS {
            let bare = name.strip_prefix("minecraft:").unwrap();
            assert_eq!(made(name), made(bare), "{name}");
            assert_eq!(made(name) == normal, *name == "minecraft:normal", "{name}");
        }
        for unknown in ["", "default", "largebiomes", "other:flat", "not a name"] {
            assert_eq!(made(unknown), normal, "{unknown}");
        }
    }

    // Values taken from vanilla 26.4.1.
    #[test]
    fn layer_heights_convert_as_java_does() {
        for (text, expected) in [
            ("1.9", 1),
            ("-0.9", 0),
            ("100e-2", 1),
            ("1E2", 100),
            ("4294967297", 1),
            ("9223372036854775808", 0),
            ("18446744073709551617", 1),
            ("1e10", 1_410_065_408),
            ("1e9999", 0),
        ] {
            assert_eq!(int_value(text), Ok(expected), "{text}");
        }
        for text in ["1e10000", "1e-10000", "0e2147483648"] {
            assert!(int_value(text).is_err(), "{text}");
        }
    }

    #[test]
    fn layers_outside_the_height_range_are_dropped() {
        let text = r#"{"layers":[{"block":"stone","height":4065},{"block":"dirt","height":4064}]}"#;
        let settings = json::parse_object(text).unwrap();
        let out = flat_settings(&settings).unwrap().unwrap();
        let Some(Tag::List(layers)) = out.get("layers") else {
            panic!("no layers");
        };
        assert_eq!(layers.len(), 1);
    }

    #[test]
    fn structure_overrides_are_all_known_or_absent() {
        let written = |value: &str| {
            let text = format!("{{\"layers\":[],\"structure_overrides\":{value}}}");
            let settings = json::parse_object(&text).unwrap();
            let out = flat_settings(&settings).unwrap().unwrap();
            out.get("structure_overrides").cloned()
        };
        let village = Some(string("minecraft:villages"));
        assert_eq!(written("\"villages\""), village);
        assert_eq!(written("[\"minecraft:villages\"]"), village);
        assert_eq!(written("[]"), Some(Tag::List(Vec::new())));
        for absent in ["[\"villages\",\"nope\"]", "\"#minecraft:x\"", "5", "null"] {
            assert_eq!(written(absent), None, "{absent}");
        }
    }
}
