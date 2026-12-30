//! Chunks written as one (#599). A decoration changes up to nine chunks, and a kill between
//! two of their writes would leave it half done, or have it run twice.
//!
//! Their new content goes to a journal file first, with what each chunk held on disk, then
//! to the region files, then the journal is removed. A start which finds a whole journal
//! finishes its writes, but only if every chunk in it still holds what it held, or already
//! the new content: otherwise something else has written the world since (vanilla, a tool,
//! a copy put back), and the journal is set aside. So nothing newer is ever written over.
//! Where what a write replaces cannot be told (a damaged region file, an unreadable chunk),
//! the files are copied first.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use twox_hash::XxHash64;

use super::{MAX_CHUNK_BYTES, RegionStorage, disk};
use crate::{ChunkPos, Error};

/// The name of the journal, beside the `region` folder.
pub const NAME: &str = "blazerod-generation.journal";

const MAGIC: &[u8] = b"BlazerodMC journal 1\n";

/// What a chunk holds on disk: a hash of its NBT and its length.
type Held = [u8; 12];

/// The largest chunk a journal takes: a region file must still accept it once compressed,
/// which may make it a little longer. Small in tests, which cannot write 500 MiB.
const LARGEST: usize = if cfg!(test) {
    1 << 16
} else {
    MAX_CHUNK_BYTES - (1 << 20)
};

const ABSENT: Held = [0; 12];
/// Present and unreadable: writing over it loses nothing which could be read.
const UNREADABLE: Held = [0xff; 12];
/// Of an unknown compression, or too large to be read: never written over.
const FOREIGN: Held = [0xfe; 12];

fn checksum(bytes: &[u8]) -> u64 {
    XxHash64::oneshot(0, bytes)
}

fn hash(nbt: &[u8]) -> Held {
    let mut held = [0; 12];
    held[..8].copy_from_slice(&checksum(nbt).to_le_bytes());
    held[8..].copy_from_slice(&(nbt.len() as u32).to_le_bytes());
    held
}

fn held(regions: &mut RegionStorage, pos: ChunkPos) -> io::Result<Held> {
    Ok(match regions.read(pos) {
        Ok(Some(nbt)) => hash(&nbt),
        Ok(None) => ABSENT,
        Err(Error::Io(error)) => return Err(error),
        Err(Error::Corrupt(_)) => UNREADABLE,
        Err(_) => FOREIGN,
    })
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn refused(why: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why)
}

/// Puts `chunks`, the NBT of each, in the journal at `path`, before they are written.
/// `sync` waits for the disk. Returns the bytes written.
///
/// Refused, and nothing recorded: two chunks at one position, a chunk too large, one whose
/// content on disk cannot be judged, and a journal already there with a chunk which is not
/// among `chunks`. An error leaves no journal where there was none.
///
/// Then the caller writes the chunks, flushes the region files if it syncs, and calls
/// [`done`]. Until then it writes nothing else to these chunks. If a write fails, it may
/// record them again, with what else it likes, the new journal taking the place of the
/// old one; or give the group up with [`done`].
pub fn record(
    path: &Path,
    regions: &mut RegionStorage,
    chunks: &[(ChunkPos, Vec<u8>)],
    sync: bool,
) -> io::Result<usize> {
    #[cfg(any(test, feature = "faults"))]
    fault(path, super::faults::Step::Journal)?;
    let mut positions = HashSet::new();
    let mut bytes = MAGIC.to_vec();
    let length = |length: usize| u32::try_from(length).map_err(io::Error::other);
    bytes.extend(length(chunks.len())?.to_le_bytes());
    for (pos, nbt) in chunks {
        let at = format!("chunk [{}, {}]", pos.x, pos.z);
        if !positions.insert(*pos) {
            return Err(refused(format!("{at} is there twice")));
        }
        if nbt.len() > LARGEST {
            return Err(refused(format!("{at} is too large")));
        }
        let before = held(regions, *pos)?;
        if before == FOREIGN {
            return Err(refused(format!("{at} on disk cannot be judged")));
        }
        bytes.extend(pos.x.to_le_bytes());
        bytes.extend(pos.z.to_le_bytes());
        bytes.extend(before);
        bytes.extend(length(nbt.len())?.to_le_bytes());
        bytes.extend(nbt);
    }
    bytes.extend(checksum(&bytes).to_le_bytes());
    if forgets(path, &positions)? {
        let why = "the journal already there holds other chunks";
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, why));
    }
    let replaces = path.try_exists()?;
    // Under another name until it is whole: what is left of a cut one is no journal.
    let unfinished = beside(path, ".tmp");
    let mut file = disk::create(&unfinished)?;
    file.write_all(&bytes)?;
    if sync {
        file.sync_all()?;
    }
    drop(file);
    disk::rename(&unfinished, path)?;
    // Where a folder can be opened, the new name is made to last too.
    if sync
        && cfg!(unix)
        && let Some(folder) = path.parent()
    {
        let synced = File::open(folder).and_then(|folder| folder.sync_all());
        settle(path, replaces, synced)?;
    }
    Ok(bytes.len())
}

