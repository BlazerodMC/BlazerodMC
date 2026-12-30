//! The block entities of a chunk, found by their position as in `LevelChunk.blockEntities`: a
//! command may change tens of thousands of them at once.

use std::collections::HashMap;

use blazerod_nbt::{Compound, Tag};

use super::number;

/// The `block_entities` of a chunk, one for each position.
#[derive(Debug, Clone, Default)]
pub(super) struct BlockEntities {
    /// In the order they were put. One taken out leaves a hole.
    entries: Vec<Option<Compound>>,
    /// Where in `entries` the one of a position is, `x` and `z` within the chunk.
    at: HashMap<[i32; 3], usize>,
}

/// A position with `x` and `z` brought into the chunk.
pub(super) fn local([x, y, z]: [i32; 3]) -> [i32; 3] {
    [x & 15, y, z & 15]
}

/// Where an entry says it is (`BlockEntity.getPosFromTag`), within the chunk.
fn place(entity: &Compound) -> [i32; 3] {
    #[cfg(test)]
    tests::LOOKED.with(|looked| looked.set(looked.get() + 1));
    local(["x", "y", "z"].map(|key| number(entity.get(key)).unwrap_or(0) as i32))
}

impl BlockEntities {
    /// Those of a file: of two at one position, the last one, as vanilla keeps them.
    pub(super) fn read(entities: impl IntoIterator<Item = Compound>) -> Self {
        let mut read = Self::default();
        for entity in entities {
            read.insert(entity);
        }
        read
    }

    pub(super) fn get(&self, pos: [i32; 3]) -> Option<&Compound> {
        let &index = self.at.get(&local(pos))?;
        self.entries[index].as_ref()
    }

    pub(super) fn get_mut(&mut self, pos: [i32; 3]) -> Option<&mut Compound> {
        let &index = self.at.get(&local(pos))?;
        self.entries[index].as_mut()
    }

    /// Puts `entity` after the others, in the place of what is at its position.
    pub(super) fn insert(&mut self, entity: Compound) {
        let pos = place(&entity);
        self.remove(pos);
        self.at.insert(pos, self.entries.len());
        self.entries.push(Some(entity));
    }

    pub(super) fn remove(&mut self, pos: [i32; 3]) {
        let Some(index) = self.at.remove(&local(pos)) else {
            return;
        };
        self.entries[index] = None;
        // The holes are closed once they are the most of it: a removal costs the same.
        if self.entries.len() > 2 * self.at.len() {
            self.entries.retain(Option::is_some);
            for (index, entity) in self.entries.iter().flatten().enumerate() {
                self.at.insert(place(entity), index);
            }
        }
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &Compound> {
        self.entries.iter().flatten()
    }

    /// For what changes entries where they are.
    pub(super) fn iter_mut(&mut self) -> impl Iterator<Item = &mut Compound> {
        self.entries.iter_mut().flatten()
    }

    /// As the file has them.
    pub(super) fn to_tag(&self) -> Tag {
        Tag::List(self.iter().cloned().map(Tag::Compound).collect())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    thread_local! {
        /// How many times the position of an entry was read.
        pub(super) static LOOKED: Cell<usize> = const { Cell::new(0) };
    }

    fn entity([x, y, z]: [i32; 3], id: &str) -> Compound {
        let mut entity = Compound::new();
        for (key, at) in [("x", x), ("y", y), ("z", z)] {
            entity.insert(key, Tag::Int(at));
        }
        entity.insert("id", Tag::String(id.into()));
        entity
    }

    fn id(entity: Option<&Compound>) -> Option<String> {
        match entity?.get("id")? {
            Tag::String(id) => Some(id.to_string_lossy()),
            _ => None,
        }
    }

    /// The positions of a section, all of them.
    fn positions() -> impl Iterator<Item = [i32; 3]> {
        (0..16).flat_map(|y| (0..16).flat_map(move |z| (0..16).map(move |x| [x, y, z])))
    }

    #[test]
    fn a_change_does_not_go_through_the_others() {
        let mut all = BlockEntities::default();
        LOOKED.with(|looked| looked.set(0));
        for id in ["first", "second", "third"] {
            for pos in positions() {
                assert_eq!(all.get(pos).is_some(), id != "first", "{pos:?}");
                all.insert(entity(pos, id));
            }
        }
        // The entries written again leave no more holes than there are entries.
        assert!(all.entries.len() <= 2 * 4096, "{}", all.entries.len());
        for pos in positions() {
            all.remove(pos);
        }
        assert!(all.entries.is_empty());
        // Each entry put, and those moved when holes are closed.
        let looked = LOOKED.with(Cell::get);
        assert!(looked <= 6 * 4096, "{looked}");
        assert_eq!(all.iter().count(), 0);
    }

    #[test]
    fn the_order_and_the_last_of_a_position_are_kept() {
        let read = [([1, 0, 1], "a"), ([2, 0, 1], "b"), ([17, 0, 1], "c")];
        let mut all = BlockEntities::read(read.map(|(pos, id)| entity(pos, id)));
        let order = |all: &BlockEntities| {
            let ids = all.iter().filter_map(|entity| id(Some(entity)));
            ids.collect::<Vec<_>>()
        };
        // `c` is at the position of `a` within the chunk.
        assert_eq!(order(&all), ["b", "c"]);
        assert_eq!(id(all.get([1, 0, 1])), Some("c".into()));
        all.insert(entity([3, 0, 1], "d"));
        all.insert(entity([2, 0, 1], "e"));
        assert_eq!(order(&all), ["c", "d", "e"]);
        all.remove([1, 0, 1]);
        all.remove([3, 0, 1]);
        assert_eq!(order(&all), ["e"]);
        assert_eq!(id(all.get([18, 0, 17])), Some("e".into()));
    }
}
