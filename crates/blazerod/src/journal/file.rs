//! `logs/latest.log`, as log4j's `RollingRandomAccessFile` with its `OnStartup` and
//! `TimeBased` policies: archived to `yyyy-MM-dd-i.log.gz` when a server starts and at the
//! first line of a new day. The date is that of the lines, taken from the modification
//! time of a file left by a previous run.
//!
//! As in log4j, the archive is renamed at once and compressed on another thread. Two rules
//! make a stop, a kill or a second server at any point lose no line: no file is ever
//! replaced ([`move_new`]), and none is deleted before a complete copy of it exists (only
//! the oldest archives of a full day go, as in vanilla). Archives are only renamed, deleted
//! or compressed by the holder of `logs/.lock`, which the system releases when its process
//! dies: what is left unfinished then is safe to finish.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;
use std::{process, thread};

use chrono::{DateTime, Local, NaiveDate};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use log::Level;

use super::{Line, format_line, local_now};

/// `DefaultRolloverStrategy`'s `max`, which vanilla leaves at 7: archives kept per day.
const MAX_INDEX: u32 = 7;

/// Whether archives are being compressed.
#[derive(Default)]
pub(super) struct Compressing {
    running: Mutex<bool>,
    done: Condvar,
}

impl Compressing {
    fn set(&self, running: bool) {
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) = running;
        self.done.notify_all();
    }

    /// Whether the compression ended within `timeout`.
    pub(super) fn wait(&self, timeout: Duration) -> bool {
        let running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let (_running, result) = self
            .done
            .wait_timeout_while(running, timeout, |running| *running)
            .unwrap_or_else(PoisonError::into_inner);
        !result.timed_out()
    }
}

/// A file that may hold a lock, unlocked when dropped. Closing it is not enough on Unix:
/// a process being spawned shares it, and with it the lock, until its `exec`.
pub(super) struct Held(File);

impl Drop for Held {
    fn drop(&mut self) {
        // Errors where there is no lock to release.
        let _ = self.0.unlock();
    }
}

type Pack = Arc<dyn Fn(&Path) -> io::Result<()> + Send + Sync>;

pub(super) struct LogFile {
    folder: PathBuf,
    file: Option<Held>,
    /// The day of the lines in the file.
    day: NaiveDate,
    /// Whether it holds any: an empty file is not archived.
    used: bool,
    started: bool,
    /// Lines that could not be written since the last one that could.
    lost: usize,
    pub(super) compressing: Arc<Compressing>,
    pub(super) pack: Pack,
}