/// Whether replacing the journal at `path` would forget one of its chunks, or what a
/// damaged one holds.
fn forgets(path: &Path, positions: &HashSet<ChunkPos>) -> io::Result<bool> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let held = |entry: &Entry| positions.contains(&entry.pos);
    Ok(!parse(&bytes).is_some_and(|entries| entries.iter().all(held)))
}

/// What follows the folder's sync. A new journal which may not last goes, so that an error
/// of [`record`] leaves none. One which replaced another stays: it is all there is of a
/// group which may be half written, and holds all that the other did.
fn settle(path: &Path, replaces: bool, synced: io::Result<()>) -> io::Result<()> {
    if synced.is_err()
        && !replaces
        && let Err(error) = disk::remove_file(path)
    {
        log::error!("The journal {} cannot be removed: {error}", path.display());
    }
    synced
}

/// The chunks of the journal are written: it is no longer needed.
pub fn done(path: &Path) -> io::Result<()> {
    #[cfg(any(test, feature = "faults"))]
    fault(path, super::faults::Step::Removal)?;
    disk::remove_file(path)
}

#[cfg(any(test, feature = "faults"))]
fn fault(journal: &Path, step: super::faults::Step) -> io::Result<()> {
    super::faults::check(journal.parent().unwrap_or(journal), step)
}

/// What a journal left by the last run was.
#[derive(Debug, PartialEq, Eq)]
pub enum Recovery {
    Nothing,
    /// Its writes are finished; how many chunks it held.
    Replayed(usize),
    /// Kept under this name, and nothing written.
    SetAside(PathBuf, String),
}

struct Entry<'a> {
    pos: ChunkPos,
    before: Held,
    nbt: &'a [u8],
}

fn parse(bytes: &[u8]) -> Option<Vec<Entry<'_>>> {
    let (body, sum) = bytes.split_at_checked(bytes.len().checked_sub(8)?)?;
    if checksum(body).to_le_bytes() != sum {
        return None;
    }
    let mut rest = body.strip_prefix(MAGIC)?;
    let mut take = |length: usize| {
        let (taken, left) = rest.split_at_checked(length)?;
        rest = left;
        Some(taken)
    };
    let number = |bytes: &[u8]| bytes.try_into().ok().map(u32::from_le_bytes);
    let count = number(take(4)?)?;
    let mut entries = Vec::new();
    for _ in 0..count {
        let x = number(take(4)?)?.cast_signed();
        let z = number(take(4)?)?.cast_signed();
        let before = take(12)?.try_into().ok()?;
        let length = number(take(4)?)? as usize;
        // Never written by `record`: each start would fail on it.
        if length > LARGEST {
            return None;
        }
        entries.push(Entry {
            pos: ChunkPos { x, z },
            before,
            nbt: take(length)?,
        });
    }
    rest.is_empty().then_some(entries)
}

/// Finishes the writes of the journal at `path`, if there is one, before any chunk is read.
/// An error leaves it in place.
///
/// `keep` copies a file, if it exists, before something which may be in it is lost.
pub fn recover(
    path: &Path,
    regions: &mut RegionStorage,
    mut keep: impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<Recovery> {
    // Never renamed: its chunks were not touched.
    match disk::remove_file(beside(path, ".tmp")) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Recovery::Nothing),
        Err(error) => return Err(error),
    };
    let entries = match parse(&bytes) {
        Some(entries) => entries,
        None => return set_aside(path, "it is damaged".to_owned()),
    };
    let mut left = Vec::new();
    for entry in &entries {
        let now = held(regions, entry.pos)?;
        if now == UNREADABLE || (now == entry.before && now != FOREIGN) {
            left.push((entry, now));
        } else if now != hash(entry.nbt) {
            let [x, z] = [entry.pos.x, entry.pos.z];
            let why = format!("chunk [{x}, {z}] has been written since");
            return set_aside(path, why);
        }
    }
    // All the copies before the first write.
    for (entry, now) in &left {
        let [region, external] = regions.files(entry.pos);
        // Writing drops the entries of the header which could not be read, of any chunk.
        let doubtful = *now == UNREADABLE || regions.check_damaged(entry.pos)?;
        if doubtful {
            keep(&region)?;
        }
        // Writing removes the `.mcc` of an absent chunk, which some header may have named.
        if doubtful || *now == ABSENT {
            keep(&external)?;
        }
    }
    for (entry, _) in left {
        regions.write(entry.pos, entry.nbt)?;
    }
    regions.flush()?;
    done(path)?;
    Ok(Recovery::Replayed(entries.len()))
}

fn set_aside(path: &Path, why: String) -> io::Result<Recovery> {
    let now = UNIX_EPOCH.elapsed().unwrap_or_default();
    let aside = beside(path, &format!(".set-aside_{}", now.as_millis()));
    disk::rename(path, &aside)?;
    log::warn!(
        "The journal of the chunks is not replayed, because {why}: nothing is written, and it \
         is kept as {}",
        aside.display()
    );
    Ok(Recovery::SetAside(aside, why))
}

#[cfg(test)]
mod tests;
