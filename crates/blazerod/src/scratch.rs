//! The throwaway folder of one test, in the temp folder of the system. Shared with the tests of
//! the program (`tests/common`).

use std::ffi::OsStr;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Removed when its last copy is dropped, unless the test fails: somebody may then look at it.
/// Held until what uses the folder has ended, Windows removing no open file.
#[derive(Clone)]
pub struct Scratch(Arc<Folder>);

struct Folder(PathBuf);

impl Scratch {
    /// A new, empty folder: two tests may use one name.
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let (process, next) = (std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let dir = std::env::temp_dir().join(format!("blazerod-{process}-{next}-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(Arc::new(Folder(dir)))
    }
}

impl Deref for Scratch {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        self
    }
}

impl AsRef<OsStr> for Scratch {
    fn as_ref(&self) -> &OsStr {
        self.0.0.as_os_str()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_goes_with_the_last_copy_unless_the_test_fails() {
        let dir = Scratch::new("scratch-guard");
        let (path, copy) = (dir.to_path_buf(), dir.clone());
        drop(dir);
        assert!(path.is_dir());
        drop(copy);
        assert!(!path.exists());

        let dir = Scratch::new("scratch-failed");
        let path = dir.to_path_buf();
        let failed = std::thread::spawn(move || {
            let _held = dir;
            panic!("a test which fails, its folder is kept");
        });
        assert!(failed.join().is_err());
        assert!(path.is_dir());
        std::fs::remove_dir_all(path).unwrap();
    }
}
