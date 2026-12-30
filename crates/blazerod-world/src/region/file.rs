//! An `.mca` file: two header sectors (positions then timestamps), then the chunks.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::compression::{compress, decompress, is_known};
use super::disk::{self, Disk};
use super::{Compression, MAX_CHUNK_BYTES, corrupt, too_big};
use crate::{ChunkPos, Error};

const SECTOR: u64 = 4096;
const HEADER_SECTORS: u32 = 2;
const ENTRIES: usize = 1024;
/// From this number of sectors, the chunk goes into an `.mcc` file.
const EXTERNAL_SECTORS: usize = 256;
const EXTERNAL_FLAG: u8 = 0x80;

/// The entries and their dates.
type Header = ([u32; ENTRIES], [u32; ENTRIES]);

/// An open region file.
pub struct RegionFile {
    file: Disk,
    #[cfg(any(test, feature = "faults"))]
    path: PathBuf,
    external_dir: PathBuf,
    /// Identifier of the compression for writes.
    pub(super) compression: u8,
    sync: bool,
    /// Entries change in memory only, until [`Self::publish`].
    held: bool,
    /// What the header on disk holds, while the entries in memory are ahead of it.
    on_disk: Option<Box<Header>>,
    /// Written since the last [`Self::flush`].
    unflushed: bool,
    /// The next [`Self::flush`] makes the sectors of [`Self::reserved`] free.
    freed: bool,
    /// Opened read-only: nothing is written, not even on close.
    read_only: bool,
    /// The header is truncated or points to impossible sectors: these entries are considered
    /// absent.
    damaged: bool,
    /// Number of the first sector (3 bytes) and sector count (1 byte).
    offsets: [u32; ENTRIES],
    /// Seconds since the Unix epoch.
    timestamps: [u32; ENTRIES],
    /// New slots that the on-disk header may point to, after a failure to write it; freed by the
    /// next successful write.
    reserved: Vec<u32>,
    #[cfg(test)]
    pub(super) faults: Faults,
}

/// Failures simulated by tests.
#[cfg(test)]
#[derive(Default)]
pub(super) struct Faults {
    /// Disk operations that still succeed, then quarters written of the one that fails.
    pub cut: Option<(usize, usize)>,
    /// System error code returned when reading the metadata of an `.mcc`.
    pub metadata_error: Option<i32>,
    /// System error code returned when opening an `.mcc`.
    pub open_error: Option<i32>,
    /// Overrides the threshold of 256 sectors.
    pub external_sectors: Option<usize>,
    /// Overrides [`MAX_CHUNK_BYTES`] on reading.
    pub max_bytes: Option<usize>,
    /// The waits for the disk that `sync` asked for.
    pub syncs: usize,
}

fn index(pos: ChunkPos) -> usize {
    (pos.x & 31) as usize + (pos.z & 31) as usize * 32
}

fn split(offset: u32) -> (u32, u32) {
    (offset >> 8, offset & 0xff)
}

fn now() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as u32)
}

impl RegionFile {
    /// Opens or creates `path`. External chunks are in `external_dir`, which must exist. `sync`
    /// (`sync-chunk-writes`) waits for the disk after each write.
    pub fn open(
        path: &Path,
        external_dir: &Path,
        compression: Compression,
        sync: bool,
    ) -> io::Result<Self> {
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        Self::with(path, external_dir, compression, sync, &options)
    }

    /// Opens an existing file for reading: it is never modified.
    pub fn open_read_only(path: &Path, external_dir: &Path) -> io::Result<Self> {
        let mut file = OpenOptions::new();
        file.read(true);
        let mut region = Self::with(path, external_dir, Compression::Deflate, false, &file)?;
        region.read_only = true;
        Ok(region)
    }

