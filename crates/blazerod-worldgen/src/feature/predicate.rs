//! Block predicates (`BlockPredicate`), which placement modifiers test.

use blazerod_data::synced::{TAGS, WORLDGEN_BIOME};
use blazerod_data::{Block, BlockState, Fluid};
use serde_json::Value;

use super::{Heightmap, Level, Loader, invalid, kind, offset_by, survival::Survival};
use crate::density::LoadError;

/// The faces in the order of `Direction`.
const DIRECTIONS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

#[derive(Debug)]
pub(super) enum Predicate {
    True,
    Not(Box<Predicate>),
    AllOf(Vec<Predicate>),
    AnyOf(Vec<Predicate>),
    MatchingBlocks([i32; 3], Vec<u16>),
    MatchingBlockTag([i32; 3], &'static [u16]),
    MatchingFluids {
        offset: [i32; 3],
        fluids: Vec<u16>,
        state: Vec<FluidProperty>,
    },
    MatchingBiomes(Vec<u16>),
    HasSturdyFace([i32; 3], u32),
    Solid([i32; 3]),
    Replaceable([i32; 3]),
    WouldSurvive([i32; 3], BlockState, Survival),
    InsideWorldBounds([i32; 3]),
    Unobstructed,
    HeightRange([i32; 2]),
    VolumeMatch([[i32; 3]; 2], Box<Predicate>),
    BelowHeightmap(Heightmap),
}

/// A property of a fluid state (`StatePropertiesPredicate`), within a range of values.
/// Water and lava have `source` and `level` (`FlowingFluid`), an empty state none.
#[derive(Debug)]
pub(super) enum FluidProperty {
    Source(bool),
    Level([i32; 2]),
    /// A property which fluids do not have.
    Missing,
}

impl FluidProperty {
    fn matches(&self, state: BlockState) -> bool {
        if state.fluid() == Fluid::EMPTY {
            return false;
        }
        let amount = state.fluid_amount();
        match *self {
            // A source is a full fluid which does not fall.
            Self::Source(value) => (amount == 8 && !state.fluid_falling()) == value,
            Self::Level([min, max]) => (min..=max).contains(&amount.into()),
            Self::Missing => false,
        }
    }
}

/// The IDs of a tag of the vanilla datapack.
pub(crate) fn tag(registry: &str, name: &str) -> Result<&'static [u16], LoadError> {
    let name = super::qualified(name);
    let registry = TAGS.iter().find(|tags| tags.registry == registry);
    let tag = registry.and_then(|tags| tags.tags.iter().find(|tag| tag.0 == name));
    match tag {
        Some(tag) => Ok(tag.1),
        None => invalid(format!("unknown tag {name}")),
    }
}

fn block_tag(name: &str) -> Result<&'static [u16], LoadError> {
    tag("minecraft:block", name)
}

pub(super) fn in_block_tag(tag: &[u16], state: BlockState) -> bool {
    tag.contains(&state.block().id())
}

