//! The items by the block they stand in, so that merging does not walk all those of a section
//! (#818). It only narrows the walk: what is found, and in which order, is as by sections.

use std::collections::HashMap;

use super::{Entity, Group, Key, Kind, Store, unsigned};
use crate::body::cell;
use crate::item_entity::ItemEntity;

/// From this many items on, they are kept by block: fewer cost nothing to keep.
const MANY: usize = 256;
/// And down to this many, so that a count going to and fro does not build it over and over.
const FEW: usize = 128;

/// Where the blocks have an item.
#[derive(Debug, Default)]
pub(super) struct Place {
    block: [i32; 3],
    /// Its place in the list of that block, so that leaving it costs the same whatever it holds.
    slot: usize,
    /// It has left that block since: it is in [`ByBlock::moved`].
    moved: bool,
}

/// Places in the list of the items, by block. A block with none has no entry.
#[derive(Debug, Default)]
pub(super) struct ByBlock {
    cells: HashMap<[i32; 3], Vec<usize>>,
    /// Those to file anew before the blocks are next read: nothing is done for items which move
    /// while no search reads them, as full stacks falling.
    moved: Vec<usize>,
    /// Whether it is kept: else it is empty, and the lists of the sections are walked.
    kept: bool,
    /// How many items the searches have gone through.
    #[cfg(test)]
    looked: usize,
}

impl ByBlock {
    /// The list was compacted: `moved` gives the new place of each.
    pub(super) fn renumber(&mut self, moved: &[usize]) {
        let places = self.cells.values_mut().flatten();
        places.for_each(|at| *at = moved[*at]);
    }
}

/// The part of the blocks from `low` to `high` in `section`, and how many it holds.
fn part(low: [i32; 3], high: [i32; 3], section: [i32; 3]) -> ([i32; 3], [i32; 3], usize) {
    let from: [i32; 3] = std::array::from_fn(|a| low[a].max(section[a] << 4));
    let to: [i32; 3] = std::array::from_fn(|a| high[a].min((section[a] << 4) + 15));
    let blocks = (0..3).map(|a| to[a] - from[a] + 1).product::<i32>();
    (from, to, blocks as usize)
}

impl Store {
    /// The entity at `at` was added.
    pub(super) fn add_block(&mut self, at: usize) {
        if !matches!(self.entries[at].key, Key::Item(_)) {
            return;
        }
        if self.blocks.kept {
            self.file(at);
        } else if self.counts[ItemEntity::INDEX] >= MANY {
            self.blocks.kept = true;
            for at in 0..self.entries.len() {
                let entry = &self.entries[at];
                if !entry.gone && matches!(entry.key, Key::Item(_)) {
                    self.file(at);
                }
            }
        }
    }

    /// Files the item at `at` in the block where it stands.
    fn file(&mut self, at: usize) {
        let entry = &mut self.entries[at];
        let block = cell(entry.entity.body().position);
        let members = self.blocks.cells.entry(block).or_default();
        entry.place = Place {
            block,
            slot: members.len(),
            moved: false,
        };
        members.push(at);
    }

    /// Takes the item at `at` out of its block: the last of the block takes its place.
    fn unfile(&mut self, at: usize) {
        let Place { block, slot, .. } = self.entries[at].place;
        let cells = &mut self.blocks.cells;
        let Some(members) = cells.get_mut(&block) else {
            return;
        };
        members.swap_remove(slot);
        if let Some(&last) = members.get(slot) {
            self.entries[last].place.slot = slot;
        }
        // The lists and the table give back what a burst of items made them take.
        if members.is_empty() {
            cells.remove(&block);
            if cells.capacity() > 64 && cells.len() < cells.capacity() / 8 {
                cells.shrink_to(cells.len() * 2);
            }
        } else if members.capacity() > 64 && members.len() < members.capacity() / 8 {
            members.shrink_to(members.len() * 2);
        }
    }

    /// The entity at `at` is taken out.
    pub(super) fn remove_block(&mut self, at: usize) {
        if self.blocks.kept && matches!(self.entries[at].key, Key::Item(_)) {
            self.unfile(at);
        }
    }

    /// Entities were taken out.
    pub(super) fn drop_blocks_of_few(&mut self) {
        if self.blocks.kept && self.counts[ItemEntity::INDEX] < FEW {
            self.blocks = ByBlock::default();
        }
    }

