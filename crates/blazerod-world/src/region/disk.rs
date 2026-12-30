//! The calls by which the storage changes files. In tests they are recorded, in order, so that
//! a test can read back what a kill at any point between them, or within one, would leave.

#[cfg(not(test))]
pub(super) use real::*;
#[cfg(test)]
pub(super) use recorded::*;

#[cfg(not(test))]
mod real {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::path::Path;

    pub use std::fs::{remove_file, rename};

    pub type Disk = File;

    pub fn open(options: &OpenOptions, path: &Path) -> io::Result<Disk> {
        options.open(path)
    }

    pub fn create(path: &Path) -> io::Result<Disk> {
        File::create(path)
    }
}

#[cfg(test)]
mod recorded {
    use std::cell::RefCell;
    use std::fs::{self, File, OpenOptions};
    use std::io::{self, Read, Seek, SeekFrom, Write};
    use std::path::{Path, PathBuf};

    /// One change to the files.
    #[derive(Debug)]
    pub enum Op {
        /// A file is there, and empty.
        Create(PathBuf),
        Write {
            path: PathBuf,
            at: u64,
            bytes: Vec<u8>,
        },
        Rename(PathBuf, PathBuf),
        Remove(PathBuf),
    }

    thread_local! {
        static LOG: RefCell<Option<Vec<Op>>> = const { RefCell::new(None) };
    }

    fn record(op: impl FnOnce() -> Op) {
        LOG.with_borrow_mut(|log| {
            if let Some(log) = log {
                log.push(op());
            }
        });
    }

    /// Records from now on what this thread changes.
    pub fn start() {
        LOG.set(Some(Vec::new()));
    }

    /// How many changes were recorded so far.
    pub fn recorded() -> usize {
        LOG.with_borrow(|log| log.as_ref().map_or(0, Vec::len))
    }

    /// Ends the recording and gives what was recorded.
    pub fn stop() -> Vec<Op> {
        LOG.take().unwrap_or_default()
    }

    /// A file whose writes are recorded.
    pub struct Disk {
        file: File,
        path: PathBuf,
    }

    /// What [`File`] does without changing what it holds. Nothing else of it is reachable: a
    /// new way of writing does not compile until it is recorded here.
    impl Disk {
        pub fn metadata(&self) -> io::Result<fs::Metadata> {
            self.file.metadata()
        }

        pub fn sync_data(&self) -> io::Result<()> {
            self.file.sync_data()
        }

        pub fn sync_all(&self) -> io::Result<()> {
            self.file.sync_all()
        }
    }

    impl Read for Disk {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.file.read(buffer)
        }
    }

    impl Seek for Disk {
        fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
            self.file.seek(to)
        }
    }

    impl Write for Disk {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let at = self.file.stream_position()?;
            let written = self.file.write(bytes)?;
            record(|| Op::Write {
                path: self.path.clone(),
                at,
                bytes: bytes[..written].to_vec(),
            });
            Ok(written)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }

    pub fn open(options: &OpenOptions, path: &Path) -> io::Result<Disk> {
        Ok(Disk {
            file: options.open(path)?,
            path: path.to_path_buf(),
        })
    }

    pub fn create(path: &Path) -> io::Result<Disk> {
        let file = File::create(path)?;
        record(|| Op::Create(path.to_path_buf()));
        Ok(Disk {
            file,
            path: path.to_path_buf(),
        })
    }

    pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
        fs::rename(from, to)?;
        record(|| Op::Rename(from.to_path_buf(), to.to_path_buf()));
        Ok(())
    }

    pub fn remove_file(path: impl AsRef<Path>) -> io::Result<()> {
        let path = path.as_ref();
        fs::remove_file(path)?;
        record(|| Op::Remove(path.to_path_buf()));
        Ok(())
    }
}
