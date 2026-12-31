//! Compressed NBT on disk and safe replacement (`NbtIo`, `Util.safeReplaceOrMoveFile`).

use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use blazerod_nbt::{Compound, read_named, write_named};
use flate2::{Compression, read::MultiGzDecoder, write::GzEncoder};

use super::Error;
use crate::region::MAX_CHUNK_BYTES;

/// `NbtIo.readCompressed`.
pub(super) fn read_gzip(path: &Path, quota: u64) -> Result<Compound, Error> {
    decode_gzip(&fs::read(path)?, quota)
}

/// `SavedDataStorage.readTagFromDisk`: gzip or raw NBT depending on the first two bytes.
pub(super) fn read_maybe_gzip(path: &Path) -> Result<Compound, Error> {
    let bytes = fs::read(path)?;
    if bytes.starts_with(&[0x1f, 0x8b]) {
        decode_gzip(&bytes, u64::MAX)
    } else {
        parse(&bytes, u64::MAX)
    }
}

fn decode_gzip(bytes: &[u8], quota: u64) -> Result<Compound, Error> {
    let limit = quota.min(max_bytes());
    let mut data = Vec::new();
    let end = MultiGzDecoder::new(bytes)
        .take(limit)
        .read_to_end(&mut data);
    // Vanilla stops at the end of the NBT without reading the end of the gzip stream: a missing or
    // wrong checksum only matters if the NBT itself is incomplete.
    parse(&data, quota).map_err(|error| match end {
        // Vanilla has no such limit: do not take the file for corrupted.
        Ok(_) if quota > limit && data.len() as u64 == limit => {
            Error::Unsupported(format!("more than {limit} decompressed bytes"))
        }
        Ok(_) => error,
        Err(stream) => Error::Corrupt(stream.to_string()),
    })
}

/// Decompressed size beyond which a file is rejected.
#[cfg(not(test))]
fn max_bytes() -> u64 {
    MAX_CHUNK_BYTES as u64
}

#[cfg(test)]
thread_local! {
    pub(super) static MAX_BYTES: std::cell::Cell<u64> =
        const { std::cell::Cell::new(MAX_CHUNK_BYTES as u64) };
}

#[cfg(test)]
fn max_bytes() -> u64 {
    MAX_BYTES.get()
}

fn parse(data: &[u8], quota: u64) -> Result<Compound, Error> {
    read_named(data, quota)
        .map(|(root, _)| root)
        .map_err(|error| Error::Corrupt(format!("invalid NBT ({error:?})")))
}

/// Writes `root` to a temporary file then puts it in place of `target`. A failure deletes that
/// temporary file, and only it.
pub(super) fn save(
    directory: &Path,
    prefix: &str,
    root: &Compound,
    target: &Path,
    backup: Option<&Path>,
) -> Result<(), Error> {
    let mut nbt = Vec::new();
    write_named(root, &mut nbt);
    let write = |file: &File| compress(file, &nbt);
    save_with(directory, prefix, ".dat", target, backup, write)
}

/// The same for any content, which `write` must sync before it returns.
pub(super) fn save_with(
    directory: &Path,
    prefix: &str,
    suffix: &str,
    target: &Path,
    backup: Option<&Path>,
    write: impl FnOnce(&File) -> io::Result<()>,
) -> Result<(), Error> {
    let temporary = write_temporary(directory, prefix, suffix, write)?;
    let replaced = replace(target, &temporary, backup, true);
    if replaced.is_err() {
        // The replacement error takes precedence over that of the cleanup.
        let _ = fs::remove_file(&temporary);
    }
    Ok(replaced?)
}

/// Writes `<prefix><random><suffix>` (`Files.createTempFile`, then `writeCompressed` for NBT).
fn write_temporary(
    directory: &Path,
    prefix: &str,
    suffix: &str,
    write: impl FnOnce(&File) -> io::Result<()>,
) -> io::Result<PathBuf> {
    let (path, file) = loop {
        let random = RandomState::new().hash_one(prefix);
        let path = directory.join(format!("{prefix}{random}{suffix}"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => break (path, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    };
    let written = write(&file);
    drop(file);
    if let Err(error) = written {
        // The write error takes precedence over that of the cleanup.
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

fn compress(file: &File, nbt: &[u8]) -> io::Result<()> {
    let mut encoder = GzEncoder::new(file, Compression::default());
    encoder.write_all(nbt)?;
    encoder.finish()?.sync_all()
}

/// `safeReplaceOrMoveFile`: `target` becomes `backup` if there is one, then `new` becomes `target`.
/// Unlike vanilla, nothing is deleted in advance: each rename replaces its destination, which
/// therefore stays whole if it fails. `rollback` is the inverse of `noRollback`.
///
/// As in vanilla, only the backup exists between the two renames, and if the last one fails, the
/// rollback restores `target` but the old `backup` is lost: a complete version always remains.
pub(super) fn replace(
    target: &Path,
    new: &Path,
    backup: Option<&Path>,
    rollback: bool,
) -> io::Result<()> {
    let moved = match backup {
        Some(backup) if target.try_exists()? => {
            interruption()?;
            retry(|| fs::rename(target, backup))?;
            Some(backup)
        }
        _ => None,
    };
    let renamed = interruption().and_then(|()| retry(|| fs::rename(new, target)));
    if renamed.is_err()
        && rollback
        && let Some(backup) = moved
    {
        // The rename error takes precedence; `backup` stays readable if this rollback fails too.
        let _ = interruption().and_then(|()| retry(|| fs::rename(backup, target)));
    }
    renamed
}

/// Ten attempts, like `runWithRetries`: an antivirus can hold a file for a moment.
fn retry(mut operation: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    for _ in 1..10 {
        if operation().is_ok() {
            return Ok(());
        }
    }
    operation()
}

#[cfg(not(test))]
fn interruption() -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
thread_local! {
    /// Steps to let through, then `true` for the process stopping (everything then fails) or
    /// `false` for the failure of the next step only.
    pub(super) static FAULT: std::cell::Cell<Option<(usize, bool)>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn interruption() -> io::Result<()> {
    FAULT.with(|fault| match fault.get() {
        Some((0, stop)) => {
            if !stop {
                fault.set(None);
            }
            Err(io::Error::other("interrupted"))
        }
        next => {
            fault.set(next.map(|(steps, stop)| (steps - 1, stop)));
            Ok(())
        }
    })
}
