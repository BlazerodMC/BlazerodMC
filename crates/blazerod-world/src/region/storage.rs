//! The region files of a directory (`region/`, `entities/` or `poi/`).

use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::PathBuf;

use super::{Compression, RegionFile};
use crate::{ChunkPos, Error};

/// Files kept open, absences included: `RegionFileStorage.MAX_CACHE_SIZE`.
const CACHE_SIZE: usize = 256;

/// Access to the chunks of a directory, with the same limit of open files as vanilla.
pub struct RegionStorage {
    folder: PathBuf,
    compression: Compression,
    sync: bool,
    /// See [`Self::hold`].
    held: bool,
    read_only: bool,
    /// Files kept open at most.
    capacity: usize,
    /// From most recently used to oldest. `None`: the file did not exist.
    pub(super) cache: VecDeque<((i32, i32), Option<RegionFile>)>,
}

impl RegionStorage {
    pub fn new(folder: impl Into<PathBuf>, compression: Compression, sync: bool) -> Self {
        Self {
            folder: folder.into(),
            compression,
            sync,
            held: false,
            read_only: false,
            capacity: CACHE_SIZE,
            cache: VecDeque::new(),
        }
    }

    /// The region file of `pos`, and the file a chunk too large for it goes to.
    pub(super) fn files(&self, pos: ChunkPos) -> [PathBuf; 2] {
        let region = format!("r.{}.{}.mca", pos.x >> 5, pos.z >> 5);
        let external = format!("c.{}.{}.mcc", pos.x, pos.z);
        [region, external].map(|name| self.folder.join(name))
    }

    /// Whether each write is waited for on disk.
    pub fn syncs(&self) -> bool {
        self.sync
    }

    /// Reads without creating or modifying anything: [`Self::write`] fails.
    pub fn read_only(folder: impl Into<PathBuf>) -> Self {
        Self {
            read_only: true,
            ..Self::new(folder, Compression::Deflate, false)
        }
    }

    /// The same access as one of `readers` of a directory, which keep vanilla's limit of
    /// open files between them.
    pub fn one_of(mut self, readers: usize) -> Self {
        self.capacity = (CACHE_SIZE / readers.max(1)).max(1);
        self
    }

    /// The chunk's file, at the head of the cache. Without `create`, a missing file stays missing.
    fn region(&mut self, pos: ChunkPos, create: bool) -> io::Result<Option<&mut RegionFile>> {
        let key = (pos.x >> 5, pos.z >> 5);
        let cached = self
            .cache
            .iter()
            .position(|(k, _)| *k == key)
            .and_then(|i| self.cache.remove(i));
        let region = match cached {
            Some((_, Some(region))) => Some(region),
            Some((_, None)) if !create => None,
            _ => {
                let path = self.folder.join(format!("r.{}.{}.mca", key.0, key.1));
                // Unlike `Files.isRegularFile`, a failure other than absence propagates: the file
                // may exist.
                let exists = match fs::metadata(&path) {
                    Ok(metadata) => metadata.is_file(),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => false,
                    Err(e) => return Err(e),
                };
                if self.read_only && create {
                    return Err(io::Error::from(io::ErrorKind::ReadOnlyFilesystem));
                } else if self.read_only && exists {
                    Some(RegionFile::open_read_only(&path, &self.folder)?)
                } else if create || exists {
                    fs::create_dir_all(&self.folder)?;
                    let mut region =
                        RegionFile::open(&path, &self.folder, self.compression, self.sync)?;
                    if self.held {
                        region.hold();
                    }
                    Some(region)
                } else {
                    None
                }
            }
        };
        self.cache.push_front((key, region));
        // A file closed in the middle of a batch would publish its part of it.
        while !self.held && self.cache.len() > self.capacity {
            if let Some((_, Some(evicted))) = self.cache.pop_back() {
                evicted.close()?;
            }
        }
        Ok(self
            .cache
            .front_mut()
            .and_then(|(_, region)| region.as_mut()))
    }

    /// NBT bytes of the chunk, or `None` if absent.
    pub fn read(&mut self, pos: ChunkPos) -> Result<Option<Vec<u8>>, Error> {
        match self.region(pos, false)? {
            Some(region) => region.read(pos),
            None => Ok(None),
        }
    }

    /// True if the chunk's file, already open, has discarded entries.
    pub fn is_damaged(&self, pos: ChunkPos) -> bool {
        let key = (pos.x >> 5, pos.z >> 5);
        let region = self.cache.iter().find(|(k, _)| *k == key);
        region
            .and_then(|(_, region)| region.as_ref())
            .is_some_and(RegionFile::is_damaged)
    }

    /// Like [`Self::is_damaged`], first opening the file if it exists.
    pub fn check_damaged(&mut self, pos: ChunkPos) -> io::Result<bool> {
        Ok(self
            .region(pos, false)?
            .is_some_and(|region| region.is_damaged()))
    }

    pub fn write(&mut self, pos: ChunkPos, nbt: &[u8]) -> io::Result<()> {
        match self.region(pos, true)? {
            Some(region) => region.write(pos, nbt),
            None => Err(io::Error::other("region file not open")),
        }
    }

