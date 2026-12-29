//! Disk failures made on purpose, for the tests of what a failed save leaves behind.
//! Nothing here is built into the server.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Where a save can fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A chunk written into a region file.
    Data,
    /// The header of a region file.
    Header,
    /// A wait for a region file to be on disk.
    Flush,
    /// The journal of a batch, named by its folder.
    Journal,
    /// The removal of that journal, named by its folder.
    Removal,
}

struct Fault {
    path: PathBuf,
    step: Step,
    skip: usize,
    times: usize,
}

static FAULTS: Mutex<Vec<Fault>> = Mutex::new(Vec::new());

fn faults() -> std::sync::MutexGuard<'static, Vec<Fault>> {
    FAULTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes `step` on `path` fail `times` times, after `skip` which succeed.
pub fn fail(path: &Path, step: Step, skip: usize, times: usize) {
    let path = path.to_path_buf();
    faults().push(Fault {
        path,
        step,
        skip,
        times,
    });
}

/// Ends the faults of `path`, and says how many failures were still to come.
pub fn clear(path: &Path) -> usize {
    let mut faults = faults();
    let left = faults.iter().filter(|fault| fault.path == path);
    let left = left.map(|fault| fault.times).sum();
    faults.retain(|fault| fault.path != path);
    left
}

pub(super) fn check(path: &Path, step: Step) -> io::Result<()> {
    let mut faults = faults();
    let fault = faults
        .iter_mut()
        .find(|fault| fault.times > 0 && fault.step == step && fault.path == path);
    match fault {
        Some(fault) if fault.skip > 0 => fault.skip -= 1,
        Some(fault) => {
            fault.times -= 1;
            return Err(io::Error::other(format!("injected failure: {step:?}")));
        }
        None => {}
    }
    Ok(())
}
