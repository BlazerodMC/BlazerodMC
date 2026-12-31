//! The pool aliases of a jigsaw structure (`PoolAliasBinding`): names in its templates
//! which stand for a pool drawn once for each start.

use serde_json::Value;

use super::{integer, invalid, qualified};
use crate::{
    density::LoadError,
    random::{LegacyRandom, RandomSource},
};

/// The most bindings of a structure, those inside its groups counted.
const MAX_BINDINGS: usize = 256;

/// A choice and how much it weighs.
type Weighted<T> = Vec<(T, i32)>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Binding {
    Direct {
        alias: String,
        target: String,
    },
    Random {
        alias: String,
        targets: Weighted<String>,
    },
    /// One of the lists is drawn, then each of its bindings in turn.
    Group(Weighted<Vec<Binding>>),
}

/// `pool_aliases`, none being an empty list.
pub(super) fn read(json: Option<&Value>) -> Result<Vec<Binding>, LoadError> {
    let Some(json) = json else {
        return Ok(Vec::new());
    };
    bindings(json, &mut 0)
}

fn bindings(json: &Value, read: &mut usize) -> Result<Vec<Binding>, LoadError> {
    let Some(list) = json.as_array() else {
        return invalid("pool aliases are not a list");
    };
    *read += list.len();
    if *read > MAX_BINDINGS {
        return invalid(format!("more than {MAX_BINDINGS} pool aliases"));
    }
    list.iter().map(|one| binding(one, read)).collect()
}

fn binding(json: &Value, read: &mut usize) -> Result<Binding, LoadError> {
    let name = |key: &str| match json[key].as_str() {
        Some(name) => Ok(qualified(name)),
        None => invalid(format!("a pool alias without {key}")),
    };
    Ok(match json["type"].as_str().map(qualified).as_deref() {
        Some("minecraft:direct") => Binding::Direct {
            alias: name("alias")?,
            target: name("target")?,
        },
        Some("minecraft:random") => Binding::Random {
            alias: name("alias")?,
            targets: weighted(&json["targets"], |data| match data.as_str() {
                Some(target) => Ok(qualified(target)),
                None => invalid(format!("{data} is not a pool")),
            })?,
        },
        Some("minecraft:random_group") => {
            Binding::Group(weighted(&json["groups"], |data| bindings(data, read))?)
        }
        _ => return invalid(format!("unknown pool alias {}", json["type"])),
    })
}

/// A weighted list, of which something can be drawn (`WeightedList.nonEmptyCodec`).
fn weighted<T>(
    json: &Value,
    mut data: impl FnMut(&Value) -> Result<T, LoadError>,
) -> Result<Weighted<T>, LoadError> {
    let Some(list) = json.as_array().filter(|list| list.len() <= MAX_BINDINGS) else {
        return invalid(format!(
            "a choice of pool aliases is a list of at most {MAX_BINDINGS}"
        ));
    };
    let mut total = 0_i32;
    let entries = list.iter().map(|entry| {
        let weight = integer(&entry["weight"], 0, i32::MAX)?;
        let Some(sum) = total.checked_add(weight) else {
            return invalid("the weights pass the largest integer");
        };
        total = sum;
        Ok((data(&entry["data"])?, weight))
    });
    let entries = entries.collect::<Result<Weighted<T>, LoadError>>()?;
    if total == 0 {
        return invalid("a choice of pool aliases with nothing to draw");
    }
    Ok(entries)
}

/// `WeightedList.getRandomOrThrow`.
fn drawn<'a, T>(list: &'a Weighted<T>, random: &mut impl RandomSource) -> Option<&'a T> {
    let total = list.iter().map(|one| one.1).sum();
    let mut selection = random.next_int_bounded(total);
    list.iter()
        .find(|one| {
            selection -= one.1;
            selection < 0
        })
        .map(|one| &one.0)
}

/// Each pool which an alias may stand for.
pub(super) fn targets<'a>(bindings: &'a [Binding], out: &mut Vec<&'a str>) {
    for binding in bindings {
        match binding {
            Binding::Direct { target, .. } => out.push(target),
            Binding::Random { targets, .. } => out.extend(targets.iter().map(|t| t.0.as_str())),
            Binding::Group(groups) => groups.iter().for_each(|group| targets(&group.0, out)),
        }
    }
}

/// `PoolAliasLookup.create`: each alias and its pool, for the start at `position` of a
/// world of `seed`.
#[must_use]
pub fn resolve(bindings: &[Binding], seed: i64, position: [i32; 3]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if !bindings.is_empty() {
        let [x, y, z] = position;
        let mut random = LegacyRandom::new(seed).fork_positional().at(x, y, z);
        each(bindings, &mut random, &mut out);
    }
    out
}

fn each(bindings: &[Binding], random: &mut impl RandomSource, out: &mut Vec<(String, String)>) {
    for binding in bindings {
        match binding {
            Binding::Direct { alias, target } => out.push((alias.clone(), target.clone())),
            Binding::Random { alias, targets } => {
                if let Some(target) = drawn(targets, random) {
                    out.push((alias.clone(), target.clone()));
                }
            }
            Binding::Group(groups) => {
                if let Some(group) = drawn(groups, random) {
                    each(group, random, out);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