impl Predicate {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        let field = |key: &str| match json.get(key) {
            Some(value) => Ok(value),
            None => invalid(format!("block predicate: no {key}")),
        };
        let offset = || match json.get("offset") {
            Some(value) => offset(value, 16),
            None => Ok([0; 3]),
        };
        let list = || match field("predicates")?.as_array() {
            Some(list) => list.iter().map(|p| Self::from_json(p, loader)).collect(),
            None => invalid("predicates: not a list"),
        };
        Ok(match kind(json)? {
            "true" => Self::True,
            "not" => Self::Not(Box::new(Self::from_json(field("predicate")?, loader)?)),
            "all_of" => Self::AllOf(list()?),
            "any_of" => Self::AnyOf(list()?),
            "matching_blocks" => {
                let id = |name: &str| Block::from_name(name).map(Block::id);
                let blocks = set(holders(field("blocks")?, "minecraft:block", id)?);
                Self::MatchingBlocks(offset()?, blocks)
            }
            "matching_block_tag" => {
                let name = field("tag")?.as_str().unwrap_or_default();
                Self::MatchingBlockTag(offset()?, block_tag(name)?)
            }
            "matching_fluids" => {
                let id = |name: &str| Fluid::from_name(name).map(Fluid::id);
                let fluids = set(holders(field("fluids")?, "minecraft:fluid", id)?);
                let state = match json.get("state") {
                    Some(state) => fluid_properties(state)?,
                    None => Vec::new(),
                };
                let offset = offset()?;
                Self::MatchingFluids {
                    offset,
                    fluids,
                    state,
                }
            }
            "matching_biomes" => {
                let registry = &WORLDGEN_BIOME.registry;
                let id = |name: &str| loader.biome(name);
                let biomes = json.get("biomes").and_then(Value::as_str);
                Self::MatchingBiomes(set(match biomes.and_then(|b| b.strip_prefix('#')) {
                    Some(name) => {
                        let ids = tag("minecraft:worldgen/biome", name)?.iter();
                        let names = ids.filter_map(|&i| registry.entries.get(usize::from(i)));
                        names.filter_map(|name| id(name)).collect()
                    }
                    None => holders(field("biomes")?, "minecraft:worldgen/biome", id)?,
                }))
            }
            "has_sturdy_face" => {
                let face = field("direction")?.as_str().unwrap_or_default();
                let Some(face) = DIRECTIONS.iter().position(|&d| d == face) else {
                    return invalid("has_sturdy_face: unknown direction");
                };
                // `SupportType.FULL` is the first of the three kinds of a face.
                Self::HasSturdyFace(offset()?, 1 << (face * 3))
            }
            "solid" => Self::Solid(offset()?),
            "replaceable" => Self::Replaceable(offset()?),
            "would_survive" => {
                let state = block_state(field("state")?)?;
                let Some(survival) = Survival::of(state.block())? else {
                    let name = state.block().name();
                    return invalid(format!("would_survive is not written for {name}"));
                };
                Self::WouldSurvive(offset()?, state, survival)
            }
            "inside_world_bounds" => Self::InsideWorldBounds(offset()?),
            // The offset is only checked: a region has no entity to be in the way.
            "unobstructed" => Self::Unobstructed,
            "height_range" => {
                let anchor = |key| match loader.anchors.resolve(field(key)?) {
                    Some(y) => Ok(y),
                    None => invalid(format!("height_range: invalid {key}")),
                };
                Self::HeightRange([anchor("min_inclusive")?, anchor("max_inclusive")?])
            }
            "volume_match" => {
                let min = self::offset(field("min")?, 16)?;
                let max = self::offset(field("max")?, 16)?;
                if (0..3).any(|a| min[a] > max[a]) {
                    return invalid("volume_match: min bound cannot be larger than max bound");
                }
                let inner = Self::from_json(field("match")?, loader)?;
                Self::VolumeMatch([min, max], Box::new(inner))
            }
            "below_heightmap" => Self::BelowHeightmap(Heightmap::from_json(field("heightmap")?)?),
            other => return invalid(format!("unknown block predicate {other}")),
        })
    }

    /// The most tests of one block this predicate can make.
    pub(super) fn cost(&self) -> u64 {
        match self {
            Self::Not(inner) => inner.cost(),
            Self::AllOf(list) | Self::AnyOf(list) => {
                list.iter().fold(1, |sum, p| sum.saturating_add(p.cost()))
            }
            Self::VolumeMatch([min, max], inner) => {
                let volume = (0..3)
                    .map(|a| (max[a] - min[a] + 1) as u64)
                    .product::<u64>();
                volume.saturating_mul(inner.cost())
            }
            _ => 1,
        }
    }

    pub(super) fn test(&self, level: &impl Level, pos: [i32; 3]) -> bool {
        let at = |offset| level.block(offset_by(pos, offset));
        match self {
            Self::True | Self::Unobstructed => true,
            Self::Not(inner) => !inner.test(level, pos),
            Self::AllOf(list) => list.iter().all(|p| p.test(level, pos)),
            Self::AnyOf(list) => list.iter().any(|p| p.test(level, pos)),
            Self::MatchingBlocks(offset, blocks) => {
                blocks.binary_search(&at(*offset).block().id()).is_ok()
            }
            Self::MatchingBlockTag(offset, tag) => in_block_tag(tag, at(*offset)),
            Self::MatchingFluids {
                offset,
                fluids,
                state,
            } => {
                let block = at(*offset);
                fluids.binary_search(&block.fluid().id()).is_ok()
                    && state.iter().all(|p| p.matches(block))
            }
            Self::MatchingBiomes(biomes) => biomes.binary_search(&level.biome(pos)).is_ok(),
            Self::HasSturdyFace(offset, face) => at(*offset).sturdy_faces() & face != 0,
            Self::Solid(offset) => at(*offset).legacy_solid(),
            Self::Replaceable(offset) => at(*offset).replaceable(),
            Self::WouldSurvive(offset, state, survival) => {
                survival.survives(level, *state, offset_by(pos, *offset))
            }
            Self::InsideWorldBounds(offset) => level.holds(offset_by(pos, *offset)[1]),
            &Self::HeightRange([min, max]) => (min..=max).contains(&pos[1]),
            Self::VolumeMatch([min, max], inner) => (min[0]..=max[0]).all(|x| {
                (min[2]..=max[2]).all(|z| {
                    (min[1]..=max[1]).all(|y| inner.test(level, offset_by(pos, [x, y, z])))
                })
            }),
            Self::BelowHeightmap(map) => pos[1] < level.height(*map, pos[0], pos[2]),
        }
    }
}