impl LogFile {
    /// Touches nothing: the startup rotation belongs to the first write, off the caller.
    pub(super) fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            file: None,
            day: NaiveDate::MIN,
            used: false,
            started: false,
            lost: 0,
            compressing: Arc::default(),
            pack: Arc::new(pack),
        }
    }

    /// Writes the lines, after saying how many were lost before them. An error is returned
    /// when writing starts to fail, not for every batch that follows.
    pub(super) fn record(&mut self, lines: &[Arc<Line>]) -> Option<io::Error> {
        if self.lost > 0 {
            let message = format_args!(
                "Up to {} lines could not be written to the log file here",
                self.lost
            );
            let notice = format_line(local_now(), "Server log", Level::Warn, &message);
            if self.write(&[Arc::new(notice)]).is_ok() {
                self.lost = 0;
            }
        }
        let error = self.write(lines).err()?;
        let first = self.lost == 0;
        self.lost += lines.len();
        first.then_some(error)
    }

    pub(super) fn write(&mut self, lines: &[Arc<Line>]) -> io::Result<()> {
        if !std::mem::replace(&mut self.started, true) {
            self.start();
        }
        let mut lines = lines;
        while let Some(first) = lines.first() {
            let day = first.day;
            if day > self.day {
                if self.used {
                    // A compression still running after a whole day: the archives it
                    // reads must not be renumbered.
                    self.compressing.wait(Duration::MAX);
                    self.archive_all();
                }
                self.day = day;
            }
            let count = lines.iter().take_while(|l| l.day <= self.day).count();
            let mut file = BufWriter::new(self.open()?);
            for line in &lines[..count] {
                file.write_all(line.text.as_bytes())?;
            }
            file.flush()?;
            drop(file);
            lines = &lines[count..];
            self.used = true;
        }
        Ok(())
    }

    fn start(&mut self) {
        // A directory or a device in its place is left alone: the writes will report it.
        if let Some(metadata) = fs::metadata(self.latest())
            .ok()
            .filter(fs::Metadata::is_file)
        {
            if let Ok(modified) = metadata.modified() {
                self.day = DateTime::<Local>::from(modified).date_naive();
            }
            self.used = metadata.len() > 0;
        }
        // Also repairs and finishes what an interrupted run left.
        self.archive_all();
    }

    fn latest(&self) -> PathBuf {
        self.folder.join("latest.log")
    }

    fn open(&mut self) -> io::Result<&mut File> {
        let file = match self.file.take() {
            Some(file) => file,
            None => {
                fs::create_dir_all(&self.folder)?;
                let mut options = OpenOptions::new();
                options.append(true).create(true);
                // A shared lock on a file open for writing only fails on some file systems.
                #[cfg(unix)]
                options.read(true);
                // Keeps a second server from renaming the file away, as Java's sharing
                // mode does on Windows. Elsewhere, a lock it checks, shared so that a second
                // server which writes here keeps the first from renaming it too.
                #[cfg(windows)]
                std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 1 | 2);
                let file = options.open(self.latest())?;
                #[cfg(unix)]
                let _ = file.try_lock_shared();
                Held(file)
            }
        };
        Ok(&mut self.file.insert(file).0)
    }

    /// The right to touch the archives, held until the file is dropped.
    pub(super) fn claim(&self) -> Option<Held> {
        fs::create_dir_all(&self.folder).ok()?;
        let lock = File::create(self.folder.join(".lock"))
            .inspect_err(|error| log::warn!("Unable to lock the archived logs: {error}"));
        let lock = Held(lock.ok()?);
        match lock.0.try_lock() {
            Err(TryLockError::WouldBlock) => {
                log::warn!("Another server is archiving the logs: leaving them as they are");
                None
            }
            // A file system without locks: go on, as vanilla does.
            _ => Some(lock),
        }
    }

    /// Archives `latest.log` if it holds lines, puts the archives of its day in order and
    /// compresses all those that are not.
    fn archive_all(&mut self) {
        let Some(lock) = self.claim() else {
            return;
        };
        if self.used {
            self.file = None;
            match self.archive() {
                // Only this day, as in vanilla: another server may have kept more archives
                // of the others.
                Ok(()) => self.tidy(self.day),
                // The lines stay in `latest.log`, which goes on growing.
                Err(error) => {
                    log::warn!("Unable to archive {}: {error}", self.latest().display());
                }
            }
        }
        self.compress(lock);
    }

    fn archive(&mut self) -> io::Result<()> {
        #[cfg(unix)]
        if matches!(
            Held(File::open(self.latest())?).0.try_lock(),
            Err(TryLockError::WouldBlock)
        ) {
            return Err(io::Error::other("another server is writing it"));
        }
        let last = self
            .archives()
            .keys()
            .filter_map(|&(day, index)| (day == self.day).then_some(index))
            .max();
        let next = last.unwrap_or(0).saturating_add(1);
        move_new(
            &self.latest(),
            &self.folder.join(format!("{}-{next}.log", self.day)),
        )?;
        self.used = false;
        Ok(())
    }

    /// The files of each archive, by day and index.
    fn archives(&self) -> BTreeMap<(NaiveDate, u32), Vec<(PathBuf, String)>> {
        let mut archives: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for path in files(&self.folder) {
            let name = path.file_name().and_then(|name| name.to_str());
            if let Some((day, index, suffix)) = name.and_then(parse_archive) {
                let suffix = suffix.to_owned();
                archives
                    .entry((day, index))
                    .or_default()
                    .push((path, suffix));
            }
        }
        archives
    }

    fn archives_of(&self, day: NaiveDate) -> BTreeMap<(NaiveDate, u32), Vec<(PathBuf, String)>> {
        let mut archives = self.archives();
        archives.retain(|key, _| key.0 == day);
        archives
    }

    /// `DefaultRolloverStrategy.purgeAscending`: beyond [`MAX_INDEX`] archives of a day the
    /// oldest are deleted, and the others renumbered down.
    fn tidy(&self, day: NaiveDate) {
        // A kill between a compression and the deletion of its source leaves two files to
        // one archive, which another kill, between their two renames, would make two.
        for files in self.archives_of(day).values() {
            let file = |end| files.iter().find(|(_, suffix)| suffix == end);
            if let (Some((plain, _)), Some((packed, _))) = (file(".log"), file(".log.gz"))
                && matches!(holds(packed, plain), Ok(true))
                && let Err(error) = delete(plain)
            {
                log::warn!("Unable to delete {}: {error}", plain.display());
            }
        }
        let archives = self.archives_of(day);
        let excess = archives.len().saturating_sub(MAX_INDEX as usize);
        for (path, _) in archives.values().take(excess).flatten() {
            if let Err(error) = delete(path) {
                log::warn!("Unable to delete {}: {error}", path.display());
            }
        }
        let archives = self.archives_of(day);
        if archives.keys().all(|key| key.1 <= MAX_INDEX) {
            return;
        }
        // The lowest index that no archive before the current one keeps: never 0, and
        // never one that is taken.
        let mut free = 1;
        for (&(_, index), files) in &archives {
            let mut moved = index > free;
            for (path, suffix) in files.iter().filter(|_| index > free) {
                let to = self.folder.join(format!("{day}-{free}{suffix}"));
                if let Err(error) = move_new(path, &to) {
                    log::warn!("Unable to renumber {}: {error}", path.display());
                    moved = false;
                }
            }
            free = if moved { free } else { index }.saturating_add(1);
        }
    }

    /// Compresses, on another thread, every archive that is not yet. The thread keeps the
    /// lock.
    fn compress(&self, lock: Held) {
        // Under the lock, a temporary file is one that a dead process left.
        for path in files(&self.folder) {
            let name = path.to_string_lossy();
            if name.contains(".log.gz.") && name.ends_with(".tmp") {
                let _ = delete(&path);
            }
        }
        let plain: Vec<PathBuf> = self
            .archives()
            .into_values()
            .flatten()
            .filter(|(_, suffix)| suffix == ".log")
            .map(|(path, _)| path)
            .collect();
        if plain.is_empty() {
            return;
        }
        self.compressing.set(true);
        let (compressing, pack) = (self.compressing.clone(), self.pack.clone());
        let spawned = thread::Builder::new()
            .name("Log compressor".to_owned())
            .spawn(move || {
                for path in plain {
                    if let Err(error) = pack(&path) {
                        log::warn!("Unable to compress {}: {error}", path.display());
                    }
                }
                drop(lock);
                compressing.set(false);
            });
        if let Err(error) = spawned {
            log::warn!("Unable to compress the archived logs: {error}");
            self.compressing.set(false);
        }
    }
}

