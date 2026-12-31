//! The `data` of `scoreboard.dat` (`ScoreboardSaveData`). What is not served here (teams,
//! other criteria, render types, number formats, display names of scores) is written back as
//! it was read.

use blazerod_nbt::{Compound, Tag};
use blazerod_text::Text;

use super::{Criterion, Objective, SLOTS, Score, Scoreboard};
use crate::game::Game;

fn string(compound: &Compound, key: &str) -> Option<String> {
    match compound.get(key)? {
        Tag::String(value) => Some(value.to_string_lossy()),
        _ => None,
    }
}

/// The compounds of the list `key`, none if it is absent.
fn compounds<'a>(data: &'a Compound, key: &str) -> Option<Vec<&'a Compound>> {
    let Some(tag) = data.get(key) else {
        return Some(Vec::new());
    };
    let Tag::List(all) = tag else { return None };
    let one = |tag: &'a Tag| match tag {
        Tag::Compound(one) => Some(one),
        _ => None,
    };
    all.iter().map(one).collect()
}

/// `compound` without the entries `keys`: the fields which have their default are left out.
pub(super) fn without(compound: &Compound, keys: &[&str]) -> Compound {
    let mut kept = Compound::new();
    for (key, value) in compound.iter() {
        if !keys.iter().any(|&out| key.as_bytes() == out.as_bytes()) {
            kept.insert(key.clone(), value.clone());
        }
    }
    kept
}

/// A new objective as vanilla writes it (`Objective.Packed`).
pub(super) fn packed(name: &str, criterion: &Criterion, display: &Text) -> Compound {
    let mut saved = Compound::new();
    saved.insert("Name", Tag::String(name.into()));
    if *criterion != Criterion::Dummy {
        saved.insert("CriteriaName", Tag::String(criterion.name().into()));
    }
    saved.insert("DisplayName", display.to_nbt());
    saved
}

fn read_objective(saved: &Compound) -> Option<Objective> {
    let name = string(saved, "Name")?;
    let criterion = match saved.get("CriteriaName") {
        None => Criterion::Dummy,
        Some(_) => Criterion::named(&string(saved, "CriteriaName")?),
    };
    // What is not read of the title is shown without, and written back.
    let display = Text::from_nbt(saved.get("DisplayName")?).0?;
    let hearts = string(saved, "RenderType").is_some_and(|render| render == "hearts");
    Some(Objective {
        name,
        display,
        criterion,
        hearts,
        saved: saved.clone(),
    })
}

/// The scoreboard of `data`; `None` if something in it is wrong. Vanilla would keep what is
/// right of such a file; here it is refused whole, and so kept aside.
fn read(data: &Compound) -> Option<Scoreboard> {
    let mut read = Scoreboard::default();
    for saved in compounds(data, "Objectives")? {
        let objective = read_objective(saved)?;
        if read.get(&objective.name).is_some() {
            return None;
        }
        read.objectives.push(objective);
    }
    read.recount_watched();
    for saved in compounds(data, "PlayerScores")? {
        let holder = string(saved, "Name")?;
        let objective = string(saved, "Objective")?;
        let value = match saved.get("Score") {
            None => 0,
            Some(tag) => tag.as_int()?,
        };
        let locked = match saved.get("Locked") {
            None => false,
            Some(tag) => tag.as_int()? != 0,
        };
        // Vanilla drops the score of an objective which is not there.
        if read.get(&objective).is_some() {
            let score = Score {
                value,
                locked,
                saved: saved.clone(),
            };
            let scores = read.scores.entry(holder).or_default();
            scores.insert(objective, score);
        }
    }
    match data.get("DisplaySlots") {
        None => {}
        Some(Tag::Compound(slots)) => {
            for (slot, objective) in slots.iter() {
                let slot = slot.to_string_lossy();
                let slot = SLOTS.iter().position(|&name| name == slot)?;
                let Tag::String(objective) = objective else {
                    return None;
                };
                let objective = objective.to_string_lossy();
                let shown = read.get(&objective).is_some().then_some(objective);
                *read.slots.get_mut(slot)? = shown;
            }
        }
        Some(_) => return None,
    }
    read.kept = without(data, &["Objectives", "PlayerScores", "DisplaySlots"]);
    Some(read)
}

impl Scoreboard {
    fn write(&self) -> Compound {
        let mut data = self.kept.clone();
        let objectives = self.objectives.iter();
        let objectives = objectives.map(|one| Tag::Compound(one.saved.clone()));
        data.insert("Objectives", Tag::List(objectives.collect()));
        let mut all = Vec::new();
        for (holder, scores) in &self.scores {
            for (objective, score) in scores {
                let mut saved = without(&score.saved, &["Score", "Locked"]);
                saved.insert("Name", Tag::String(holder.as_str().into()));
                saved.insert("Objective", Tag::String(objective.as_str().into()));
                if score.value != 0 {
                    saved.insert("Score", Tag::Int(score.value));
                }
                if score.locked {
                    saved.insert("Locked", Tag::Byte(1));
                }
                all.push(Tag::Compound(saved));
            }
        }
        data.insert("PlayerScores", Tag::List(all));
        let mut slots = Compound::new();
        for (slot, shown) in SLOTS.iter().zip(&self.slots) {
            if let Some(shown) = shown {
                slots.insert(*slot, Tag::String(shown.as_str().into()));
            }
        }
        data.insert("DisplaySlots", Tag::Compound(slots));
        data
    }
}

impl Game {
    /// The scoreboard of the world; `false`, and nothing taken, if vanilla would not read it.
    pub fn load_scoreboard(&mut self, data: &Tag) -> bool {
        let Tag::Compound(data) = data else {
            return false;
        };
        match read(data) {
            Some(read) => {
                self.scoreboard = read;
                true
            }
            None => false,
        }
    }

    /// The `data` of `scoreboard.dat`, if the scoreboard changed since it was last taken.
    pub fn take_scoreboard(&mut self) -> Option<Tag> {
        std::mem::take(&mut self.scoreboard.changed).then(|| Tag::Compound(self.scoreboard.write()))
    }
}

#[cfg(test)]
mod tests;
