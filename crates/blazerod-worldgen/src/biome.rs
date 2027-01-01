//! Which biome is where: the biome sources, the parameter lists of the multi-noise one,
//! and the biomes of a chunk.

mod chunk;
mod climate;
mod kept;
mod source;

use std::collections::HashMap;

use serde_json::Value;

use crate::density::{LoadError, Registries};
pub use chunk::{ChunkBiomes, NoiseBiomes, hash_seed, zoom};
use climate::{Bounds, Tree};
pub use climate::{Target, quantize, squared_distance};
use kept::Climate;
pub use kept::SourceClimates;
pub use source::BiomeSource;
pub(crate) use source::out_from;

/// The names of the six parameters in JSON, in the order of a [`Target`].
const PARAMETERS: [&str; 6] = [
    "temperature",
    "humidity",
    "continentalness",
    "erosion",
    "depth",
    "weirdness",
];

/// `Climate.ParameterList`: biomes, each with the ranges of climate where it belongs.
#[derive(Clone, Debug)]
pub struct ParameterList {
    biomes: Vec<String>,
    tree: Tree,
}

/// Queries one [`ParameterList`], remembering the last answer as vanilla does: where two
/// entries are as close, that one stays.
#[derive(Debug)]
pub struct Search<'a> {
    list: &'a ParameterList,
    last: Option<u32>,
}

impl Search<'_> {
    /// The biome of the climate `target`, as an index in [`ParameterList::biomes`].
    pub fn find(&mut self, target: &Target) -> u16 {
        self.list.tree.search(target, &mut self.last)
    }

    /// [`Self::find`] for a target whose [`ParameterList::only_closest`] is `leaf`.
    fn known(&mut self, leaf: u32) -> u16 {
        self.last = Some(leaf);
        self.list.tree.value(leaf)
    }
}

struct Entry {
    biome: String,
    bounds: Bounds,
}

impl ParameterList {
    /// The biomes of the list, without repeats, in the order they first appear.
    pub fn biomes(&self) -> &[String] {
        &self.biomes
    }

    /// The entry closest to `target` if it is alone to be so: every search then answers
    /// it, whatever it remembers.
    fn only_closest(&self, target: &Target) -> Option<u32> {
        self.tree.only_closest(target)
    }

    /// What one search answers for `climates`, asked in order. Where two entries are as
    /// close, the one answered before stays: those searches are made again, the others
    /// only remembered.
    fn answers(&self, climates: &[Climate]) -> Vec<u16> {
        let mut search = self.search();
        let answers = climates.iter().map(|climate| match climate.only {
            Some(leaf) => search.known(leaf),
            None => search.find(&climate.target),
        });
        answers.collect()
    }

    /// A search with nothing remembered yet, like that of a new thread of vanilla.
    pub fn search(&self) -> Search<'_> {
        Search {
            list: self,
            last: None,
        }
    }

    /// The list of a `multi_noise` biome source: `biomes` written out, or a `preset`
    /// naming an entry of `multi_noise_biome_source_parameter_list`.
    pub fn from_source(registries: &Registries, source: &Value) -> Result<Self, LoadError> {
        if let Some(biomes) = source.get("biomes") {
            let entries = entries(biomes, quantize)?;
            validate(&entries)?;
            return Self::new(entries);
        }
        let Some(name) = source.get("preset").and_then(Value::as_str) else {
            return Err(LoadError("multi_noise: biomes or preset missing".into()));
        };
        let report = registries.biome_parameters(name)?;
        // The data generator wrote each quantized value divided by 10000: rounding gets
        // it back, where truncating could lose one.
        let entries = entries(&report["biomes"], |v| (v * 10000.0).round() as i64)?;
        Self::new(entries)
    }

    fn new(entries: Vec<Entry>) -> Result<Self, LoadError> {
        let mut biomes: Vec<String> = Vec::new();
        let mut known = HashMap::new();
        let mut leaves = Vec::with_capacity(entries.len());
        for entry in entries {
            let index = *known.entry(entry.biome).or_insert_with_key(|name| {
                biomes.push(name.clone());
                biomes.len() - 1
            });
            let index = u16::try_from(index).map_err(|_| LoadError("too many biomes".into()))?;
            leaves.push((entry.bounds, index));
        }
        if leaves.is_empty() {
            return Err(LoadError("multi_noise: no biome".into()));
        }
        Ok(Self {
            biomes,
            tree: Tree::new(leaves.into_iter()),
        })
    }
}