fn files(folder: &Path) -> impl Iterator<Item = PathBuf> {
    let entries = fs::read_dir(folder).into_iter().flatten();
    entries.filter_map(|entry| Some(entry.ok()?.path()))
}

/// The day, index and suffix of `yyyy-MM-dd-i.log` or `yyyy-MM-dd-i.log.gz`.
fn parse_archive(name: &str) -> Option<(NaiveDate, u32, &str)> {
    let suffix = [".log", ".log.gz"]
        .into_iter()
        .find(|s| name.ends_with(s))?;
    let (day, index) = name.strip_suffix(suffix)?.rsplit_once('-')?;
    let day = NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
    Some((day, index.parse().ok()?, suffix))
}

/// The only rename: it never replaces a file. The lock keeps another server from creating
/// `to` in between.
pub(super) fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    interruption()?;
    if to.try_exists()? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)
}

fn delete(path: &Path) -> io::Result<()> {
    interruption()?;
    fs::remove_file(path)
}

/// Replaces `plain` by its `.gz`. Until a complete one exists, `plain` is the archive.
pub(super) fn pack(plain: &Path) -> io::Result<()> {
    // A server which opened it as `latest.log` just before it was renamed still writes to
    // it: left as it is, for a later start.
    #[cfg(unix)]
    let _claimed = {
        let held = Held(File::open(plain)?);
        if matches!(held.0.try_lock(), Err(TryLockError::WouldBlock)) {
            return Err(io::Error::other("another server is writing it"));
        }
        held
    };
    let packed = plain.with_extension("log.gz");
    if packed.try_exists()? {
        // Ours, if a kill came before `plain` was deleted; else both are kept.
        if !holds(&packed, plain)? {
            let message = format!("{} holds something else", packed.display());
            return Err(io::Error::other(message));
        }
    } else {
        let temporary = plain.with_extension(format!("log.gz.{}.tmp", process::id()));
        let written = gzip(plain, &temporary).and_then(|()| move_new(&temporary, &packed));
        if written.is_err() {
            let _ = delete(&temporary);
            return written;
        }
    }
    delete(plain)
}

fn gzip(from: &Path, to: &Path) -> io::Result<()> {
    let mut from = File::open(from)?;
    let to = File::create_new(to)?;
    let mut encoder = GzEncoder::new(to, Compression::default());
    io::copy(&mut from, &mut encoder)?;
    encoder.finish()?.sync_all()
}

/// Whether `packed` is a complete copy of `plain`.
fn holds(packed: &Path, plain: &Path) -> io::Result<bool> {
    let mut copy = GzDecoder::new(File::open(packed)?);
    let mut original = File::open(plain)?;
    let (mut expected, mut found) = ([0; 8192], [0; 8192]);
    loop {
        let length = original.read(&mut expected)?;
        if length == 0 {
            return Ok(matches!(copy.read(&mut found), Ok(0)));
        }
        if copy.read_exact(&mut found[..length]).is_err() || found[..length] != expected[..length] {
            return Ok(false);
        }
    }
}

#[cfg(not(test))]
fn interruption() -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
thread_local! {
    /// Renames and deletions still to let through before the process "dies".
    pub(super) static STEPS_LEFT: std::cell::Cell<Option<usize>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn interruption() -> io::Result<()> {
    match STEPS_LEFT.get() {
        Some(0) => Err(io::Error::other("interrupted")),
        left => {
            STEPS_LEFT.set(left.map(|left| left - 1));
            Ok(())
        }
    }
}