    /// The entity at `at` has moved: an item which left its block is noted.
    pub(super) fn follow_block(&mut self, at: usize) {
        if !self.blocks.kept {
            return;
        }
        let entry = &mut self.entries[at];
        if matches!(entry.key, Key::Item(_))
            && !entry.place.moved
            && cell(entry.entity.body().position) != entry.place.block
        {
            entry.place.moved = true;
            self.blocks.moved.push(at);
        }
    }

    /// Files anew those noted as moved.
    pub(super) fn file_moved(&mut self) {
        for at in std::mem::take(&mut self.blocks.moved) {
            let entry = &mut self.entries[at];
            entry.place.moved = false;
            if !entry.gone && cell(entry.entity.body().position) != entry.place.block {
                self.unfile(at);
                self.file(at);
            }
        }
    }

    /// The sections of the blocks from `low` to `high` where an item of the key `key` has a
    /// count of `at_most` or less, with their items of that key, in the order of [`Store::find`].
    fn sections_with(
        &self,
        low: [i32; 3],
        high: [i32; 3],
        (key, at_most): (Key, i32),
    ) -> impl Iterator<Item = ([i32; 3], &Group)> {
        let (first, last) = (low.map(|c| c >> 4), high.map(|c| c >> 4));
        let columns = (first[0]..=last[0])
            .flat_map(move |x| unsigned(first[2], last[2]).map(move |z| [x, z]));
        columns
            .filter_map(|[x, z]| Some(([x, z], self.columns.get(&[x, z])?)))
            .flat_map(move |([x, z], column)| {
                unsigned(first[1], last[1]).filter_map(move |y| {
                    let group = column.sections.get(&(y as u32))?.get(&key)?;
                    (group.smallest <= at_most).then_some(([x, y, z], group))
                })
            })
    }

    /// Those the blocks from `from` to `to` hold.
    fn lists(&self, from: [i32; 3], to: [i32; 3]) -> impl Iterator<Item = &Vec<usize>> {
        (from[0]..=to[0]).flat_map(move |x| {
            (from[1]..=to[1]).flat_map(move |y| {
                let row = (from[2]..=to[2]).map(move |z| [x, y, z]);
                row.filter_map(|block| self.blocks.cells.get(&block))
            })
        })
    }

    /// Whether the list of a section, already in order, is the walk to take from `low` to
    /// `high`: it is short, or the blocks there hold a good part of it, as in a pile.
    fn walks_list(&self, low: [i32; 3], high: [i32; 3], section: [i32; 3], group: &Group) -> bool {
        let (from, to, blocks) = part(low, high, section);
        let listed = group.members.len();
        !self.blocks.kept
            || listed <= blocks
            || self.lists(from, to).map(Vec::len).sum::<usize>() > listed / 8
    }

    /// [`Store::find`] of the items of the key `only.0` which stand from `low` to `high`, both
    /// blocks included, in sections where one has a count of `only.1` or less.
    pub(crate) fn find_in_blocks(
        &mut self,
        low: [i32; 3],
        high: [i32; 3],
        only: (Key, i32),
        keep: impl Fn(usize, &Entity) -> bool,
        found: &mut Vec<usize>,
    ) {
        // What moved is filed only for a search which reads the blocks. They may be out of
        // date for this choice: the list of a section gives the same, only more slowly.
        if !self.blocks.moved.is_empty()
            && self
                .sections_with(low, high, only)
                .any(|(section, group)| !self.walks_list(low, high, section, group))
        {
            self.file_moved();
        }
        let store: &Store = self;
        let kept = |&at: &usize| keep(at, &store.entries[at].entity);
        #[cfg(test)]
        let mut looked = 0;
        for (section, group) in store.sections_with(low, high, only) {
            if store.walks_list(low, high, section, group) {
                #[cfg(test)]
                {
                    looked += group.members.len();
                }
                found.extend(group.members.iter().copied().filter(kept));
                continue;
            }
            let (from, to, _) = part(low, high, section);
            #[cfg(test)]
            {
                looked += store.lists(from, to).map(Vec::len).sum::<usize>();
            }
            let start = found.len();
            let near = store.lists(from, to).flatten().copied();
            // A block holds the items of every key; a list of a section, those of one.
            let near = near.filter(|&at| store.entries[at].key == only.0);
            found.extend(near.filter(kept));
            // By arrival, as the list of the section has them.
            found[start..].sort_unstable_by_key(|&at| store.entries[at].arrival);
        }
        #[cfg(test)]
        {
            self.blocks.looked += looked;
        }
    }
}

#[cfg(test)]
mod tests;
