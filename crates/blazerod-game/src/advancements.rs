//! The advancements of a player (`PlayerAdvancements`), of `players/advancements/<uuid>.json`.
//! Only those of recipes are earned yet; what else the file holds is shown and kept as it was.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use blazerod_data::recipes::advancement;
use blazerod_world::save::DATA_VERSION;
use serde_json::{Map, Value, json};

use self::tree::Node;

pub(crate) mod layout;
pub(crate) mod tree;
pub(crate) mod trigger;

/// The criterion which every recipe advancement has: that its recipe is known.
const CRITERION: &str = "has_the_recipe";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Advancements {
    /// The file as it was read, shared so that a copy of this does not copy it.
    file: Arc<Map<String, Value>>,
    /// Those earned since, by their recipe, with when.
    earned: BTreeMap<u16, SystemTime>,
    /// The others which have changed since: each criterion met with when, and whether that
    /// makes it done.
    changed: BTreeMap<String, (BTreeMap<String, SystemTime>, bool)>,
    /// The file could not be read: it is left as it is.
    unreadable: bool,
}

impl Advancements {
    #[must_use]
    pub fn read(text: &str, player: u128) -> Self {
        match serde_json::from_str(text) {
            Ok(file) => Self {
                file: Arc::new(file),
                ..Self::default()
            },
            Err(error) => {
                log::error!("Failed to read the advancements of player {player:032x}: {error}");
                Self::unreadable()
            }
        }
    }

    /// Those of a player whose file cannot be read: nothing is written over it.
    #[must_use]
    pub fn unreadable() -> Self {
        Self {
            unreadable: true,
            ..Self::default()
        }
    }

    /// The file to write, `date` writing when each was earned; `None` if nothing was earned or the file is to be left.
    #[must_use]
    pub fn write(&self, date: impl Fn(SystemTime) -> String) -> Option<String> {
        if self.earned.is_empty() && self.changed.is_empty() || self.unreadable {
            return None;
        }
        let mut file = Map::clone(&self.file);
        for (&recipe, &when) in &self.earned {
            let Some(name) = advancement(recipe) else {
                continue;
            };
            let entry = json!({"criteria": {CRITERION: date(when)}, "done": true});
            file.insert(name.to_owned(), entry);
        }
        for (name, (criteria, done)) in &self.changed {
            if criteria.is_empty() {
                file.remove(name);
                continue;
            }
            let criteria: Map<String, Value> = criteria
                .iter()
                .map(|(criterion, &when)| (criterion.clone(), date(when).into()))
                .collect();
            let entry = json!({"criteria": criteria, "done": done});
            file.insert(name.clone(), entry);
        }
        let version = file.entry("DataVersion".to_owned());
        version.or_insert_with(|| DATA_VERSION.into());
        serde_json::to_string_pretty(&file).ok()
    }

    /// Whether the advancement of `recipe` is done: one criterion is enough for each.
    pub(crate) fn has(&self, recipe: u16) -> bool {
        let written = || {
            let entry = self.file.get(advancement(recipe)?)?;
            entry.get("criteria")?.as_object()
        };
        self.earned.contains_key(&recipe) || written().is_some_and(|met| !met.is_empty())
    }

    /// When the file says the criterion of the advancement `name` was met, in milliseconds
    /// since 1970.
    pub(crate) fn met(&self, name: &str, criterion: &str) -> Option<i64> {
        if let Some((criteria, _)) = self.changed.get(name) {
            let since = criteria
                .get(criterion)?
                .duration_since(SystemTime::UNIX_EPOCH);
            return i64::try_from(since.ok()?.as_millis()).ok();
        }
        let criteria = self.file.get(name)?.get("criteria")?;
        millis(criteria.get(criterion)?.as_str()?)
    }

    /// `award` and `revoke` of one criterion of `node`, at `now`: whether it changed anything.
    pub(crate) fn set(&mut self, node: &Node, criterion: &str, met: bool, now: SystemTime) -> bool {
        if self.met(&node.id, criterion).is_some() == met {
            return false;
        }
        let mut criteria = match self.changed.remove(&node.id) {
            Some((criteria, _)) => criteria,
            None => self.written(&node.id),
        };
        if met {
            criteria.insert(criterion.to_owned(), now);
        } else {
            criteria.remove(criterion);
        }
        let done = node.done(|one| criteria.contains_key(one));
        self.changed.insert(node.id.clone(), (criteria, done));
        true
    }

    /// The criteria of the entry of the file, with their dates.
    fn written(&self, name: &str) -> BTreeMap<String, SystemTime> {
        let entry = self.file.get(name).and_then(|entry| entry.get("criteria"));
        let criteria = entry.and_then(Value::as_object).into_iter().flatten();
        criteria
            .filter_map(|(criterion, date)| {
                let millis = u64::try_from(millis(date.as_str()?)?).ok()?;
                let when = SystemTime::UNIX_EPOCH + Duration::from_millis(millis);
                Some((criterion.clone(), when))
            })
            .collect()
    }

    pub(crate) fn earn(&mut self, recipe: u16) {
        if advancement(recipe).is_some() {
            self.earned.insert(recipe, SystemTime::now());
        }
    }
}

/// A date as the file writes it, `2026-01-31 23:59:59 +0100`.
fn millis(date: &str) -> Option<i64> {
    let mut parts = date.split(' ');
    let (day, time, zone) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let numbers = |text: &str, by, most: [i64; 3]| -> Option<[i64; 3]> {
        let mut read = text.split(by).map(|part| part.parse::<i64>().ok());
        let found = [read.next()??, read.next()??, read.next()??];
        let fits = found
            .iter()
            .zip(most)
            .all(|(&n, most)| (0..=most).contains(&n));
        (fits && read.next().is_none()).then_some(found)
    };
    let [year, month, day] = numbers(day, '-', [9999, 12, 31])?;
    let [hour, minute, second] = numbers(time, ':', [23, 59, 60])?;
    if month == 0 || day == 0 {
        return None;
    }
    let sign = match zone.get(..1)? {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let zone: i64 = zone
        .get(1..)
        .filter(|digits| digits.len() == 4)?
        .parse()
        .ok()?;
    let offset = sign * (zone / 100 * 3600 + zone % 100 * 60);
    // The days since 1970, counting years from March so that leap days come last.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    Some((days * 86_400 + hour * 3600 + minute * 60 + second - offset) * 1000)
}

#[cfg(test)]
mod tests;
