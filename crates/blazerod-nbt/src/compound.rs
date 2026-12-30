//! Compound: entries in insertion order, indexed when there are many.

use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, OnceLock};

use crate::{JavaString, Tag, mutf8};

/// Beyond this, the keys are indexed.
const LINEAR_LIMIT: usize = 32;

type Entry = (JavaString, Tag);

/// NBT compound, in insertion order. As in vanilla, equality ignores this order.
///
/// Vanilla uses a `HashMap`: its write order is not reproduced.
#[derive(Clone)]
pub struct Compound(Repr);

#[derive(Clone)]
enum Repr {
    Small(Vec<Entry>),
    Large(Box<Indexed>),
    /// Entries which copies hold in common ([`Compound::share`]): never itself `Shared`.
    Shared(Arc<Shared>),
}

#[derive(Clone)]
struct Shared {
    repr: Repr,
    memo: OnceLock<[u64; 3]>,
}

/// Open-addressing table of positions: the keys are not copied, and random hashing resists keys
/// chosen by an attacker.
#[derive(Clone)]
struct Indexed {
    entries: Vec<Entry>,
    hasher: RandomState,
    /// Position + 1, or 0 if free. At most half full.
    slots: Vec<u32>,
}

impl Indexed {
    fn new(entries: Vec<Entry>) -> Self {
        let mut indexed = Self {
            entries,
            hasher: RandomState::new(),
            slots: Vec::new(),
        };
        indexed.rebuild();
        indexed
    }

    fn rebuild(&mut self) {
        self.slots = vec![0; (self.entries.len() * 4).next_power_of_two()];
        (0..self.entries.len()).for_each(|position| self.place(position));
    }

    /// Slots to try for a key, from its hash.
    fn probe(&self, key: &[u8]) -> impl Iterator<Item = usize> + use<> {
        let mask = self.slots.len() - 1;
        let start = self.hasher.hash_one(key) as usize;
        (0..=mask).map(move |step| start.wrapping_add(step) & mask)
    }

    fn place(&mut self, position: usize) {
        let mut probe = self.probe(self.entries[position].0.as_bytes());
        if let Some(free) = probe.find(|&slot| self.slots[slot] == 0) {
            self.slots[free] = position as u32 + 1;
        }
    }

    fn find(&self, key: &[u8]) -> Option<usize> {
        self.probe(key)
            .map_while(|slot| (self.slots[slot] as usize).checked_sub(1))
            .find(|&position| self.entries[position].0.as_bytes() == key)
    }
}

impl Compound {
    pub fn new() -> Self {
        Self::default()
    }

    /// From now on a copy takes the same time whatever it holds: it has the entries in common
    /// with this one, until one of the two is changed, which then copies them.
    pub fn share(&mut self) {
        if !matches!(self.0, Repr::Shared(_)) {
            let repr = std::mem::replace(&mut self.0, Repr::Small(Vec::new()));
            let memo = OnceLock::new();
            self.0 = Repr::Shared(Arc::new(Shared { repr, memo }));
        }
    }

    /// Whether a copy of this one would have its entries in common with it.
    pub fn is_shared(&self) -> bool {
        matches!(self.0, Repr::Shared(_))
    }

    /// Whether the two have the same entries in common, and so are equal.
    pub fn shares_with(&self, other: &Self) -> bool {
        matches!((&self.0, &other.0), (Repr::Shared(a), Repr::Shared(b)) if Arc::ptr_eq(a, b))
    }

    /// What `compute` makes of the entries, worked out once for all the copies which have them
    /// in common, and at each call for a compound which is not shared. One user only: a second
    /// one would be given what the first computed.
    pub fn memo(&self, compute: impl FnOnce(&Self) -> [u64; 3]) -> [u64; 3] {
        match &self.0 {
            Repr::Shared(shared) => *shared.memo.get_or_init(|| compute(self)),
            _ => compute(self),
        }
    }

    fn repr(&self) -> &Repr {
        match &self.0 {
            Repr::Shared(shared) => &shared.repr,
            repr => repr,
        }
    }

    /// The entries to change: its own from now on.
    fn repr_mut(&mut self) -> &mut Repr {
        if let Repr::Shared(shared) = &mut self.0 {
            let shared = std::mem::replace(shared, Arc::clone(shared));
            self.0 = Arc::unwrap_or_clone(shared).repr;
        }
        &mut self.0
    }

