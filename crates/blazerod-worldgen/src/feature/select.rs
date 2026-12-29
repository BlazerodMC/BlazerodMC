//! The features which place other ones (`random_selector`, `simple_random_selector`,
//! `random_boolean_selector`, `weighted_random_selector`, `sequence`, `overlay`).

use std::sync::Arc;

use serde_json::Value;

use super::{Loader, Nested, invalid};
use crate::{density::LoadError, provider::Weighted, random::RandomSource, region::Region};

#[derive(Debug)]
pub enum Selector {
    /// The first one whose chance comes up, or the last.
    Chances(Vec<(f32, Arc<Nested>)>, Arc<Nested>),
    /// Any of them.
    Any(Vec<Arc<Nested>>),
    Boolean(Arc<Nested>, Arc<Nested>),
    Weighted(Weighted<Arc<Nested>>),
    /// All of them, until one builds nothing.
    Sequence(Vec<Arc<Nested>>),
    /// All of them.
    Overlay(Vec<Arc<Nested>>),
}

impl Selector {
    pub(super) fn from_json(
        kind: &str,
        json: &Value,
        loader: &mut Loader,
    ) -> Result<Self, LoadError> {
        // A `HolderSet`: one placed feature or a list of them, not empty.
        let list = |loader: &mut Loader| {
            let list = match &json["features"] {
                Value::Array(list) => list.iter().collect(),
                Value::Null => Vec::new(),
                one => vec![one],
            };
            if list.is_empty() {
                return invalid(format!("{kind}: no features"));
            }
            let nested = |json| loader.nested(json);
            list.into_iter().map(nested).collect::<Result<Vec<_>, _>>()
        };
        Ok(match kind {
            "minecraft:random_selector" => {
                let Some(entries) = json["features"].as_array() else {
                    return invalid("random_selector: no features");
                };
                let entry = |entry: &Value| {
                    let chance = entry["chance"].as_f64().map(|c| c as f32);
                    let Some(chance) = chance.filter(|c| (0.0..=1.0).contains(c)) else {
                        return invalid("random_selector: invalid chance");
                    };
                    Ok((chance, loader.nested(&entry["feature"])?))
                };
                let entries = entries.iter().map(entry).collect::<Result<_, _>>()?;
                Self::Chances(entries, loader.nested(&json["default"])?)
            }
            "minecraft:simple_random_selector" => Self::Any(list(loader)?),
            "minecraft:random_boolean_selector" => Self::Boolean(
                loader.nested(&json["feature_true"])?,
                loader.nested(&json["feature_false"])?,
            ),
            "minecraft:weighted_random_selector" => {
                // Read first, as the weighted list cannot hold an error.
                let Some(entries) = json["features"].as_array() else {
                    return invalid("weighted_random_selector: no features");
                };
                let mut order = Vec::new();
                let mut places = entries.clone();
                for (index, entry) in places.iter_mut().enumerate() {
                    order.push(loader.nested(&entry["data"])?);
                    entry["data"] = index.into();
                }
                let read = |data: &Value| order.get(data.as_u64()? as usize).cloned();
                let weighted = Weighted::from_json(&Value::Array(places), read);
                Self::Weighted(
                    weighted
                        .map_or_else(|| invalid("weighted_random_selector: invalid weights"), Ok)?,
                )
            }
            "minecraft:sequence" => Self::Sequence(list(loader)?),
            _ => Self::Overlay(list(loader)?),
        })
    }

    /// Every feature this one may place.
    fn all(&self) -> Vec<&Arc<Nested>> {
        match self {
            Self::Chances(list, last) => list.iter().map(|e| &e.1).chain([last]).collect(),
            Self::Any(list) | Self::Sequence(list) | Self::Overlay(list) => list.iter().collect(),
            Self::Boolean(first, second) => vec![first, second],
            Self::Weighted(list) => list.values().collect(),
        }
    }

    /// The most one placement can cost: all of them, or the dearest.
    pub(super) fn cost(&self) -> u64 {
        let costs = self.all().into_iter().map(|nested| nested.work());
        match self {
            Self::Sequence(_) | Self::Overlay(_) => costs.fold(1, u64::saturating_add),
            _ => costs.max().unwrap_or(0).saturating_add(self.len()),
        }
    }

    fn len(&self) -> u64 {
        self.all().len() as u64
    }

    /// How many features are placed by one another, this one included.
    pub(super) fn depth(&self) -> u32 {
        let depths = self.all().into_iter().map(|nested| nested.depth());
        depths.max().unwrap_or(0) + 1
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        match self {
            Self::Chances(list, last) => {
                let chosen = list
                    .iter()
                    .find(|(chance, _)| random.next_float() < *chance);
                let chosen = chosen.map_or(last, |entry| &entry.1);
                chosen.place(region, random, origin)
            }
            Self::Any(list) => {
                let index = random.next_int_bounded(list.len() as i32) as usize;
                list[index].place(region, random, origin)
            }
            Self::Boolean(first, second) => {
                let chosen = if random.next_bool() { first } else { second };
                chosen.place(region, random, origin)
            }
            Self::Weighted(list) => list.pick(random).place(region, random, origin),
            Self::Sequence(list) => list
                .iter()
                .all(|nested| nested.place(region, random, origin)),
            Self::Overlay(list) => list.iter().fold(false, |placed, nested| {
                nested.place(region, random, origin) | placed
            }),
        }
    }
}
