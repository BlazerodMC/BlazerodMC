//! The points of interest of a chunk (`PoiSection`), and what its `poi` file holds of them.
//!
//! The blocks say where they are; the file alone knows how many of each are claimed. A section
//! which the file says is `Valid` is believed, any other is what the blocks say, with the
//! entries of the file kept at the places which still are points of interest
//! (`PoiManager.checkConsistencyWithBlocks`, `PoiSection.refresh`).

use std::collections::BTreeMap;
use std::ops::Range;

use blazerod_data::{BlockState, PoiKind};
use blazerod_nbt::{Compound, Tag};

use crate::ChunkPos;
use crate::chunk::Chunk;
use crate::save::DATA_VERSION;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoiRecord {
    pub kind: &'static PoiKind,
    /// How many may still claim it.
    pub free_tickets: i32,
}

impl PoiRecord {
    fn new(kind: &'static PoiKind) -> Self {
        Self {
            kind,
            free_tickets: kind.max_tickets,
        }
    }
}

/// The records of a section by cell, `y << 8 | z << 4 | x`: one a place, so never more than
/// 4096 whatever a file holds.
type Records = BTreeMap<u16, PoiRecord>;

/// The points of interest of a chunk, by section. A section without one is not held.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChunkPois {
    sections: BTreeMap<i32, Records>,
}

/// The section of a position of this chunk and its cell there.
fn place([x, y, z]: [i32; 3]) -> (i32, u16) {
    let cell = (y & 15) << 8 | (z & 15) << 4 | (x & 15);
    (y >> 4, cell as u16)
}

fn position(pos: ChunkPos, section: i32, cell: u16) -> [i32; 3] {
    let cell = i32::from(cell);
    [
        pos.x * 16 + (cell & 15),
        section * 16 + (cell >> 8),
        pos.z * 16 + (cell >> 4 & 15),
    ]
}

/// The sections of the chunk, by their height.
fn heights(chunk: &Chunk) -> impl Iterator<Item = i32> + use<> {
    let lowest = chunk.min_y() >> 4;
    (lowest..).take(chunk.sections().len())
}

impl ChunkPois {
    /// What the blocks of `chunk` say, none of them claimed.
    #[must_use]
    pub fn scan(chunk: &Chunk) -> Self {
        let mut sections = BTreeMap::new();
        for (y, section) in heights(chunk).zip(chunk.sections()) {
            // By the palette first, as `maybeHas`: most sections hold none.
            let kind = |id| BlockState::from_id(id).and_then(PoiKind::of).is_some();
            if !section.blocks().maybe_has(kind) {
                continue;
            }
            let records: Records = (0..4096u16)
                .filter_map(|cell| {
                    let at = usize::from(cell);
                    let state = section.block(at & 15, at >> 8, at >> 4 & 15);
                    Some((cell, PoiRecord::new(PoiKind::of(state)?)))
                })
                .collect();
            if !records.is_empty() {
                sections.insert(y, records);
            }
        }
        Self { sections }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty()
    }

    /// The record at a position of this chunk.
    #[must_use]
    pub fn get(&self, at: [i32; 3]) -> Option<PoiRecord> {
        let (section, cell) = place(at);
        self.sections.get(&section)?.get(&cell).copied()
    }

    /// The records of one section of the chunk `pos`, with their positions.
    pub fn section(
        &self,
        pos: ChunkPos,
        section: i32,
    ) -> impl Iterator<Item = ([i32; 3], PoiRecord)> {
        let records = self.sections.get(&section).into_iter().flatten();
        records.map(move |(&cell, &record)| (position(pos, section, cell), record))
    }

    /// One claim of the record at `at` (`PoiRecord.acquireTicket`). False if there is none
    /// left, or no record.
    pub fn take(&mut self, at: [i32; 3]) -> bool {
        let free = self.record_mut(at).filter(|record| record.free_tickets > 0);
        free.map(|record| record.free_tickets -= 1).is_some()
    }

    /// Gives one claim back (`releaseTicket`). False if none was taken, or no record.
    pub fn release(&mut self, at: [i32; 3]) -> bool {
        let taken = self
            .record_mut(at)
            .filter(|record| record.free_tickets < record.kind.max_tickets);
        taken.map(|record| record.free_tickets += 1).is_some()
    }

    fn record_mut(&mut self, at: [i32; 3]) -> Option<&mut PoiRecord> {
        let (section, cell) = place(at);
        self.sections.get_mut(&section)?.get_mut(&cell)
    }

    /// The sections which hold a record, from the bottom.
    pub fn heights(&self) -> impl Iterator<Item = i32> {
        self.sections.keys().copied()
    }

    /// Follows a block which changed (`ServerLevel.updatePOIOnBlockStateChange`): an entry,
    /// and its tickets, stays while the kind is the same.
    pub fn block_changed(&mut self, at: [i32; 3], old: BlockState, new: BlockState) {
        let (old, new) = (PoiKind::of(old), PoiKind::of(new));
        if old == new {
            return;
        }
        let (section, cell) = place(at);
        match new {
            Some(kind) => {
                let records = self.sections.entry(section).or_default();
                records.insert(cell, PoiRecord::new(kind));
            }
            None => {
                if let Some(records) = self.sections.get_mut(&section) {
                    records.remove(&cell);
                    if records.is_empty() {
                        self.sections.remove(&section);
                    }
                }
            }
        }
    }

