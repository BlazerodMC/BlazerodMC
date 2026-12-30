//! The items by the block they stand in, so that merging does not walk all those of a section
//! (#818). It only narrows the walk: what is found, and in which order, is as by sections.

use std::collections::HashMap;

use super::{Entity, Key, Kind, Store, unsigned};
use crate::body::cell;
use crate::item_entity::ItemEntity;

/// From this many items on, they are kept by block: fewer cost nothing to keep.
const MANY: usize = 256;
/// And down to this many, so that a count going to and fro does not build it over and over.
const FEW: usize = 128;

/// Places in the list of the items, by block. A block with none has no entry.
#[derive(Debug, Default)]
pub(super) struct ByBlock {
    cells: HashMap<[i32; 3], Vec<usize>>,
    /// Whether it is kept: else it is empty, and the lists of the sections are walked.
    kept: bool,
}

impl ByBlock {
    fn add(&mut self, block: [i32; 3], at: usize) {
        self.cells.entry(block).or_default().push(at);
    }

    /// Takes out of `block` those that `keep` does not accept.
    pub(super) fn retain(&mut self, block: [i32; 3], keep: impl Fn(usize) -> bool) {
        let cells = &mut self.cells;
        let Some(members) = cells.get_mut(&block) else {
            return;
        };
        members.retain(|&at| keep(at));
        if members.is_empty() {
            cells.remove(&block);
            // The table itself gives back what a burst of items made it take.
            if cells.capacity() > 64 && cells.len() < cells.capacity() / 8 {
                cells.shrink_to(cells.len() * 2);
            }
        }
    }

    /// The list was compacted: `moved` gives the new place of each.
    pub(super) fn renumber(&mut self, moved: &[usize]) {
        let places = self.cells.values_mut().flatten();
        places.for_each(|at| *at = moved[*at]);
    }
}

impl Store {
    /// The entity at `at` was added.
    pub(super) fn add_block(&mut self, at: usize) {
        let entry = &self.entries[at];
        if !matches!(entry.key, Key::Item(_)) {
            return;
        }
        if self.blocks.kept {
            self.blocks.add(entry.block, at);
        } else if self.counts[ItemEntity::INDEX] >= MANY {
            self.blocks.kept = true;
            for (at, entry) in self.entries.iter_mut().enumerate() {
                if !entry.gone && matches!(entry.key, Key::Item(_)) {
                    entry.block = cell(entry.entity.body().position);
                    self.blocks.add(entry.block, at);
                }
            }
        }
    }

    /// Entities were taken out.
    pub(super) fn drop_blocks_of_few(&mut self) {
        if self.blocks.kept && self.counts[ItemEntity::INDEX] < FEW {
            self.blocks = ByBlock::default();
        }
    }

    /// The entity at `at` has moved: an item is then in the block where it now stands.
    pub(super) fn follow_block(&mut self, at: usize) {
        let entry = &mut self.entries[at];
        if !self.blocks.kept || !matches!(entry.key, Key::Item(_)) {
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
                    // The list of the section, already in order, is the walk to take when it is
                    // short, or when the blocks hold a good part of it, as in a pile.
                    let listed = group.members.len();
                    let in_blocks = || {
                        (from[0]..=to[0]).flat_map(move |x| {
                            (from[1]..=to[1]).flat_map(move |y| {
                                let row = (from[2]..=to[2]).map(move |z| [x, y, z]);
                                row.filter_map(|block| self.blocks.cells.get(&block))
                            })
                        })
                    };
                    if !self.blocks.kept
                        || listed <= blocks as usize
                        || in_blocks().map(Vec::len).sum::<usize>() > listed / 8
                    {
                        found.extend(group.members.iter().copied().filter(kept));
                        continue;
                    }
                    let start = found.len();
                    let near = in_blocks().flatten().copied();
                    found.extend(near.filter(kept));
                    // By arrival, as the list of the section has them.
                    found[start..].sort_unstable_by_key(|&at| self.entries[at].arrival);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
