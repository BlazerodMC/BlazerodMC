//! Block state providers (`BlockStateProvider`): the block a feature places at a
//! position.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{
    Level, Loader, invalid, kind,
    predicate::{Predicate, block_state, holders},
};
use crate::{
    density::LoadError,
    noise::{Noise, NoiseParameters, NoiseStack, PerlinNoise},
    provider::{IntProvider, Weighted},
    random::{LegacyRandom, RandomSource},
};

/// The directions in the order of `Direction`, as a provider draws one.
const DIRECTIONS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
/// Providers written in one another. Vanilla has no limit; its own reach 2.
const MAX_DEPTH: u32 = 16;
/// Providers one provider may be made of, by name or written there: a registry entry
/// which names another many times over would else be read without end. Vanilla's own
/// reach 3.
const MAX_PARTS: u32 = 1024;

/// A noise of a provider, made from its own seed.
#[derive(Debug)]
pub(super) struct Field {
    noise: NoiseStack<PerlinNoise>,
    scale: f32,
}

impl Field {
    fn read(json: &Value, noise: &str, scale: &str, seed: i64) -> Result<Self, LoadError> {
        let parameters = NoiseParameters::from_json(&json[noise].to_string())
            .map_err(|e| LoadError(format!("{noise}: {e}")))?;
        let scale = json[scale].as_f64().map(|v| v as f32);
        let Some(scale) = scale.filter(|s| *s > 0.0 && s.is_finite()) else {
            return invalid("block state provider: invalid scale");
        };
        Ok(Self {
            noise: parameters.create(&mut LegacyRandom::new(seed)),
            scale,
        })
    }

    fn value(&self, pos: [i32; 3]) -> f32 {
        let [x, y, z] = pos.map(|v| f64::from(v) * f64::from(self.scale));
        self.noise.sample(x, y, z)
    }

    /// As `value`, but the position is multiplied in floats, as vanilla's slow noise is.
    fn coarse(&self, pos: [i32; 3]) -> f32 {
        let [x, y, z] = pos.map(|v| f64::from(v as f32 * self.scale));
        self.noise.sample(x, y, z)
    }
}

#[derive(Debug)]
pub(super) enum StateProvider {
    Simple(BlockState),
    Weighted(Weighted<BlockState>),
    Rotated(Box<StateProvider>, Option<usize>),
    RandomizedInt {
        source: Box<StateProvider>,
        property: String,
        values: IntProvider,
    },
    RuleBased {
        fallback: Option<Box<StateProvider>>,
        rules: Vec<(Predicate, StateProvider)>,
    },
    /// In the order of the list or tag, which a draw goes by.
    RandomBlock(Vec<u16>),
    CopyProperties(Box<StateProvider>),
    Noise {
        noise: Box<Field>,
        states: Vec<BlockState>,
    },
    NoiseThreshold {
        noise: Box<Field>,
        threshold: f32,
        high_chance: f32,
        default: BlockState,
        low: Vec<BlockState>,
        high: Vec<BlockState>,
    },
    DualNoise {
        variety: [i32; 2],
        slow: Box<Field>,
        noise: Box<Field>,
        states: Vec<BlockState>,
    },
}

/// `NoiseProvider.getRandomState`: the state at the place of the noise in the list.
fn by_noise(states: &[BlockState], noise: f32) -> BlockState {
    let place = ((1.0 + noise) / 2.0).clamp(0.0, 0.9999);
    let index = (place * states.len() as f32) as usize;
    states[index.min(states.len() - 1)]
}

fn pick(states: &[BlockState], random: &mut impl RandomSource) -> BlockState {
    states[random.next_int_bounded(states.len() as i32) as usize]
}

/// The value of a property of `state`.
fn value(state: BlockState, name: &str) -> Option<&'static str> {
    state.properties().find(|p| p.0 == name).map(|p| p.1)
}

/// `trySetValue` of the `axis` and `facing` properties which have the values vanilla's
/// constants do: all three axes, all six directions or the four horizontal ones (which
/// refuse a vertical draw).
fn rotated(state: BlockState, direction: usize) -> BlockState {
    let name = DIRECTIONS[direction];
    let axis = ["y", "y", "z", "z", "x", "x"][direction];
    let has = |state: BlockState, property, value| state.with_property(property, value).is_some();
    let mut state = state;
    if has(state, "axis", "y") {
        state = state.with_property("axis", axis).unwrap_or(state);
    }
    let horizontal = has(state, "facing", "north") && !has(state, "facing", "down");
    let every = has(state, "facing", "down") && has(state, "facing", "up");
    if every || horizontal {
        state = state.with_property("facing", name).unwrap_or(state);
    }
    state
}

