//! What a decoration sets on the parts of a start whose chunk it cannot write: a start
//! further than its neighbors, or one in a chunk handed over already. Kept until the file
//! of that chunk is written with it. A stop before that loses it, which nothing places
//! twice: the chunk which holds the chest or the spawner is not decorated again.

use std::collections::{BTreeSet, HashMap};
use std::mem;
use std::sync::{Mutex, MutexGuard, PoisonError};

use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;
use blazerod_worldgen::structure::{Start, nbt};

/// The keys which were set on one part, known by its place among those of its start: some
/// parts move as they are placed, and their box with them.
struct Part {
    structure: String,
    index: usize,
    set: Compound,
}

#[derive(Default)]
struct State {
    kept: HashMap<ChunkPos, Vec<Part>>,
    /// The chunks which got something since the last take.
    new: BTreeSet<[i32; 2]>,
}

#[derive(Default)]
pub(super) struct Made(Mutex<State>);

/// The parts of the start of `name` as a file holds them.
fn parts(structures: &Compound, name: &str) -> Vec<Compound> {
    let child = |of: &Compound, key: &str| match of.get(key) {
        Some(Tag::Compound(found)) => found.clone(),
        _ => Compound::new(),
    };
    let start = child(&child(structures, "starts"), name);
    let Some(Tag::List(parts)) = start.get("Children") else {
        return Vec::new();
    };
    let part = |tag: &Tag| match tag {
        Tag::Compound(part) => part.clone(),
        _ => Compound::new(),
    };
    parts.iter().map(part).collect()
}

impl Made {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keeps what differs between the start of `name` of the chunk `at` as it was and as
    /// it is now.
    pub(super) fn keep(&self, at: ChunkPos, name: &str, before: &Start, now: &Start) {
        let written = |start| {
            let mut held = Compound::new();
            nbt::write_start(&mut held, name, start);
            parts(&held, name)
        };
        let mut found = Vec::new();
        let pairs = written(before).into_iter().zip(written(now));
        for (index, (before, now)) in pairs.enumerate() {
            let mut set = Compound::new();
            for (key, tag) in now.iter() {
                if before.get_java(key) != Some(tag) {
                    set.insert(key.clone(), tag.clone());
                }
            }
            if !set.is_empty() {
                found.push(Part {
                    structure: name.into(),
                    index,
                    set,
                });
            }
        }
        if !found.is_empty() {
            let mut state = self.state();
            state.kept.entry(at).or_default().extend(found);
            state.new.insert([at.x, at.z]);
        }
    }

    pub(super) fn take_new(&self) -> Vec<ChunkPos> {
        let new = mem::take(&mut self.state().new);
        new.into_iter().map(|[x, z]| ChunkPos { x, z }).collect()
    }

    pub(super) fn chunks(&self) -> Vec<ChunkPos> {
        self.state().kept.keys().copied().collect()
    }

    pub(super) fn keeps(&self, at: ChunkPos) -> bool {
        self.state().kept.contains_key(&at)
    }

    /// Sets on the parts in the `structures` of the chunk `at` what is kept for it, and
    /// says how many of those kept it has: none if one has no part there.
    pub(super) fn write(&self, at: ChunkPos, structures: &mut Compound) -> usize {
        let state = self.state();
        let Some(kept) = state.kept.get(&at) else {
            return 0;
        };
        let Some(Tag::Compound(starts)) = structures.get_mut("starts") else {
            return 0;
        };
        let mut written = 0;
        for part in kept {
            let Some(Tag::Compound(start)) = starts.get_mut(&part.structure) else {
                continue;
            };
            let Some(Tag::List(children)) = start.get("Children") else {
                continue;
            };
            let mut children = children.clone();
            if let Some(Tag::Compound(child)) = children.get_mut(part.index) {
                for (key, tag) in part.set.iter() {
                    child.insert(key.clone(), tag.clone());
                }
                written += 1;
            }
            start.insert("Children", Tag::List(children));
        }
        if written == kept.len() { written } else { 0 }
    }

    /// Lets go of the first `written` of what is kept for `at`.
    pub(super) fn forget(&self, at: ChunkPos, written: usize) {
        let mut state = self.state();
        if let Some(kept) = state.kept.get_mut(&at) {
            kept.drain(..written.min(kept.len()));
            if kept.is_empty() {
                state.kept.remove(&at);
            }
        }
    }
}
