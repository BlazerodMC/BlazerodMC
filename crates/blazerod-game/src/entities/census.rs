//! How many creatures count against the caps of natural spawning (`NaturalSpawner.createState`),
//! per chunk and category: kept as they come, go and move, not made anew each tick.

use std::collections::HashMap;

use super::{Entity, Entry};
use crate::mob::Category;

/// The creatures of each category, by [`Category::index`].
pub(crate) type Counts = [u32; Category::COUNT];

/// Where an entity is counted.
pub(super) type Counted = Option<([i32; 2], Category)>;

#[derive(Debug, Default)]
pub(crate) struct Census {
    /// Only the chunks which hold one.
    pub(crate) chunks: HashMap<[i32; 2], Counts>,
    pub(crate) total: Counts,
}

/// Where `entry` counts now: a creature still in the world which nothing keeps for good.
fn place(entry: &Entry) -> Counted {
    match &entry.entity {
        Entity::Mob(mob) if !entry.gone && !mob.persistent() => {
            let [x, _, z] = entry.section;
            Some(([x, z], mob.species.category))
        }
        _ => None,
    }
}

impl Census {
    /// Takes account of what happened to `entry`.
    pub(super) fn follow(&mut self, entry: &mut Entry) {
        let now = place(entry);
        if now == entry.counted {
            return;
        }
        if let Some((chunk, category)) = entry.counted {
            self.total[category.index()] -= 1;
            if let Some(counts) = self.chunks.get_mut(&chunk) {
                counts[category.index()] -= 1;
                if *counts == Counts::default() {
                    self.chunks.remove(&chunk);
                }
            }
        }
        if let Some((chunk, category)) = now {
            self.total[category.index()] += 1;
            self.chunks.entry(chunk).or_default()[category.index()] += 1;
        }
        entry.counted = now;
    }

    /// The same, made from the entries.
    #[cfg(any(test, debug_assertions))]
    pub(super) fn anew<'a>(entries: impl Iterator<Item = &'a Entry>) -> Self {
        let mut census = Self::default();
        for (chunk, category) in entries.filter_map(place) {
            census.total[category.index()] += 1;
            census.chunks.entry(chunk).or_default()[category.index()] += 1;
        }
        census
    }

    #[cfg(any(test, debug_assertions))]
    pub(super) fn same(&self, other: &Self) -> bool {
        self.total == other.total && self.chunks == other.chunks
    }
}

#[cfg(test)]
mod tests;
