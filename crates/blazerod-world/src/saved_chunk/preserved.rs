//! What an element of `sections` contains and rewriting could not rebuild: a section outside the
//! world, unknown keys, palette entries not understood. Nothing is kept for a chunk that is
//! entirely understood.

use blazerod_data::BlockState;
use blazerod_nbt::{Compound, Tag};

use super::{compound, elements, longs, write::block_entry};
use crate::section::{self, Container};

/// The indices of a `block_states` in its own palette.
type Indices = Container<4096, 4, 8>;

/// Beyond that, the entries that no position uses anymore are removed from [`Palette`].
const COMPACT_AT: usize = 8192;

#[derive(Debug, Clone)]
pub(super) struct Preserved {
    /// The height in sections.
    pub y: i32,
    /// The keys taken back as is: they replace those rebuilt at writing.
    pub tag: Compound,
    /// The blocks of a section of which one entry is not understood.
    pub blocks: Option<Box<Palette>>,
}

/// A `block_states` kept in its own terms: in memory an unknown block is air, here each position
/// keeps its original entry as long as it is not changed.
#[derive(Debug, Clone)]
pub(super) struct Palette {
    entries: Vec<Tag>,
    indices: Indices,
}

impl Palette {
    /// `container` is a `block_states` already read without error, so its palette does not exceed
    /// the number of states and its indices are within it.
    pub fn new(container: &Tag) -> Option<Box<Self>> {
        let Tag::Compound(container) = container else {
            return None;
        };
        let entries = elements(container.get("palette")?)?.into_owned();
        let ids: Vec<u16> = (0..u16::try_from(entries.len()).ok()?).collect();
        let words = container.get("data").and_then(|data| longs(data, 4097));
        let indices = Indices::from_packed(&ids, &words.unwrap_or_default(), u16::MAX).ok()?;
        Some(Box::new(Self { entries, indices }))
    }

    /// The position (`x`, `y`, `z`), taken within the section, now contains `state`.
    pub fn set(&mut self, x: i32, y: i32, z: i32, state: BlockState) {
        let entry = block_entry(state.id());
        let id = self.entries.iter().position(|e| *e == entry);
        let id = id.unwrap_or_else(|| {
            if self.entries.len() >= COMPACT_AT {
                self.compact();
            }
            self.entries.push(entry);
            self.entries.len() - 1
        });
        let at = section::index((x & 15) as usize, (y & 15) as usize, (z & 15) as usize);
        self.indices.set(at, id as u16);
    }

    /// The used entries only, at most one per position.
    fn compact(&mut self) {
        let (used, indices) = self.indices.to_palette();
        let ids: Vec<u16> = (0..used.len() as u16).collect();
        let entries = used.iter().map(|&id| self.entries[usize::from(id)].clone());
        let entries = entries.collect();
        if let Some(indices) = Indices::from_palette(&ids, &indices, u16::MAX) {
            *self = Self { entries, indices };
        }
    }

    pub fn write(&self) -> Tag {
        let (used, words) = self.indices.to_packed();
        let mut tag = Compound::new();
        let palette = used.iter().map(|&id| self.entries[usize::from(id)].clone());
        tag.insert("palette", Tag::List(palette.collect()));
        if !words.is_empty() {
            let words = words.into_iter().map(u64::cast_signed).collect();
            tag.insert("data", Tag::LongArray(words));
        }
        Tag::Compound(tag)
    }
}

/// The keys of an element of `sections` other than `managed`.
pub(super) fn rest(tag: &Compound, managed: &[&str]) -> Compound {
    let mut rest = Compound::new();
    for (key, value) in tag.iter() {
        if !managed.iter().any(|&m| *key == *m) {
            rest.insert(key.clone(), value.clone());
        }
    }
    rest
}

/// Whether the read state of a palette entry says everything it contains: a known name, with known
/// properties and values, and nothing else.
pub(super) fn is_understood(entry: &Tag, state: BlockState) -> bool {
    let Tag::Compound(entry) = entry else {
        return true;
    };
    let properties = match entry.get("properties") {
        None => return entry.len() == 1,
        Some(_) => compound(entry, "properties"),
    };
    let known = |(name, value): (&blazerod_nbt::JavaString, &Tag)| match value {
        Tag::String(value) => {
            let value = value.to_string_lossy();
            // As on reading: `+7` and `007` equal `7`.
            let value = value.parse::<i32>().map_or(value, |v| v.to_string());
            let name = name.to_string_lossy();
            state.properties().any(|p| p.0 == name && p.1 == value)
        }
        _ => false,
    };
    entry.len() == 2 && properties.is_some_and(|p| p.iter().all(known))
}

#[cfg(test)]
mod tests {
    use blazerod_data::Block;

    use super::*;

    fn entry(properties: &[(&str, &str)]) -> Tag {
        let mut entry = Compound::new();
        entry.insert("id", Tag::String("minecraft:snow".into()));
        if !properties.is_empty() {
            let mut compound = Compound::new();
            for &(name, value) in properties {
                compound.insert(name, Tag::String(value.into()));
            }
            entry.insert("properties", Tag::Compound(compound));
        }
        Tag::Compound(entry)
    }

    #[test]
    fn an_entry_is_understood_when_the_state_says_all_of_it() {
        let state = Block::SNOW.default_state();
        let state = state.with_property("layers", "7").unwrap();
        assert!(is_understood(&Tag::String("snow".into()), state));
        assert!(is_understood(&entry(&[]), state));
        assert!(is_understood(&entry(&[("layers", "007")]), state));
        assert!(!is_understood(&entry(&[("layers", "9")]), state));
        assert!(!is_understood(&entry(&[("mod:wet", "true")]), state));
        let Tag::Compound(mut other) = entry(&[("layers", "7")]) else {
            unreachable!()
        };
        other.insert("mod:data", Tag::Int(1));
        assert!(!is_understood(&Tag::Compound(other), state));
        // One extra key, without `properties`.
        let Tag::Compound(mut bare) = entry(&[]) else {
            unreachable!()
        };
        bare.insert("mod:data", Tag::Int(1));
        assert!(!is_understood(&Tag::Compound(bare), state));
        let Tag::Compound(mut wrong) = entry(&[]) else {
            unreachable!()
        };
        wrong.insert("properties", Tag::Int(1));
        assert!(!is_understood(&Tag::Compound(wrong), state));
    }

    /// Endlessly changing one position does not grow the palette without end, and does not touch
    /// the others.
    #[test]
    fn a_palette_stays_bounded_however_often_a_block_changes() {
        let mut container = Compound::new();
        let unknown = Tag::String("mod:ore".into());
        container.insert("palette", Tag::List(vec![unknown.clone()]));
        let mut palette = Palette::new(&Tag::Compound(container)).unwrap();
        for id in 0..2 * COMPACT_AT as u16 {
            palette.set(0, 0, 0, BlockState::from_id(id).unwrap());
        }
        assert!(palette.entries.len() <= COMPACT_AT);
        let Tag::Compound(written) = palette.write() else {
            unreachable!()
        };
        let Some(Tag::List(entries)) = written.get("palette") else {
            panic!("no palette");
        };
        let last = block_entry(2 * COMPACT_AT as u16 - 1);
        assert_eq!(*entries, [last, unknown]);
    }
}
