//! `session.lock`, like `DirectoryLock`: a "☃" in UTF-8 then an exclusive lock on the whole file,
//! the one `FileChannel.tryLock` places (`LockFileEx` or `fcntl`).

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;

use super::Error;

#[derive(Debug)]
pub(super) struct DirectoryLock {
    /// Closing the file releases the lock.
    _file: File,
    #[cfg(unix)]
    _held: unix::Held,
}

impl DirectoryLock {
    pub(super) fn acquire(directory: &Path) -> Result<Self, Error> {
        fs::create_dir_all(directory)?;
        let path = directory.join("session.lock");
        let busy = || Error::Locked(path.clone());
        // Before opening: closing a second descriptor would release the `fcntl` lock of the first.
        #[cfg(unix)]
        let _held = unix::Held::claim(directory)?.ok_or_else(busy)?;
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        // On Windows, another process's lock already makes the write fail (ERROR_LOCK_VIOLATION).
        file.write_all("☃".as_bytes()).map_err(|error| {
            if cfg!(windows) && error.raw_os_error() == Some(33) {
                busy()
            } else {
                Error::Io(error)
            }
        })?;
        file.sync_all()?;
        #[cfg(not(unix))]
        file.try_lock().map_err(|error| match error {
            fs::TryLockError::WouldBlock => busy(),
            fs::TryLockError::Error(error) => Error::Io(error),
        })?;
        #[cfg(unix)]
        {
            use rustix::{fs::FlockOperation, io::Errno};
            rustix::fs::fcntl_lock(&file, FlockOperation::NonBlockingLockExclusive).map_err(
                |error| match error {
                    Errno::AGAIN | Errno::ACCESS => busy(),
                    error => Error::Io(error.into()),
                },
            )?;
        }
        Ok(Self {
            _file: file,
            #[cfg(unix)]
            _held,
        })
    }
}

/// An `fcntl` lock belongs to the process: it does not protect against itself. Closing another
/// descriptor of `session.lock` releases it: a future copy of the world must not open it.
#[cfg(unix)]
mod unix {
    use std::io;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    static HELD: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());

    fn held() -> MutexGuard<'static, Vec<(u64, u64)>> {
        HELD.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Device and inode of a directory that this process locks.
    #[derive(Debug)]
    pub(super) struct Held((u64, u64));

    impl Held {
        pub(super) fn claim(directory: &Path) -> io::Result<Option<Self>> {
            let metadata = directory.metadata()?;
            let id = (metadata.dev(), metadata.ino());
            let mut held = held();
            if held.contains(&id) {
                return Ok(None);
            }
            held.push(id);
            Ok(Some(Self(id)))
        }
    }

    impl Drop for Held {
        fn drop(&mut self) {
            held().retain(|id| *id != self.0);
        }
    }
}
