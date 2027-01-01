//! What `data remove` does at the end of a path (`NbtPath.remove`), and `CompoundTag.merge`.

use blazerod_nbt::{Compound, Tag};

use super::{NbtPath, Step, fits};
use crate::block_data::without;

/// What a step leads to in a tag which it may change.
fn follow_mut<'a>(step: &Step, tag: &'a mut Tag, into: &mut Vec<&'a mut Tag>) {
    match (step, tag) {
        (Step::Key(name), Tag::Compound(compound)) => into.extend(compound.get_mut(name)),
        (Step::MatchingKey(name, pattern), Tag::Compound(compound)) => {
            let found = compound.get_mut(name);
            into.extend(found.filter(|found| fits(pattern, found)));
        }
        (Step::MatchingRoot(pattern), tag) => {
            if fits(pattern, tag) {
                into.push(tag);
            }
        }
        (Step::MatchingElements(pattern), Tag::List(list)) => {
            into.extend(list.iter_mut().filter(|found| fits(pattern, found)));
        }
        (Step::Elements, Tag::List(list)) => into.extend(list.iter_mut()),
        (Step::Element(index), Tag::List(list)) => {
            let at = place(*index, list.len());
            into.extend(at.and_then(|at| list.get_mut(at)));
        }
        // The numbers of an array have nothing under them.
        _ => {}
    }
}

/// The place `index` names in `length` elements, counted from the end below zero.
fn place(index: i32, length: usize) -> Option<usize> {
    let at = match usize::try_from(index) {
        Ok(at) => at,
        Err(_) => length.checked_sub(index.unsigned_abs() as usize)?,
    };
    (at < length).then_some(at)
}

impl NbtPath {
    /// `remove`; how much was removed. What is not there is no error.
    pub(crate) fn remove(&self, root: &mut Tag) -> usize {
        let Some(((last, _), before)) = self.steps.split_last() else {
            return 0;
        };
        let mut found = vec![root];
        for (step, _) in before {
            let mut under = Vec::new();
            for tag in found {
                follow_mut(step, tag, &mut under);
            }
            found = under;
        }
        found.into_iter().map(|tag| remove(last, tag)).sum()
    }
}

fn length(tag: &Tag) -> Option<usize> {
    super::length(tag)
}

fn remove(step: &Step, parent: &mut Tag) -> usize {
    match (step, parent) {
        (Step::Key(name), Tag::Compound(compound)) => {
            let found = compound.get(name).is_some();
            if found {
                *compound = without(compound, &[name]);
            }
            usize::from(found)
        }
        (Step::MatchingKey(name, pattern), Tag::Compound(compound)) => {
            let found = compound.get(name).is_some_and(|found| fits(pattern, found));
            if found {
                *compound = without(compound, &[name]);
            }
            usize::from(found)
        }
        (Step::MatchingElements(pattern), Tag::List(list)) => {
            let before = list.len();
            list.retain(|found| !fits(pattern, found));
            before - list.len()
        }
        (Step::Elements, target) => {
            let length = length(target).unwrap_or(0);
            match target {
                Tag::List(list) => list.clear(),
                Tag::ByteArray(array) => array.clear(),
                Tag::IntArray(array) => array.clear(),
                Tag::LongArray(array) => array.clear(),
                _ => {}
            }
            length
        }
        (Step::Element(index), target) => {
            let at = length(target).and_then(|length| place(*index, length));
            let Some(at) = at else {
                return 0;
            };
            match target {
                Tag::List(list) => drop(list.remove(at)),
                Tag::ByteArray(array) => drop(array.remove(at)),
                Tag::IntArray(array) => drop(array.remove(at)),
                Tag::LongArray(array) => drop(array.remove(at)),
                _ => return 0,
            }
            1
        }
        _ => 0,
    }
}

/// `CompoundTag.merge`: compounds merge, anything else is replaced.
pub(crate) fn merge(into: &mut Compound, from: &Compound) {
    for (key, value) in from.iter() {
        // A key which is no string of ours is replaced.
        let existing = into.get_mut(&key.to_string_lossy());
        match (existing, value) {
            (Some(Tag::Compound(into)), Tag::Compound(from)) => merge(into, from),
            _ => {
                into.insert(key.clone(), value.clone());
            }
        }
    }
}