    fn entries(&self) -> &[Entry] {
        match self.repr() {
            Repr::Small(entries) => entries,
            Repr::Large(indexed) => &indexed.entries,
            Repr::Shared(_) => unreachable!("never nested"),
        }
    }

    fn find(&self, key: &[u8]) -> Option<usize> {
        match self.repr() {
            Repr::Small(entries) => entries.iter().position(|(k, _)| k.as_bytes() == key),
            Repr::Large(indexed) => indexed.find(key),
            Repr::Shared(_) => unreachable!("never nested"),
        }
    }

    /// The value at `key`, to change where it is.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Tag> {
        let position = self.find(&mutf8::canonical(key))?;
        self.entries_mut().get_mut(position).map(|(_, tag)| tag)
    }

    /// The values, to change where they are.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Tag> {
        self.entries_mut().iter_mut().map(|(_, tag)| tag)
    }

    fn entries_mut(&mut self) -> &mut [Entry] {
        match self.repr_mut() {
            Repr::Small(entries) => entries,
            Repr::Large(indexed) => &mut indexed.entries,
            Repr::Shared(_) => unreachable!("never nested"),
        }
    }

    pub fn get(&self, key: &str) -> Option<&Tag> {
        let position = self.find(&mutf8::canonical(key))?;
        Some(&self.entries()[position].1)
    }

    /// Adds an entry, or replaces the value without moving the key and returns the old one.
    pub fn insert(&mut self, key: impl Into<JavaString>, tag: Tag) -> Option<Tag> {
        let key = key.into();
        if let Some(position) = self.find(key.as_bytes()) {
            return Some(std::mem::replace(&mut self.entries_mut()[position].1, tag));
        }
        match self.repr_mut() {
            Repr::Small(entries) => {
                entries.push((key, tag));
                if entries.len() > LINEAR_LIMIT {
                    let entries = std::mem::take(entries);
                    self.0 = Repr::Large(Box::new(Indexed::new(entries)));
                }
            }
            Repr::Large(indexed) => {
                indexed.entries.push((key, tag));
                if indexed.entries.len() * 2 > indexed.slots.len() {
                    indexed.rebuild();
                } else {
                    indexed.place(indexed.entries.len() - 1);
                }
            }
            Repr::Shared(_) => unreachable!("never nested"),
        }
        None
    }

    /// Like [`Self::get`], the key as is: a lone surrogate cannot be written as a `str`.
    pub fn get_java(&self, key: &JavaString) -> Option<&Tag> {
        let position = self.find(key.as_bytes())?;
        Some(&self.entries()[position].1)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&JavaString, &Tag)> {
        self.entries().iter().map(|(name, tag)| (name, tag))
    }

    pub fn len(&self) -> usize {
        self.entries().len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries().is_empty()
    }

    pub(crate) fn shrink_to_fit(&mut self) {
        match &mut self.0 {
            Repr::Small(entries) => entries.shrink_to_fit(),
            Repr::Large(indexed) => indexed.entries.shrink_to_fit(),
            // Shared as it was read.
            Repr::Shared(_) => {}
        }
    }

    /// Compound `{"": value}`, the wrapper of heterogeneous lists.
    pub(crate) fn is_wrapper(&self) -> bool {
        matches!(self.entries(), [(key, _)] if key.is_empty())
    }

    /// `ListTag.tryUnwrap`: `{"": value}` becomes `value`.
    pub(crate) fn unwrap_element(mut self) -> Tag {
        if self.is_wrapper()
            && let Repr::Small(entries) = self.repr_mut()
            && let Some((_, value)) = entries.pop()
        {
            return value;
        }
        Tag::Compound(self)
    }
}

impl Default for Compound {
    fn default() -> Self {
        Self(Repr::Small(Vec::new()))
    }
}

/// `CompoundTag.equals`: two `HashMap`, hence without order.
impl PartialEq for Compound {
    fn eq(&self, other: &Self) -> bool {
        let same = |((key, tag), (other_key, other_tag)): (&Entry, &Entry)| {
            if key == other_key {
                tag == other_tag
            } else {
                let position = other.find(key.as_bytes());
                position.is_some_and(|position| other.entries()[position].1 == *tag)
            }
        };
        self.len() == other.len() && self.entries().iter().zip(other.entries()).all(same)
    }
}

impl Eq for Compound {}

impl std::fmt::Debug for Compound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests;
