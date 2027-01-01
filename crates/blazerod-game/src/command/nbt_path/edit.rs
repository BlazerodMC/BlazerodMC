//! What `data modify` and `data remove` do at the end of a path (`NbtPath.set`, `insert` and
//! `remove`).

use std::borrow::Cow;

use blazerod_nbt::{Compound, Tag};

use super::{NbtPath, Step, fits};
use crate::MAX_KEPT_DEPTH;
use crate::block_data::without;

/// Why a path could not change anything.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// Nothing under the path up to here.
    NothingFound(String),
    ExpectedList(Tag),
    InvalidIndex(i64),
    TooDeep,
}

/// What a step leads to in a tag which it may change, `create` making what is missing:
/// `child` is what the next step wants to find.
fn follow_mut<'a>(
    step: &Step,
    tag: &'a mut Tag,
    child: Option<fn() -> Tag>,
    into: &mut Vec<&'a mut Tag>,
) {
    match (step, tag) {
        (Step::Key(name), Tag::Compound(compound)) => {
            if let (None, Some(child)) = (compound.get(name), child) {
                compound.insert(name.as_str(), child());
            }
            into.extend(compound.get_mut(name));
        }
        (Step::MatchingKey(name, pattern), Tag::Compound(compound)) => {
            if compound.get(name).is_none() && child.is_some() {
                compound.insert(name.as_str(), Tag::Compound(pattern.clone()));
            }
            let found = compound.get_mut(name);
            into.extend(found.filter(|found| fits(pattern, found)));
        }
        (Step::MatchingRoot(pattern), tag) => {
            if fits(pattern, tag) {
                into.push(tag);
            }
        }
        (Step::MatchingElements(pattern), Tag::List(list)) => {
            if child.is_some() && !list.iter().any(|found| fits(pattern, found)) {
                list.push(Tag::Compound(pattern.clone()));
            }
            into.extend(list.iter_mut().filter(|found| fits(pattern, found)));
        }
        (Step::Elements, Tag::List(list)) => {
            if let (true, Some(child)) = (list.is_empty(), child) {
                list.push(child());
            }
            into.extend(list.iter_mut());
        }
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

fn preferred(step: &Step) -> fn() -> Tag {
    match step {
        Step::Elements | Step::Element(_) | Step::MatchingElements(_) => || Tag::List(Vec::new()),
        _ => || Tag::Compound(Compound::new()),
    }
}

impl NbtPath {
    /// What the steps before the last lead to, with what is missing made if `create`.
    fn parents<'a>(&self, root: &'a mut Tag, create: bool) -> Result<Vec<&'a mut Tag>, Refused> {
        // Deeper than what is kept, and each step is a level.
        if self.steps.len() > MAX_KEPT_DEPTH {
            return Err(Refused::TooDeep);
        }
        let mut found = vec![root];
        for (at, (step, end)) in self.steps.iter().enumerate() {
            let end = match step {
                Step::Elements => self.last_elements(),
                _ => *end,
            };
            let Some((next, _)) = self.steps.get(at + 1) else {
                break;
            };
            let child = create.then(|| preferred(next));
            let mut under = Vec::new();
            for tag in found {
                follow_mut(step, tag, child, &mut under);
            }
            if under.is_empty() && create {
                let so_far = String::from_utf16_lossy(&self.written[..end]);
                return Err(Refused::NothingFound(so_far));
            }
            found = under;
        }
        Ok(found)
    }

    /// `getOrCreate`: what the whole path leads to, `new` put where nothing is.
    pub(crate) fn get_or_create<'a>(
        &self,
        root: &'a mut Tag,
        new: fn() -> Tag,
    ) -> Result<Vec<&'a mut Tag>, Refused> {
        let parents = self.parents(root, true)?;
        let mut found = Vec::new();
        if let Some((last, _)) = self.steps.last() {
            for tag in parents {
                follow_mut(last, tag, Some(new), &mut found);
            }
        }
        Ok(found)
    }

    /// The number of an array which the path leads to first: nothing there can be changed
    /// as a tag, but vanilla names it.
    pub(crate) fn array_element(&self, root: &Tag) -> Option<Tag> {
        match self.get(root).ok()?.into_iter().next()? {
            Cow::Owned(element) => Some(element),
            Cow::Borrowed(_) => None,
        }
    }

    /// `set`: `value` at the end of the path; how many places changed.
    pub(crate) fn set(&self, root: &mut Tag, value: &Tag) -> Result<usize, Refused> {
        let parents = self.parents(root, true)?;
        let Some((last, _)) = self.steps.last() else {
            return Ok(0);
        };
        Ok(parents.into_iter().map(|tag| set(last, tag, value)).sum())
    }

    /// `remove`; how much was removed. What is not there is no error.
    pub(crate) fn remove(&self, root: &mut Tag) -> Result<usize, Refused> {
        let parents = self.parents(root, false)?;
        let Some((last, _)) = self.steps.last() else {
            return Ok(0);
        };
        Ok(parents.into_iter().map(|tag| remove(last, tag)).sum())
    }

    /// `insert`: `values` in each list the path leads to, from `index`, which counts from the
    /// end below zero (-1 appends); how many lists changed.
    pub(crate) fn insert(
        &self,
        root: &mut Tag,
        index: i32,
        values: &[Tag],
    ) -> Result<usize, Refused> {
        let mut changed = 0;
        if self
            .get_or_create(root, || Tag::List(Vec::new()))?
            .is_empty()
            && let Some(element) = self.array_element(root)
        {
            return Err(Refused::ExpectedList(element));
        }
        for target in self.get_or_create(root, || Tag::List(Vec::new()))? {
            let Some(length) = length(target) else {
                return Err(Refused::ExpectedList(target.clone()));
            };
            let start = i64::from(index);
            let mut at = if start < 0 {
                length as i64 + start + 1
            } else {
                start
            };
            let mut any = false;
            for value in values {
                let place = usize::try_from(at).ok();
                let place = place.filter(|&place| Some(place) <= self::length(target));
                let Some(place) = place else {
                    return Err(Refused::InvalidIndex(at));
                };
                if put(target, place, value) {
                    at += 1;
                    any = true;
                }
            }
            changed += usize::from(any);
        }
        Ok(changed)
    }
}

