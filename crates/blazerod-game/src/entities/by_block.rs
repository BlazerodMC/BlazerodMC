//! The items by the block they stand in, so that merging does not walk all those of a section
//! (#818). It only narrows the walk: what is found, and in which order, is as by sections.

use std::collections::HashMap;

use super::{Entity, Key, Store, unsigned};
use crate::body::cell;

/// Places in the list of the items, by block. A block with none has no entry.
#[derive(Debug, Default)]
pub(super) struct ByBlock(HashMap<[i32; 3], Vec<usize>>);

impl ByBlock {
    pub(super) fn add(&mut self, block: [i32; 3], at: usize) {
        self.0.entry(block).or_default().push(at);
    }

    /// Takes out of `block` those that `keep` does not accept.
    pub(super) fn retain(&mut self, block: [i32; 3], keep: impl Fn(usize) -> bool) {
        let Some(members) = self.0.get_mut(&block) else {
            return;
        };
        members.retain(|&at| keep(at));
        if members.is_empty() {
            self.0.remove(&block);
            // The table itself gives back what a burst of items made it take.
            if self.0.capacity() > 64 && self.0.len() < self.0.capacity() / 8 {
                self.0.shrink_to(self.0.len() * 2);
            }
        }
    }

    /// The list was compacted: `moved` gives the new place of each.
    pub(super) fn renumber(&mut self, moved: &[usize]) {
        let places = self.0.values_mut().flatten();
        places.for_each(|at| *at = moved[*at]);
    }
}

impl Store {
    /// The entity at `at` has moved: an item is then in the block where it now stands.
    pub(super) fn follow_block(&mut self, at: usize) {
        let entry = &mut self.entries[at];
        if !matches!(entry.key, Key::Item(_)) {
            return;
        }
        let to = cell(entry.entity.body().position);
        let from = std::mem::replace(&mut entry.block, to);
        if from != to {
            self.blocks.retain(from, |other| other != at);
            self.blocks.add(to, at);
        }
    }

    /// [`Store::find`] of the items of the key `key` which stand from `low` to `high`, both
    /// blocks included, in sections where one has a count of `at_most` or less.
    pub(crate) fn find_in_blocks(
        &self,
        low: [i32; 3],
        high: [i32; 3],
        (key, at_most): (Key, i32),
        keep: impl Fn(usize, &Entity) -> bool,
        found: &mut Vec<usize>,
    ) {
        let kept = |&at: &usize| {
            let entry = &self.entries[at];
            entry.key == key && keep(at, &entry.entity)
        };
        let (first, last) = (low.map(|c| c >> 4), high.map(|c| c >> 4));
        for x in first[0]..=last[0] {
            for z in unsigned(first[2], last[2]) {
                let Some(column) = self.columns.get(&[x, z]) else {
                    continue;
                };
                for y in unsigned(first[1], last[1]) {
                    let group = column.sections.get(&(y as u32));
                    let group = group.and_then(|groups| groups.get(&key));
                    let Some(group) = group.filter(|g| g.smallest <= at_most) else {
                        continue;
                    };
                    let section = [x, y, z];
                    let from: [i32; 3] = std::array::from_fn(|a| low[a].max(section[a] << 4));
                    let to: [i32; 3] = std::array::from_fn(|a| high[a].min((section[a] << 4) + 15));
                    let blocks: i32 = (0..3).map(|a| to[a] - from[a] + 1).product();
                    // Fewer of them than blocks to look in: their list is the shorter walk.
                    if group.members.len() <= blocks as usize {
                        found.extend(group.members.iter().copied().filter(kept));
                        continue;
                    }
                    let start = found.len();
                    for x in from[0]..=to[0] {
                        for y in from[1]..=to[1] {
                            for z in from[2]..=to[2] {
                                if let Some(members) = self.blocks.0.get(&[x, y, z]) {
                                    found.extend(members.iter().copied().filter(kept));
                                }
                            }
                        }
                    }
                    // By arrival, as the list of the section has them. This sort passes quickly
                    // over the runs already in order, which a large pile is made of.
                    found[start..].sort_by_key(|&at| self.entries[at].arrival);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