    fn with(
        path: &Path,
        external_dir: &Path,
        compression: Compression,
        sync: bool,
        options: &OpenOptions,
    ) -> io::Result<Self> {
        let mut file = disk::open(options, path)?;
        let size = file.metadata()?.len();
        // A truncated header is padded with zeros.
        let mut header = Vec::with_capacity(2 * SECTOR as usize);
        (&mut file).take(2 * SECTOR).read_to_end(&mut header)?;
        // Same warnings as the `RegionFile` constructor.
        let name = path.display();
        let mut damaged = !header.is_empty() && header.len() < 2 * SECTOR as usize;
        if damaged {
            log::warn!("Region file {name} has truncated header: {}", header.len());
        }
        header.resize(2 * SECTOR as usize, 0);
        let mut words = header
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&word| u32::from_be_bytes(word));
        let mut offsets = [0; ENTRIES];
        let mut timestamps = [0; ENTRIES];
        for slot in offsets.iter_mut().chain(&mut timestamps) {
            *slot = words.next().unwrap_or(0);
        }
        // Impossible entries are erased, as in vanilla.
        for (i, offset) in offsets.iter_mut().enumerate() {
            if *offset == 0 {
                continue;
            }
            let (sector, count) = split(*offset);
            if sector < HEADER_SECTORS {
                log::warn!(
                    "Region file {name} has invalid sector at index: {i}; sector {sector} overlaps with header"
                );
            } else if count == 0 {
                log::warn!(
                    "Region file {name} has an invalid sector at index: {i}; size has to be > 0"
                );
            } else if u64::from(sector) * SECTOR > size {
                log::warn!(
                    "Region file {name} has an invalid sector at index: {i}; sector {sector} is out of bounds"
                );
            } else {
                continue;
            }
            *offset = 0;
            damaged = true;
        }
        Ok(Self {
            file,
            #[cfg(any(test, feature = "faults"))]
            path: path.to_path_buf(),
            external_dir: external_dir.to_path_buf(),
            compression: compression.id(),
            sync,
            held: false,
            on_disk: None,
            // What an earlier process wrote may not be on disk yet.
            unflushed: true,
            freed: false,
            read_only: false,
            damaged,
            offsets,
            timestamps,
            reserved: Vec::new(),
            #[cfg(test)]
            faults: Faults::default(),
        })
    }

    /// True if header entries were discarded on opening.
    pub fn is_damaged(&self) -> bool {
        self.damaged
    }

    /// True if the header points to this chunk (`RegionFile.hasChunk`).
    pub fn has_chunk(&self, pos: ChunkPos) -> bool {
        self.offsets[index(pos)] != 0
    }

    /// Date of the last write or deletion, in Unix seconds.
    pub fn timestamp(&self, pos: ChunkPos) -> u32 {
        self.timestamps[index(pos)]
    }

    fn external_path(&self, pos: ChunkPos) -> PathBuf {
        self.external_dir.join(format!("c.{}.{}.mcc", pos.x, pos.z))
    }

    /// NBT bytes of the chunk, or `None` if absent.
    pub fn read(&mut self, pos: ChunkPos) -> Result<Option<Vec<u8>>, Error> {
        let read = self.read_entry(pos);
        // Only `Corrupt` lets the caller regenerate the chunk: the loss must be visible.
        if let Err(Error::Corrupt(message)) = &read {
            let folder = self.external_dir.display();
            log::error!(
                "Chunk [{}, {}] of {folder} is corrupt: {message}",
                pos.x,
                pos.z
            );
        }
        read
    }

    fn read_entry(&mut self, pos: ChunkPos) -> Result<Option<Vec<u8>>, Error> {
        let (sector, count) = split(self.offsets[index(pos)]);
        if sector == 0 {
            return Ok(None);
        }
        self.file
            .seek(SeekFrom::Start(u64::from(sector) * SECTOR))?;
        let mut data = Vec::new();
        (&mut self.file)
            .take(u64::from(count) * SECTOR)
            .read_to_end(&mut data)?;
        let Some((&[a, b, c, d, id], rest)) = data.split_first_chunk::<5>() else {
            return Err(corrupt("truncated chunk header"));
        };
        let length = i32::from_be_bytes([a, b, c, d]);
        if length == 0 {
            return Err(corrupt("sectors allocated without a stream"));
        }
        if id & EXTERNAL_FLAG != 0 {
            if length != 1 {
                log::warn!("Chunk has both internal and external streams");
            }
            let stream = self.read_external(pos)?;
            return decompress(id & !EXTERNAL_FLAG, &stream, self.max_bytes()).map(Some);
        }
        let stream = usize::try_from(i64::from(length) - 1)
            .ok()
            .and_then(|length| rest.get(..length))
            .ok_or_else(|| corrupt(format!("wrong chunk length: {length}")))?;
        decompress(id, stream, self.max_bytes()).map(Some)
    }

    /// Size beyond which a chunk is not read.
    pub(super) fn max_bytes(&self) -> usize {
        let limit = MAX_CHUNK_BYTES;
        #[cfg(test)]
        let limit = self.faults.max_bytes.unwrap_or(limit);
        limit
    }

    /// As in vanilla, only a missing `.mcc` or one that is not a file makes the chunk unreadable;
    /// any other failure is an I/O error.
    fn read_external(&self, pos: ChunkPos) -> Result<Vec<u8>, Error> {
        let path = self.external_path(pos);
        let metadata = fs::metadata(&path);
        #[cfg(test)]
        let metadata = match self.faults.metadata_error {
            Some(code) => Err(io::Error::from_raw_os_error(code)),
            None => metadata,
        };
        let size = match metadata {
            Ok(metadata) if metadata.is_file() => metadata.len(),
            Ok(_) => return Err(corrupt("the .mcc is not a file")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(corrupt("missing .mcc file"));
            }
            Err(e) => return Err(e.into()),
        };
        if size > self.max_bytes() as u64 {
            return Err(too_big());
        }
        let file = File::open(&path);
        #[cfg(test)]
        let file = match self.faults.open_error {
            Some(code) => Err(io::Error::from_raw_os_error(code)),
            None => file,
        };
        let mut stream = Vec::new();
        file?.read_to_end(&mut stream)?;
        Ok(stream)
    }

    /// Compression of the old entry if it is external and readable.
    fn external_compression(&mut self, pos: ChunkPos) -> io::Result<Option<u8>> {
        let (sector, _) = split(self.offsets[index(pos)]);
        if sector == 0 {
            return Ok(None);
        }
        self.file
            .seek(SeekFrom::Start(u64::from(sector) * SECTOR))?;
        let mut header = Vec::with_capacity(5);
        (&mut self.file).take(5).read_to_end(&mut header)?;
        Ok(header
            .get(4)
            .filter(|&&id| id & EXTERNAL_FLAG != 0 && is_known(id & !EXTERNAL_FLAG))
            .map(|&id| id & !EXTERNAL_FLAG))
    }

    /// In tests, makes the chosen operation fail; a write is then partially done.
    #[cfg(test)]
    fn fault(&mut self) -> Result<(), usize> {
        match &mut self.faults.cut {
            Some((0, part)) => Err(*part),
            Some((left, _)) => {
                *left -= 1;
                Ok(())
            }
            None => Ok(()),
        }
    }

    /// Cut point before an operation that writes no bytes.
    fn step(&mut self) -> io::Result<()> {
        #[cfg(test)]
        if self.fault().is_err() {
            return Err(io::Error::other("simulated cut"));
        }
        Ok(())
    }

    /// Waits until the content of the file is on disk.
    fn sync_data(&mut self) -> io::Result<()> {
        #[cfg(any(test, feature = "faults"))]
        super::faults::check(&self.path, super::faults::Step::Flush)?;
        self.file.sync_data()?;
        self.unflushed = false;
        #[cfg(test)]
        {
            self.faults.syncs += 1;
        }
        Ok(())
    }

    /// A write into the file, waited for on disk if `sync`.
    fn write_at(&mut self, position: u64, bytes: &[u8]) -> io::Result<()> {
        self.file.seek(SeekFrom::Start(position))?;
        #[cfg(test)]
        if let Err(part) = self.fault() {
            self.file.write_all(&bytes[..bytes.len() * part / 4])?;
            return Err(io::Error::other("simulated cut"));
        }
        #[cfg(any(test, feature = "faults"))]
        {
            use super::faults::{Step, check};
            let step = if position == 0 {
                Step::Header
            } else {
                Step::Data
            };
            check(&self.path, step)?;
        }
        self.unflushed = true;
        self.file.write_all(bytes)?;
        if self.sync && !self.held {
            self.sync_data()?;
        }
        Ok(())
    }

    /// First free slot large enough (`RegionBitmap.allocate`). The slots are deduced from the
    /// header: overlapping entries therefore never free the sectors of another chunk.
    fn allocate(&self, count: u32) -> io::Result<u32> {
        let mut used: Vec<(u32, u32)> = self
            .offsets
            .iter()
            .chain(&self.reserved)
            .filter(|&&offset| offset != 0)
            .map(|&offset| split(offset))
            .collect();
        used.sort_unstable();
        let mut free = HEADER_SECTORS;
        for (sector, length) in used {
            if sector >= free + count {
                break;
            }
            free = free.max(sector + length);
        }
        if free >= 1 << 24 {
            return Err(io::Error::other("region file full"));
        }
        Ok(free)
    }

    fn header(&self) -> Vec<u8> {
        self.offsets
            .iter()
            .chain(&self.timestamps)
            .flat_map(|word| word.to_be_bytes())
            .collect()
    }

    /// The writes which follow change the entries in memory only: the header on disk, and
    /// what it points to, stay until [`Self::publish`].
    pub(super) fn hold(&mut self) {
        self.held = true;
    }

    /// [`Self::publish`] of one file alone, waiting for the disk as it must.
    fn publish_now(&mut self) -> io::Result<()> {
        if self.on_disk.is_none() {
            self.held = false;
            return Ok(());
        }
        if self.sync
            && let Err(error) = self.sync_data()
        {
            self.discard();
            return Err(error);
        }
        self.publish()?;
        if self.sync {
            self.flush()?;
        }
        Ok(())
    }

    /// Writes the header of what was held, without waiting for the disk. A caller which
    /// syncs has waited for the chunks first, and waits for the header after. The file
    /// is no longer held, whatever happens: a header which cannot be written takes the
    /// entries back to the ones of before.
    pub(super) fn publish(&mut self) -> io::Result<()> {
        if self.on_disk.is_some() {
            // Held until the header is written: it is waited for by the caller.
            self.held = true;
            let header = self.header();
            if let Err(error) = self.write_at(0, &header) {
                self.discard();
                return Err(error);
            }
            self.on_disk = None;
            // Without `sync` nothing waits: the old sectors are free now.
            if self.sync {
                self.freed = true;
            } else {
                self.reserved.clear();
            }
        }
        self.held = false;
        Ok(())
    }

    /// Drops what was held: the entries are those of the header on disk again. A header
    /// half written may point to the new sectors, so they stay reserved until the next
    /// header.
    pub(super) fn discard(&mut self) {
        self.held = false;
        if let Some(old) = self.on_disk.take() {
            let (offsets, timestamps) = *old;
            let new = std::mem::replace(&mut self.offsets, offsets);
            self.timestamps = timestamps;
            let moved = new.into_iter().zip(offsets);
            let moved = moved.filter(|&(new, old)| new != old && new != 0);
            self.reserved.extend(moved.map(|(new, _)| new));
            self.freed = false;
        }
    }

    /// Changes a chunk's entry and writes the header. On failure, the in-memory entry goes back to
    /// the old one.
    fn commit(&mut self, pos: ChunkPos, offset: u32) -> io::Result<()> {
        let i = index(pos);
        if self.held {
            self.on_disk
                .get_or_insert_with(|| Box::new((self.offsets, self.timestamps)));
        }
        let old = std::mem::replace(&mut self.offsets[i], offset);
        let old_time = std::mem::replace(&mut self.timestamps[i], now());
        if self.held {
            // The header on disk may still point to the old sectors.
            if old != 0 {
                self.reserved.push(old);
            }
            return Ok(());
        }
        let written = self.write_at(0, &self.header());
        if written.is_ok() {
            self.reserved.clear();
        } else {
            self.offsets[i] = old;
            self.timestamps[i] = old_time;
            self.reserved.push(offset);
        }
        written
    }

    /// The record of a chunk: length, compression identifier, stream.
    fn record(id: u8, nbt: &[u8]) -> io::Result<Vec<u8>> {
        let mut record = vec![0, 0, 0, 0, id];
        compress(id, nbt, &mut record)?;
        let length = (record.len() - 4) as u32;
        record[..4].copy_from_slice(&length.to_be_bytes());
        Ok(record)
    }

    fn needs_external(&self, record: &[u8]) -> bool {
        let limit = EXTERNAL_SECTORS;
        #[cfg(test)]
        let limit = self.faults.external_sectors.unwrap_or(limit);
        record.len().div_ceil(SECTOR as usize) >= limit
    }

    /// Writes a chunk into free sectors then points the header to it: the old version stays
    /// readable until then.
    pub fn write(&mut self, pos: ChunkPos, nbt: &[u8]) -> io::Result<()> {
        let packed = Self::pack_as(self.compression, nbt)?;
        self.write_packed(pos, nbt, packed)
    }

    /// The compression [`Self::write`] does before it touches the file.
    pub(super) fn pack_as(id: u8, nbt: &[u8]) -> io::Result<Vec<u8>> {
        if nbt.len() > MAX_CHUNK_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "chunk too large",
            ));
        }
        Self::record(id, nbt)
    }

    /// [`Self::write`] of `nbt`, already packed with the compression of this file.
    pub(super) fn write_packed(
        &mut self,
        pos: ChunkPos,
        nbt: &[u8],
        mut record: Vec<u8>,
    ) -> io::Result<()> {
        let mut id = self.compression;
        // Replacing an `.mcc` is only safe if the old stub knows how to read the new one: its
        // compression must be kept, even if the configuration changed. Vanilla does not do this.
        if self.needs_external(&record)
            && let Some(old) = self.external_compression(pos)?
            && old != id
        {
            id = old;
            record = Self::record(id, nbt)?;
        }

        // `read` rejects an `.mcc` beyond the limit, which compression can exceed.
        if record.len() - 5 > MAX_CHUNK_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "chunk too large once compressed",
            ));
        }
        let external = self.needs_external(&record);
        // The order of an `.mcc`, its stub and the header is its own: written or removed while
        // the header on disk is behind, it could leave a chunk without what it points to.
        if self.held && (external || self.external_path(pos).try_exists()?) {
            self.publish_now()?;
        }
        let count = if external {
            1
        } else {
            record.len().div_ceil(SECTOR as usize) as u32
        };
        let sector = self.allocate(count)?;
        let position = u64::from(sector) * SECTOR;
        if external {
            log::warn!(
                "Saving oversized chunk [{}, {}] ({} bytes) to external file {}",
                pos.x,
                pos.z,
                record.len(),
                self.external_path(pos).display()
            );
            self.write_at(position, &[0, 0, 0, 1, id | EXTERNAL_FLAG])?;
            // Vanilla renames the `.mcc` after the header: a cut between the two loses a chunk that
            // was internal until then. Renaming it before leaves either the old version or the new
            // one, since the old external stub has the same compression.
            self.replace_external(pos, &record[5..])?;
        } else {
            self.write_at(position, &record)?;
        }
        self.commit(pos, sector << 8 | count)?;
        if !external {
            self.remove_external(pos)?;
        }
        Ok(())
    }

    fn remove_external(&mut self, pos: ChunkPos) -> io::Result<()> {
        self.step()?;
        match disk::remove_file(self.external_path(pos)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    fn replace_external(&mut self, pos: ChunkPos, stream: &[u8]) -> io::Result<()> {
        let path = self.external_path(pos);
        let temporary = path.with_extension("mcc.tmp");
        let mut file = disk::create(&temporary)?;
        #[cfg(test)]
        if let Err(part) = self.fault() {
            file.write_all(&stream[..stream.len() * part / 4])?;
            return Err(io::Error::other("simulated cut"));
        }
        file.write_all(stream)?;
        if self.sync {
            file.sync_data()?;
            #[cfg(test)]
            {
                self.faults.syncs += 1;
            }
        }
        drop(file);
        self.step()?;
        disk::rename(&temporary, &path)?;
        // The rename must be on disk before the header. Windows does not allow waiting on a
        // directory.
        #[cfg(unix)]
        if self.sync {
            File::open(&self.external_dir)?.sync_all()?;
        }
        Ok(())
    }

    /// Deletes a chunk. Without effect if absent.
    pub fn remove(&mut self, pos: ChunkPos) -> io::Result<()> {
        if !self.has_chunk(pos) {
            return Ok(());
        }
        // Its `.mcc` must not go before the header stops pointing to it.
        if self.held {
            self.publish_now()?;
        }
        self.commit(pos, 0)?;
        self.remove_external(pos)
    }

    /// Waits until what was written is on disk; nothing to do for a file left alone.
    pub fn flush(&mut self) -> io::Result<()> {
        if self.unflushed {
            self.sync_data()?;
        }
        if self.on_disk.is_none() && std::mem::take(&mut self.freed) {
            self.reserved.clear();
        }
        Ok(())
    }

    /// Pads the last sector, syncs and closes.
    pub fn close(mut self) -> io::Result<()> {
        if self.read_only {
            return Ok(());
        }
        self.publish_now()?;
        let size = self.file.metadata()?.len();
        let padded = size.next_multiple_of(SECTOR);
        if size != padded {
            self.file.seek(SeekFrom::Start(padded - 1))?;
            self.file.write_all(&[0])?;
        }
        self.file.sync_all()
    }
}