fn length(tag: &Tag) -> Option<usize> {
    super::length(tag)
}

/// `NumericTag`, as each kind of array takes it (`byteValue`, `intValue`, `longValue`): a
/// whole number wraps, one with a fraction is rounded down and stops at the ends.
fn number(value: &Tag) -> Option<(i8, i32, i64)> {
    let whole = |v: i64| (v as i8, v as i32, v);
    // A cast of Rust stops at the ends.
    let real = |v: f64| (v.floor() as i8, v.floor() as i32, v.floor() as i64);
    match *value {
        Tag::Byte(v) => Some(whole(v.into())),
        Tag::Short(v) => Some(whole(v.into())),
        Tag::Int(v) => Some(whole(v.into())),
        Tag::Long(v) => Some(whole(v)),
        Tag::Float(v) => Some(real(v.into())),
        Tag::Double(v) => Some(real(v)),
        _ => None,
    }
}

/// `CollectionTag.addTag`: false for what an array does not take.
fn put(target: &mut Tag, at: usize, value: &Tag) -> bool {
    match (target, number(value)) {
        (Tag::List(list), _) => list.insert(at, value.clone()),
        (Tag::ByteArray(array), Some((byte, _, _))) => array.insert(at, byte),
        (Tag::IntArray(array), Some((_, int, _))) => array.insert(at, int),
        (Tag::LongArray(array), Some((_, _, long))) => array.insert(at, long),
        _ => return false,
    }
    true
}

/// Whether the element at `at` is now `value` and was not: `false` for what an array does not
/// take.
fn replace(target: &mut Tag, at: usize, value: &Tag) -> bool {
    fn write<T: PartialEq>(slot: Option<&mut T>, new: Option<T>) -> bool {
        match (slot, new) {
            (Some(slot), Some(new)) if *slot != new => {
                *slot = new;
                true
            }
            _ => false,
        }
    }
    let number = number(value);
    match target {
        Tag::List(list) => write(list.get_mut(at), Some(value.clone())),
        Tag::ByteArray(array) => write(array.get_mut(at), number.map(|n| n.0)),
        Tag::IntArray(array) => write(array.get_mut(at), number.map(|n| n.1)),
        Tag::LongArray(array) => write(array.get_mut(at), number.map(|n| n.2)),
        _ => false,
    }
}

fn set(step: &Step, parent: &mut Tag, value: &Tag) -> usize {
    match (step, parent) {
        (Step::Key(name), Tag::Compound(compound)) => {
            let before = compound.insert(name.as_str(), value.clone());
            usize::from(before.as_ref() != Some(value))
        }
        (Step::MatchingKey(name, pattern), Tag::Compound(compound)) => {
            let found = compound.get(name);
            let replaced = found.is_some_and(|found| fits(pattern, found) && found != value);
            if replaced {
                compound.insert(name.as_str(), value.clone());
            }
            usize::from(replaced)
        }
        (Step::MatchingElements(pattern), Tag::List(list)) => {
            if list.is_empty() {
                list.push(value.clone());
                return 1;
            }
            let mut changed = 0;
            for found in list.iter_mut() {
                if fits(pattern, found) && found != value {
                    *found = value.clone();
                    changed += 1;
                }
            }
            changed
        }
        (Step::Elements, target) => {
            let Some(length) = length(target) else {
                return 0;
            };
            if length == 0 {
                return usize::from(put(target, 0, value));
            }
            let changed = (0..length)
                .filter(|&at| {
                    let element = super::element(target, at);
                    element.is_some_and(|element| *element != *value)
                })
                .count();
            if changed > 0 {
                // All or none: an array takes numbers only.
                let number = number(value).is_some();
                if number || matches!(target, Tag::List(_)) {
                    for at in 0..length {
                        replace(target, at, value);
                    }
                } else {
                    return 0;
                }
            }
            changed
        }
        (Step::Element(index), target) => {
            let at = length(target).and_then(|length| place(*index, length));
            usize::from(at.is_some_and(|at| replace(target, at, value)))
        }
        _ => 0,
    }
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