    /// The compression a [`Self::write`] of `nbt` does, apart from the writing: it needs no
    /// file, so it can be done on other threads and before readers are held back.
    pub fn pack(compression: Compression, nbt: &[u8]) -> io::Result<Vec<u8>> {
        RegionFile::pack_as(compression.id(), nbt)
    }

    /// [`Self::write`] of `nbt`, given what [`Self::pack`] made of it with the compression
    /// of this storage.
    pub fn write_packed(&mut self, pos: ChunkPos, nbt: &[u8], packed: Vec<u8>) -> io::Result<()> {
        match self.region(pos, true)? {
            Some(region) => region.write_packed(pos, nbt, packed),
            None => Err(io::Error::other("region file not open")),
        }
    }

    pub fn remove(&mut self, pos: ChunkPos) -> io::Result<()> {
        match self.region(pos, false)? {
            Some(region) => region.remove(pos),
            None => Ok(()),
        }
    }

    /// The chunks present in all the files of the directory.
    pub fn chunks(&mut self) -> io::Result<Vec<ChunkPos>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut regions = Vec::new();
        for entry in entries {
            let name = entry?.file_name();
            regions.extend(name.to_str().and_then(region_coordinates));
        }
        regions.sort_unstable();
        let mut chunks = Vec::new();
        for (x, z) in regions {
            let first = ChunkPos {
                x: x << 5,
                z: z << 5,
            };
            if let Some(region) = self.region(first, false)? {
                let all = (0..32).flat_map(|dz| {
                    (0..32).map(move |dx| ChunkPos {
                        x: first.x + dx,
                        z: first.z + dz,
                    })
                });
                chunks.extend(all.filter(|&pos| region.has_chunk(pos)));
            }
        }
        Ok(chunks)
    }

    /// For a batch of writes which a journal covers: the headers on disk are left as they
    /// are until [`Self::publish`], so that a batch waits for the disk twice for each file
    /// and not twice for each chunk. Until then [`Self::read_only`] accesses read what
    /// was there before.
    pub fn hold(&mut self) {
        self.held = true;
        self.open().for_each(RegionFile::hold);
    }

    /// Whether what is written stays out of the headers for now.
    pub fn holds(&self) -> bool {
        self.held
    }

    /// Writes the headers of what was held, without waiting for the disk: a successful
    /// [`Self::flush`] before, so that no header points to a chunk which is not there,
    /// and one after. Nothing stays held, and each file is tried: one whose header
    /// cannot be written keeps its old entries. The first error is returned.
    pub fn publish(&mut self) -> io::Result<()> {
        self.held = false;
        self.open()
            .map(RegionFile::publish)
            .fold(Ok(()), Result::and)
    }

    /// Drops what was held: no header is written, the entries are those on disk again.
    pub fn discard(&mut self) {
        self.held = false;
        self.open().for_each(RegionFile::discard);
    }

    /// Waits until what was written is on disk. Each file is tried, and the first error
    /// is returned.
    pub fn flush(&mut self) -> io::Result<()> {
        self.open().map(RegionFile::flush).fold(Ok(()), Result::and)
    }

    fn open(&mut self) -> impl Iterator<Item = &mut RegionFile> {
        self.cache
            .iter_mut()
            .filter_map(|(_, region)| region.as_mut())
    }

    /// Closes all files, and returns the first error.
    pub fn close(self) -> io::Result<()> {
        self.cache
            .into_iter()
            .filter_map(|(_, region)| region)
            .map(RegionFile::close)
            .fold(Ok(()), Result::and)
    }
}

/// `r.<x>.<z>.mca`, with coordinates whose chunks fit in an `i32`.
fn region_coordinates(name: &str) -> Option<(i32, i32)> {
    let (x, z) = name
        .strip_prefix("r.")?
        .strip_suffix(".mca")?
        .split_once('.')?;
    let parse = |part: &str| {
        part.parse::<i32>()
            .ok()
            .filter(|v| (i32::MIN >> 5..=i32::MAX >> 5).contains(v))
    };
    Some((parse(x)?, parse(z)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_synced_storage_waits_for_the_disk_after_its_writes() {
        for sync in [false, true] {
            let name = format!("blazerod-world-sync-{}-{sync}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&folder);
            let mut storage = RegionStorage::new(&folder, Compression::default(), sync);
            let pos = ChunkPos { x: 0, z: 0 };
            // Waits: the chunk and its header. Too large for the region file, its own file too.
            for (length, expected) in [(64, 2), (2 << 20, 3)] {
                let mut state = 1_u64;
                let noise: Vec<u8> = (0..length)
                    .map(|_| {
                        state = state.wrapping_mul(6_364_136_223_846_793_005) + 1;
                        (state >> 56) as u8
                    })
                    .collect();
                let region = storage.region(pos, true).unwrap().unwrap();
                let before = region.faults.syncs;
                storage.write(pos, &noise).unwrap();
                let region = storage.region(pos, false).unwrap().unwrap();
                let waits = region.faults.syncs - before;
                assert_eq!(waits, if sync { expected } else { 0 }, "{length} bytes");
            }
            drop(storage);
            fs::remove_dir_all(folder).unwrap();
        }
    }
}
