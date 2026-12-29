//! The points of interest of a chunk (`poi` files), which this server does not keep up to date.
//! It only marks the sections it changes as not valid: vanilla then reads their blocks again when
//! it loads the chunk (`PoiManager.checkConsistencyWithBlocks`, `PoiSection.refresh`).

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;

use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag, read_named, write_named};
use blazerod_world::chunk::Chunk;
use blazerod_world::region::{Compression, RegionStorage};
use blazerod_world::saved_chunk::read;
use blazerod_world::{ChunkPos, Error};

use super::super::{DIMENSION, keep_a_copy};

pub struct Pois {
    folder: PathBuf,
    files: RegionStorage,
    /// The region files already copied.
    copied: HashSet<(i32, i32)>,
    /// The region files whose failure is logged.
    failed: HashSet<(i32, i32)>,
}

impl Pois {
    pub fn new(folder: PathBuf, compression: Compression, sync: bool) -> Self {
        Self {
            files: RegionStorage::new(&folder, compression, sync),
            folder,
            copied: HashSet::new(),
            failed: HashSet::new(),
        }
    }

    /// Called before `chunk` replaces the one `regions` holds, so that a section is never left
    /// valid and wrong by a crash between the two writes. `replaces`: that one loses its blocks.
    ///
    /// A failure does not hold the chunk back, which matters more: it is returned once for each
    /// region file, and the sections of this chunk may stay valid and wrong.
    pub fn invalidate(
        &mut self,
        regions: &mut RegionStorage,
        chunk: &Chunk,
        replaces: bool,
    ) -> Option<io::Error> {
        let pos = chunk.pos();
        let error = self.mark_stored(regions, chunk, replaces).err()?;
        self.failed
            .insert((pos.x >> 5, pos.z >> 5))
            .then_some(error)
    }

    fn mark_stored(
        &mut self,
        regions: &mut RegionStorage,
        chunk: &Chunk,
        replaces: bool,
    ) -> io::Result<()> {
        let pos = chunk.pos();
        let Some(mut root) = stored(&mut self.files, pos)? else {
            return Ok(());
        };
        // What cannot be read counts as changed: vanilla builds the entries again.
        let before = stored(regions, pos).ok().flatten();
        let before = before.and_then(|root| read(&root, pos, &DIMENSION).ok());
        let before = before.as_ref().map(|saved| saved.chunk());
        if !mark(&mut root, before, chunk) {
            return Ok(());
        }
        // As for the region files: writing drops the entries which could not be read.
        let region = (pos.x >> 5, pos.z >> 5);
        if replaces || self.files.check_damaged(pos)? {
            if !self.copied.contains(&region) {
                let name = format!("r.{}.{}.mca", region.0, region.1);
                keep_a_copy(&self.folder.join(name))?;
                self.copied.insert(region);
            }
            keep_a_copy(&self.folder.join(format!("c.{}.{}.mcc", pos.x, pos.z)))?;
        }
        let mut nbt = Vec::new();
        write_named(&root, &mut nbt);
        self.files.write(pos, &nbt)
    }

    pub fn close(self) -> io::Result<()> {
        self.files.close()
    }
}

/// The NBT of a chunk in a region folder. None for what is absent or unreadable.
fn stored(regions: &mut RegionStorage, pos: ChunkPos) -> io::Result<Option<Compound>> {
    match regions.read(pos) {
        Ok(nbt) => Ok(nbt.and_then(|nbt| Some(read_named(&nbt, u64::MAX).ok()?.0))),
        Err(Error::Io(error)) => Err(error),
        Err(_) => Ok(None),
    }
}

/// Blocks with the same value give the same type of point of interest (`PoiTypes`): the types
/// which cover several blocks that turn into one another, and each other block by itself.
fn poi_of(block: Block) -> Block {
    match block {
        Block::WATER_CAULDRON | Block::LAVA_CAULDRON | Block::POWDER_SNOW_CAULDRON => {
            Block::CAULDRON
        }
        _ if block.name().ends_with("lightning_rod") => Block::LIGHTNING_ROD,
        _ => block,
    }
}

/// Marks not valid each section of `root` whose blocks differ from `before`, and removes the
/// entries of the positions which hold another type of point of interest: vanilla's rescan keeps
/// an entry it finds at the position of any point of interest, with its old type. As in play, an
/// entry, and its tickets, stays while the type is the same
/// (`ServerLevel.updatePOIOnBlockStateChange`). True if `root` changed. Sections outside the
/// dimension, which vanilla does not read, are left as they are.
fn mark(root: &mut Compound, before: Option<&Chunk>, after: &Chunk) -> bool {
    let Some(Tag::Compound(mut sections)) = root.get("Sections").cloned() else {
        return false;
    };
    let mut changed = false;
    let min_section = DIMENSION.min_y >> 4;
    // By the sections of the dimension, as vanilla reads them: the file may hold any key.
    for y in min_section..min_section + i32::from(DIMENSION.height / 16) {
        let key = y.to_string();
        let Some(Tag::Compound(section)) = sections.get(&key) else {
            continue;
        };
        let differs = before.is_none_or(|before| {
            (0..4096).any(|cell| {
                let (x, dy, z) = (cell & 15, cell >> 8, cell >> 4 & 15);
                let at = y * 16 + dy;
                before.block(x, at, z) != after.block(x, at, z)
            })
        });
        if !differs {
            continue;
        }
        let mut kept = Compound::new();
        for (name, value) in section
            .iter()
            .filter(|(name, _)| name.to_string_lossy() != "Valid")
        {
            kept.insert(name.clone(), value.clone());
        }
        if let (Some(before), Some(Tag::List(records))) = (before, section.get("Records")) {
            let pos = after.pos();
            let same_block = |record: &&Tag| {
                let Tag::Compound(record) = record else {
                    return true;
                };
                let Some(Tag::IntArray(at)) = record.get("pos") else {
                    return true;
                };
                let &[x, at_y, z] = at.as_slice() else {
                    return true;
                };
                // A position of another section is none of this one's.
                if [x >> 4, at_y >> 4, z >> 4] != [pos.x, y, pos.z] {
                    return true;
                }
                poi_of(before.block(x & 15, at_y, z & 15).block())
                    == poi_of(after.block(x & 15, at_y, z & 15).block())
            };
            let records = records.iter().filter(same_block).cloned().collect();
            kept.insert("Records", Tag::List(records));
        }
        changed |= kept != *section;
        sections.insert(key.as_str(), Tag::Compound(kept));
    }
    if changed {
        root.insert("Sections", Tag::Compound(sections));
    }
    changed
}