fn entries(json: &Value, quantize: impl Fn(f32) -> i64) -> Result<Vec<Entry>, LoadError> {
    let invalid = |what: &str| LoadError(format!("multi_noise: invalid {what}"));
    let number = |value: &Value, min: f32, max: f32| {
        let value = value.as_f64().map(|v| v as f32);
        value.filter(|v| (min..=max).contains(v))
    };
    // `ExtraCodecs.intervalCodec`: a value, a pair, or `min` and `max`.
    let range = |value: &Value| {
        let (min, max) = match value {
            Value::Array(pair) if pair.len() == 2 => (&pair[0], &pair[1]),
            Value::Object(_) => (&value["min"], &value["max"]),
            single => (single, single),
        };
        let (min, max) = (number(min, -2.0, 2.0)?, number(max, -2.0, 2.0)?);
        (min <= max).then(|| (quantize(min), quantize(max)))
    };
    let list = json.as_array().ok_or_else(|| invalid("biomes"))?;
    list.iter()
        .map(|entry| {
            let biome = entry["biome"].as_str().ok_or_else(|| invalid("biome"))?;
            let parameters = &entry["parameters"];
            let mut bounds = [(0, 0); 7];
            for (bound, name) in bounds.iter_mut().zip(PARAMETERS) {
                *bound = range(&parameters[name]).ok_or_else(|| invalid(name))?;
            }
            let offset = number(&parameters["offset"], 0.0, 1.0);
            let offset = quantize(offset.ok_or_else(|| invalid("offset"))?);
            bounds[6] = (offset, offset);
            let biome = if biome.contains(':') {
                biome.to_owned()
            } else {
                format!("minecraft:{biome}")
            };
            Ok(Entry { biome, bounds })
        })
        .collect()
}

/// `ParameterList.validate`: two biomes may not overlap in every parameter with the same
/// offset.
fn validate(entries: &[Entry]) -> Result<(), LoadError> {
    let overlap = |a: (i64, i64), b: (i64, i64)| a == b || a.0.max(b.0) < a.1.min(b.1);
    for (i, first) in entries.iter().enumerate() {
        for (j, second) in entries.iter().enumerate().skip(i + 1) {
            if first.biome != second.biome
                && first.bounds[6] == second.bounds[6]
                && (0..6).all(|p| overlap(first.bounds[p], second.bounds[p]))
            {
                return Err(LoadError(format!(
                    "multi_noise: entries {i} and {j} overlap in all noise parameters"
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answers from kept climates are those of one search of each target in order,
    /// which settles ties by what it answered before.
    #[test]
    fn kept_climates_give_the_answers_of_the_searches_in_order() {
        let mut state = 1_u64;
        let mut draw = move |range: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) % range
        };
        // Few values, so that ties are common.
        let entries = (0..120).map(|i| {
            let mut bounds = [(0, 0); 7];
            for bound in bounds.iter_mut().take(6) {
                let min = draw(6) as i64 - 3;
                *bound = (min, min + draw(2) as i64);
            }
            let biome = format!("minecraft:{}", i % 30);
            Entry { biome, bounds }
        });
        let list = ParameterList::new(entries.collect()).unwrap();
        let climates: Vec<Climate> = (0..5000)
            .map(|_| {
                let target = std::array::from_fn(|_| draw(9) as i64 - 4);
                let only = list.only_closest(&target);
                Climate { target, only }
            })
            .collect();
        let tied = climates.iter().filter(|c| c.only.is_none()).count();
        assert!(
            (500..4500).contains(&tied),
            "{tied} tied of {}",
            climates.len()
        );
        let mut search = list.search();
        let expected: Vec<u16> = climates.iter().map(|c| search.find(&c.target)).collect();
        assert_eq!(list.answers(&climates), expected);
    }
}