/// A `Vec3i` whose values stay within `limit` of 0.
pub(super) fn offset(json: &Value, limit: i32) -> Result<[i32; 3], LoadError> {
    let values = json.as_array().filter(|list| list.len() == 3);
    let values = values.and_then(|list| {
        let int = |v: &Value| v.as_i64().and_then(|v| i32::try_from(v).ok());
        Some([int(&list[0])?, int(&list[1])?, int(&list[2])?])
    });
    match values.filter(|v| v.iter().all(|v| v.unsigned_abs() <= limit.unsigned_abs())) {
        Some(values) => Ok(values),
        None => invalid(format!("invalid offset {json}")),
    }
}

/// A block state of a datapack (`BlockState.CODEC`).
pub(super) fn block_state(json: &Value) -> Result<BlockState, LoadError> {
    let state = crate::terrain::block_state(json);
    state.map_or_else(|| invalid(format!("unknown block state {json}")), Ok)
}

/// The members of a list, once each and sorted: a datapack may repeat one without end,
/// and a test must not cost its length.
fn set(mut ids: Vec<u16>) -> Vec<u16> {
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// A `HolderSet`: a name, a `#` tag or a list of names.
pub(super) fn holders(
    json: &Value,
    registry: &str,
    id: impl Fn(&str) -> Option<u16>,
) -> Result<Vec<u16>, LoadError> {
    let one = |value: &Value| {
        let name = value.as_str().map(super::qualified);
        match name.as_deref().and_then(&id) {
            Some(id) => Ok(id),
            None => invalid(format!("unknown entry {value} of {registry}")),
        }
    };
    match json {
        Value::Array(list) => list.iter().map(one).collect(),
        Value::String(name) if name.starts_with('#') => Ok(tag(registry, &name[1..])?.to_vec()),
        _ => Ok(vec![one(json)?]),
    }
}

fn fluid_properties(json: &Value) -> Result<Vec<FluidProperty>, LoadError> {
    let Some(properties) = json.as_object() else {
        return invalid("matching_fluids: invalid state");
    };
    let property = |(name, value): (&String, &Value)| {
        // A value the property cannot have matches nothing, as a missing property does.
        let level = |text: &str| text.parse().ok().filter(|level| (1..=8).contains(level));
        let property = match (name.as_str(), value) {
            ("source", Value::String(source)) => source.parse().ok().map(FluidProperty::Source),
            ("level", Value::String(value)) => {
                level(value).map(|level| FluidProperty::Level([level; 2]))
            }
            // A range, either end of which may be left open.
            ("level", Value::Object(range)) => {
                let end = |key, open| match range.get(key) {
                    None => Ok(Some(open)),
                    Some(Value::String(value)) => Ok(level(value)),
                    Some(_) => invalid(format!("matching_fluids: invalid {name}")),
                };
                let [min, max] = [end("min", 1)?, end("max", 8)?];
                min.zip(max)
                    .map(|(min, max)| FluidProperty::Level([min, max]))
            }
            (_, Value::String(_)) => None,
            _ => return invalid(format!("matching_fluids: invalid {name}")),
        };
        Ok(property.unwrap_or(FluidProperty::Missing))
    };
    properties.iter().map(property).collect()
}
