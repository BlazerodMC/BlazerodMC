//! What a villager remembers of players (`GossipContainer`), kept in its `Gossips` as vanilla
//! writes them: each is worth something to the prices and fades by the day.

use blazerod_nbt::{Compound, Tag};

use crate::mob::Mob;

/// The ticks between two fadings.
const DAY: i64 = 24_000;
/// A gossip worth less is forgotten.
const FORGOTTEN: i32 = 2;

/// `GossipType`: its name, the weight of a point, the most it holds and what a day takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Kind {
    name: &'static str,
    weight: i32,
    max: i32,
    decay: i32,
}

impl Kind {
    const fn new(name: &'static str, weight: i32, max: i32, decay: i32) -> Self {
        Self {
            name,
            weight,
            max,
            decay,
        }
    }

    const MAJOR_NEGATIVE: Self = Self::new("major_negative", -5, 100, 10);
    pub(crate) const MINOR_NEGATIVE: Self = Self::new("minor_negative", -1, 200, 20);
    const MINOR_POSITIVE: Self = Self::new("minor_positive", 1, 25, 1);
    const MAJOR_POSITIVE: Self = Self::new("major_positive", 5, 20, 0);
    pub(crate) const TRADING: Self = Self::new("trading", 1, 25, 2);

    const ALL: [Self; 5] = [
        Self::MAJOR_NEGATIVE,
        Self::MINOR_NEGATIVE,
        Self::MINOR_POSITIVE,
        Self::MAJOR_POSITIVE,
        Self::TRADING,
    ];
}

/// The UUID as NBT holds it.
fn target(uuid: u128) -> [i32; 4] {
    let bytes = uuid.to_be_bytes();
    std::array::from_fn(|at| {
        let word = &bytes[at * 4..at * 4 + 4];
        i32::from_be_bytes([word[0], word[1], word[2], word[3]])
    })
}

/// The target, kind and value of an entry; `None` for one which is not understood.
fn read(entry: &Tag) -> Option<(&[i32], Kind, i32)> {
    let Tag::Compound(entry) = entry else {
        return None;
    };
    let Some(Tag::IntArray(target)) = entry.get("Target") else {
        return None;
    };
    let Some(Tag::String(name)) = entry.get("Type") else {
        return None;
    };
    let name = name.to_string_lossy();
    let kind = Kind::ALL.into_iter().find(|kind| kind.name == name)?;
    let value = entry.get("Value").and_then(Tag::as_int)?;
    Some((target, kind, value))
}

fn entries(mob: &Mob) -> Vec<Tag> {
    match mob.tag("Gossips") {
        Some(Tag::List(entries)) => entries.clone(),
        _ => Vec::new(),
    }
}

impl Mob {
    /// `getReputation`: what the player `uuid` is worth to this villager.
    pub(crate) fn reputation(&self, uuid: u128) -> i32 {
        let Some(Tag::List(all)) = self.tag("Gossips") else {
            return 0;
        };
        let theirs = all.iter().filter_map(read);
        let theirs = theirs.filter(|one| one.0 == target(uuid));
        theirs.fold(0, |sum, (_, kind, value)| {
            sum.saturating_add(value.saturating_mul(kind.weight))
        })
    }

    /// `GossipContainer.add`: `amount` more of `kind` about the player `uuid`, and no more than
    /// the most of the kind: a greater value from a file comes down to it.
    pub(crate) fn remember(&mut self, uuid: u128, kind: Kind, amount: i32) {
        let mut all = entries(self);
        let at = all
            .iter()
            .position(|one| read(one).is_some_and(|one| one.0 == target(uuid) && one.1 == kind));
        let old = at.and_then(|at| read(&all[at])).map_or(0, |one| one.2);
        let value = old.saturating_add(amount).min(kind.max);
        let mut entry = Compound::new();
        entry.insert("Target", Tag::IntArray(target(uuid).to_vec()));
        entry.insert("Type", Tag::String(kind.name.into()));
        entry.insert("Value", Tag::Int(value));
        match at {
            Some(at) if value < FORGOTTEN => drop(all.remove(at)),
            Some(at) => all[at] = Tag::Compound(entry),
            None if value >= FORGOTTEN => all.push(Tag::Compound(entry)),
            None => {}
        }
        self.set_tag("Gossips", Tag::List(all));
    }

    /// `maybeDecayGossip`: once a day of the game time `now`, each gossip fades.
    pub(crate) fn fade_gossip(&mut self, now: i64) {
        let last = match self.tag("LastGossipDecay") {
            Some(Tag::Long(last)) => *last,
            _ => 0,
        };
        if last != 0 && now < last.saturating_add(DAY) {
            return;
        }
        if last != 0 && self.tag("Gossips").is_some() {
            let mut all = entries(self);
            all.retain_mut(|one| {
                let Some((_, kind, value)) = read(one) else {
                    return true;
                };
                let value = value.saturating_sub(kind.decay);
                if let Tag::Compound(entry) = one {
                    entry.insert("Value", Tag::Int(value));
                }
                value >= FORGOTTEN
            });
            self.set_tag("Gossips", Tag::List(all));
        }
        self.set_tag("LastGossipDecay", Tag::Long(now));
    }
}

#[cfg(test)]
mod tests;