impl StateProvider {
    /// A name of the registry, a block state or a provider written there.
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        Self::read(json, loader, 0, &mut 0)
    }

    fn read(json: &Value, loader: &Loader, depth: u32, parts: &mut u32) -> Result<Self, LoadError> {
        *parts += 1;
        if depth > MAX_DEPTH || *parts > MAX_PARTS {
            return invalid("block state providers are nested too deeply, or too many");
        }
        if let Some(name) = json.as_str() {
            let name = super::qualified(name);
            return match loader.registries.block_state_provider(&name) {
                Some(entry) => Self::read(entry, loader, depth + 1, parts),
                None => invalid(format!("unknown block state provider {name}")),
            };
        }
        if json.get("type").is_none() {
            return Ok(Self::Simple(block_state(json)?));
        }
        let inner = |key: &str, parts: &mut u32| {
            Self::read(&json[key], loader, depth + 1, parts).map(Box::new)
        };
        let states = |key: &str| {
            let list = json[key].as_array().filter(|list| !list.is_empty());
            match list {
                Some(list) => list.iter().map(block_state).collect::<Result<Vec<_>, _>>(),
                None => invalid(format!("block state provider: no {key}")),
            }
        };
        let chance = |key: &str, min: f32| {
            let value = json[key].as_f64().map(|v| v as f32);
            let value = value.filter(|v| (min..=1.0).contains(v));
            value.map_or_else(
                || invalid(format!("block state provider: invalid {key}")),
                Ok,
            )
        };
        let seed = || {
            let seed = json["seed"].as_i64();
            seed.map_or_else(|| invalid("block state provider: no seed"), Ok)
        };
        let noise = || Field::read(json, "noise", "scale", seed()?).map(Box::new);
        Ok(match kind(json)? {
            "simple" => Self::Simple(block_state(&json["state"])?),
            "weighted" => {
                let read = |data: &Value| block_state(data).ok();
                let entries = Weighted::from_json(&json["entries"], read);
                Self::Weighted(entries.map_or_else(|| invalid("weighted: invalid entries"), Ok)?)
            }
            "rotated" => {
                let direction = match json.get("direction") {
                    None => None,
                    Some(value) => {
                        let found = DIRECTIONS.iter().position(|&d| value == d);
                        Some(found.map_or_else(|| invalid("rotated: unknown direction"), Ok)?)
                    }
                };
                Self::Rotated(inner("state", parts)?, direction)
            }
            "randomized_int" => {
                let Some(property) = json["property"].as_str() else {
                    return invalid("randomized_int: no property");
                };
                let values = IntProvider::from_json(&json["values"]);
                let values =
                    values.map_or_else(|| invalid("randomized_int: invalid values"), Ok)?;
                Self::RandomizedInt {
                    source: inner("source", parts)?,
                    property: property.to_owned(),
                    values,
                }
            }
            "rule_based" => {
                let Some(rules) = json["rules"].as_array() else {
                    return invalid("rule_based: no rules");
                };
                let rule = |rule: &Value| {
                    let if_true = Predicate::from_json(&rule["if_true"], loader)?;
                    let then = Self::read(&rule["then"], loader, depth + 1, parts)?;
                    Ok((if_true, then))
                };
                let rules = rules.iter().map(rule);
                let rules = rules.collect::<Result<_, LoadError>>()?;
                let fallback = json.get("fallback");
                Self::RuleBased {
                    fallback: fallback.map(|_| inner("fallback", parts)).transpose()?,
                    rules,
                }
            }
            "random_block" => {
                let id = |name: &str| Block::from_name(name).map(Block::id);
                Self::RandomBlock(holders(&json["blocks"], "minecraft:block", id)?)
            }
            "copy_properties" => Self::CopyProperties(inner("source", parts)?),
            "noise" => Self::Noise {
                noise: noise()?,
                states: states("states")?,
            },
            "noise_threshold" => Self::NoiseThreshold {
                noise: noise()?,
                threshold: chance("threshold", -1.0)?,
                high_chance: chance("high_chance", 0.0)?,
                default: block_state(&json["default_state"])?,
                low: states("low_states")?,
                high: states("high_states")?,
            },
            "dual_noise" => {
                // `InclusiveRange.codec`: one number, a pair or an object.
                let range = &json["variety"];
                let ends = match range {
                    Value::Array(list) if list.len() == 2 => [&list[0], &list[1]],
                    Value::Object(_) => [&range["min_inclusive"], &range["max_inclusive"]],
                    one => [one, one],
                };
                let end = |v: &Value| v.as_i64().filter(|v| (1..=64).contains(v));
                let (Some(min), Some(max)) = (end(ends[0]), end(ends[1])) else {
                    return invalid("dual_noise: invalid variety");
                };
                if min > max {
                    return invalid("dual_noise: invalid variety");
                }
                let slow = Field::read(json, "slow_noise", "slow_scale", seed()?)?;
                Self::DualNoise {
                    variety: [min as i32, max as i32],
                    slow: Box::new(slow),
                    noise: noise()?,
                    states: states("states")?,
                }
            }
            other => return invalid(format!("unknown block state provider {other}")),
        })
    }

    /// The most one draw costs, in blocks looked at.
    pub(super) fn cost(&self) -> u64 {
        match self {
            Self::Rotated(inner, _) | Self::CopyProperties(inner) => inner.cost(),
            Self::RandomizedInt { source, .. } => source.cost(),
            Self::RuleBased { fallback, rules } => {
                let rules = rules
                    .iter()
                    .map(|(if_true, then)| if_true.cost().saturating_add(then.cost()));
                let fallback = fallback.as_ref().map_or(1, |f| f.cost());
                rules.fold(fallback, u64::saturating_add)
            }
            // Each noise counts for its octaves, of which vanilla's codec allows 32.
            Self::Noise { .. } | Self::NoiseThreshold { .. } => 32,
            &Self::DualNoise { variety, .. } => 32 * (variety[1] as u64 + 2),
            Self::Simple(_) | Self::Weighted(_) | Self::RandomBlock(_) => 1,
        }
    }

    /// The blocks a draw can give, apart from the block already at the position.
    pub(super) fn blocks(&self, out: &mut Vec<Block>) {
        let add = |states: &[BlockState], out: &mut Vec<Block>| {
            out.extend(states.iter().map(|state| state.block()));
        };
        match self {
            Self::Simple(state) => out.push(state.block()),
            Self::Weighted(list) => out.extend(list.values().map(|state| state.block())),
            Self::Rotated(inner, _) | Self::CopyProperties(inner) => inner.blocks(out),
            Self::RandomizedInt { source, .. } => source.blocks(out),
            Self::RuleBased { fallback, rules } => {
                rules.iter().for_each(|(_, then)| then.blocks(out));
                fallback.iter().for_each(|f| f.blocks(out));
            }
            Self::RandomBlock(ids) => out.extend(ids.iter().filter_map(|&id| Block::from_id(id))),
            Self::Noise { states, .. } | Self::DualNoise { states, .. } => add(states, out),
            Self::NoiseThreshold {
                default, low, high, ..
            } => {
                add(&[*default], out);
                add(low, out);
                add(high, out);
            }
        }
    }

    /// `getState`: where there is nothing to give, the block already there.
    pub(super) fn state(
        &self,
        level: &impl Level,
        random: &mut impl RandomSource,
        pos: [i32; 3],
    ) -> BlockState {
        let state = self.optional(level, random, pos);
        state.unwrap_or_else(|| level.block(pos))
    }

    /// `getOptionalState`: none from rules of which none holds, or an empty list.
    pub(super) fn optional(
        &self,
        level: &impl Level,
        random: &mut impl RandomSource,
        pos: [i32; 3],
    ) -> Option<BlockState> {
        Some(match self {
            Self::Simple(state) => *state,
            Self::Weighted(list) => *list.pick(random),
            Self::Rotated(inner, direction) => {
                let direction = direction.unwrap_or_else(|| random.next_int_bounded(6) as usize);
                rotated(inner.state(level, random, pos), direction)
            }
            Self::RandomizedInt {
                source,
                property,
                values,
            } => {
                let state = source.state(level, random, pos);
                // Only for a property of numbers which holds the whole range.
                let numbers = value(state, property).is_some_and(|v| v.parse::<i32>().is_ok());
                let [min, max] = values.bounds();
                let holds = |i: i32| state.with_property(property, &i.to_string()).is_some();
                if !numbers || !(min..=max).all(holds) {
                    return Some(state);
                }
                let drawn = values.sample(random).to_string();
                state.with_property(property, &drawn).unwrap_or(state)
            }
            Self::RuleBased { fallback, rules } => {
                for (if_true, then) in rules {
                    if if_true.test(level, pos)
                        && let Some(state) = then.optional(level, random, pos)
                    {
                        return Some(state);
                    }
                }
                return fallback.as_ref()?.optional(level, random, pos);
            }
            Self::RandomBlock(ids) => {
                if ids.is_empty() {
                    return None;
                }
                let id = ids[random.next_int_bounded(ids.len() as i32) as usize];
                Block::from_id(id)?.default_state()
            }
            Self::CopyProperties(source) => {
                let state = source.state(level, random, pos);
                state.with_properties_of(level.block(pos))
            }
            Self::Noise { noise, states } => by_noise(states, noise.value(pos)),
            Self::NoiseThreshold {
                noise,
                threshold,
                high_chance,
                default,
                low,
                high,
            } => {
                if noise.value(pos) < *threshold {
                    pick(low, random)
                } else if random.next_float() < *high_chance {
                    pick(high, random)
                } else {
                    *default
                }
            }
            Self::DualNoise {
                variety: [min, max],
                slow,
                noise,
                states,
            } => {
                // `Mth.clampedMap` of -1..1 to the varieties.
                let factor = (f64::from(slow.coarse(pos)) + 1.0) / 2.0;
                let [low, high] = [f64::from(*min), f64::from(*max + 1)];
                let at = low + factor.clamp(0.0, 1.0) * (high - low);
                let possible: Vec<_> = (0..at as i32)
                    .map(|i| {
                        let [x, y, z] = pos;
                        let x = x.wrapping_add(i.wrapping_mul(54545));
                        let z = z.wrapping_add(i.wrapping_mul(34234));
                        by_noise(states, slow.coarse([x, y, z]))
                    })
                    .collect();
                if possible.is_empty() {
                    return None;
                }
                by_noise(&possible, noise.value(pos))
            }
        })
    }
}