    /// Takes what the `poi` file holds of the chunk `pos`, whose blocks were scanned. True if
    /// a section of the file was to be read again: it is then worth writing.
    pub fn restore(&mut self, chunk: &Chunk, root: &Compound) -> bool {
        let Some(Tag::Compound(sections)) = root.get("Sections") else {
            return false;
        };
        let mut stale = false;
        // By the sections of the dimension, as vanilla reads them: the file may hold any key.
        for y in heights(chunk) {
            let Some(Tag::Compound(section)) = sections.get(&y.to_string()) else {
                continue;
            };
            let (kept, sound) = read_records(section, chunk.pos(), y);
            if sound && section.get("Valid").is_some_and(is_true) {
                if kept.is_empty() {
                    self.sections.remove(&y);
                } else {
                    self.sections.insert(y, kept);
                }
            } else {
                stale = true;
                if let Some(records) = self.sections.get_mut(&y) {
                    for (cell, record) in records {
                        if let Some(&old) = kept.get(cell) {
                            *record = old;
                        }
                    }
                }
            }
        }
        stale
    }

    /// Puts the records into `root`, the `poi` file of the chunk, each section they differ in
    /// marked `Valid` or not. True if `root` changed.
    ///
    /// A section which says the same already is left as it is, whatever the order of its list,
    /// as is all that lies outside the dimension.
    pub fn write(&self, chunk: &Chunk, root: &mut Compound, valid: bool) -> bool {
        let pos = chunk.pos();
        let mut sections = match root.get("Sections") {
            Some(Tag::Compound(sections)) => sections.clone(),
            _ => Compound::new(),
        };
        let mut changed = false;
        for y in heights(chunk) {
            let key = y.to_string();
            let records = self.sections.get(&y);
            let stored = match sections.get(&key) {
                Some(Tag::Compound(section)) => Some(section),
                _ => None,
            };
            let same = match stored {
                None => records.is_none(),
                Some(section) => {
                    let (kept, sound) = read_records(section, pos, y);
                    // To be marked not valid, the same records are no reason to.
                    sound
                        && (!valid || section.get("Valid").is_some_and(is_true))
                        && records.map_or(kept.is_empty(), |records| *records == kept)
                }
            };
            if same {
                continue;
            }
            let list = records.into_iter().flatten().map(|(&cell, record)| {
                let mut entry = Compound::new();
                entry.insert("pos", Tag::IntArray(position(pos, y, cell).to_vec()));
                entry.insert("type", Tag::String(record.kind.name.into()));
                // Vanilla leaves out what is the default of its codec.
                if record.free_tickets != 0 {
                    entry.insert("free_tickets", Tag::Int(record.free_tickets));
                }
                Tag::Compound(entry)
            });
            let mut section = Compound::new();
            if valid {
                section.insert("Valid", Tag::Byte(1));
            }
            section.insert("Records", Tag::List(list.collect()));
            sections.insert(key.as_str(), Tag::Compound(section));
            changed = true;
        }
        if changed {
            root.insert("Sections", Tag::Compound(sections));
            if root.get("DataVersion").is_none() {
                root.insert("DataVersion", Tag::Int(DATA_VERSION));
            }
        }
        changed
    }
}

/// Whether every section of `root`, a `poi` file, is marked `Valid`: its records are then all
/// there are.
#[must_use]
pub fn all_valid(root: &Compound) -> bool {
    let Some(Tag::Compound(sections)) = root.get("Sections") else {
        return false;
    };
    // A file which marks nothing vouches for nothing.
    !sections.is_empty()
        && sections.iter().all(|(_, section)| {
            matches!(section, Tag::Compound(section) if section.get("Valid").is_some_and(is_true))
        })
}

/// The records which `root`, the `poi` file of the chunk `pos`, holds in the sections of
/// `heights`, whether or not they are `Valid`, as `PoiManager` reads them for a chunk
/// which is not loaded.
pub fn stored(
    root: &Compound,
    pos: ChunkPos,
    heights: Range<i32>,
) -> impl Iterator<Item = ([i32; 3], PoiRecord)> {
    let sections = match root.get("Sections") {
        Some(Tag::Compound(sections)) => Some(sections),
        _ => None,
    };
    // By the sections of the dimension: the file may hold any key.
    heights
        .filter_map(move |y| match sections?.get(&y.to_string()) {
            Some(Tag::Compound(section)) => Some((y, read_records(section, pos, y).0)),
            _ => None,
        })
        .flat_map(move |(y, records)| {
            records
                .into_iter()
                .map(move |(cell, record)| (position(pos, y, cell), record))
        })
}

fn is_true(tag: &Tag) -> bool {
    matches!(tag, Tag::Byte(value) if *value != 0)
}

/// The records of a section of a file which are of its places and of a known type, and whether
/// that is all of them.
fn read_records(section: &Compound, pos: ChunkPos, y: i32) -> (Records, bool) {
    let mut records = Records::new();
    let Some(Tag::List(list)) = section.get("Records") else {
        return (records, false);
    };
    let mut sound = true;
    for entry in list {
        let read = || {
            let Tag::Compound(entry) = entry else {
                return None;
            };
            let Some(Tag::IntArray(at)) = entry.get("pos") else {
                return None;
            };
            let &[x, at_y, z] = at.as_slice() else {
                return None;
            };
            // A position of another section is none of this one's.
            if [x >> 4, at_y >> 4, z >> 4] != [pos.x, y, pos.z] {
                return None;
            }
            let Some(Tag::String(name)) = entry.get("type") else {
                return None;
            };
            let kind = PoiKind::from_name(&name.to_string_lossy())?;
            let free_tickets = match entry.get("free_tickets") {
                Some(&Tag::Int(free)) => free,
                _ => 0,
            };
            let record = PoiRecord { kind, free_tickets };
            Some((place([x, at_y, z]).1, record))
        };
        match read() {
            Some((cell, record)) => {
                records.insert(cell, record);
            }
            None => sound = false,
        }
    }
    (records, sound)
}

#[cfg(test)]
mod tests;
