//! The `poi` files: what the blocks of a chunk and its claims give (`PoiSection`). A section
//! whose entries change is written not valid before the chunk and valid after it, so that a
//! crash between the two has it read again (`PoiSection.refresh`).

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;

use blazerod_nbt::{Compound, read_named, write_named};
use blazerod_world::chunk::Chunk;
use blazerod_world::poi::ChunkPois;
use blazerod_world::region::{Compression, RegionStorage};
use blazerod_world::{ChunkPos, Error};

use super::super::keep_a_copy;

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

    /// Before the chunk is written. `replaces`: what its file holds loses its blocks. True if
    /// the file was written.
    pub fn before(&mut self, chunk: &Chunk, pois: &ChunkPois, replaces: bool) -> io::Result<bool> {
        self.write(chunk, pois, false, replaces)
    }

    /// Once the chunk is written: each section which says what the chunk does is valid.
    pub fn after(&mut self, chunk: &Chunk, pois: &ChunkPois) -> io::Result<bool> {
        self.write(chunk, pois, true, false)
    }

    /// Whether no failure of this region file has been told.
    pub fn first_failure(&mut self, pos: ChunkPos) -> bool {
        self.failed.insert((pos.x >> 5, pos.z >> 5))
    }

    fn write(
        &mut self,
        chunk: &Chunk,
        pois: &ChunkPois,
        valid: bool,
        replaces: bool,
    ) -> io::Result<bool> {
        let pos = chunk.pos();
        // What cannot be read is left as it is: vanilla cannot read it either.
        let mut root = match self.files.read(pos) {
            Ok(None) => Compound::new(),
            Ok(Some(nbt)) => match read_named(&nbt, u64::MAX) {
                Ok((root, _)) => root,
                Err(_) => return Ok(false),
            },
            Err(Error::Io(error)) => return Err(error),
            Err(_) => return Ok(false),
        };
        if !pois.write(chunk, &mut root, valid) {
            return Ok(false);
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
        self.files.write(pos, &nbt)?;
        Ok(true)
    }

    pub fn close(self) -> io::Result<()> {
        self.files.close()
    }
}
