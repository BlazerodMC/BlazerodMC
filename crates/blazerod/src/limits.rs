//! The limit on open files. On Linux and macOS the JVM raises the soft limit to the hard one
//! at startup (HotSpot's `MaxFDLimit`, on by default, in `os::init_2`); Rust leaves it, often
//! at 1024, which connections and 256 region files a folder can exhaust.
//!
//! Windows has no such limit on the handles `std` opens (`_setmaxstdio` only concerns the C
//! runtime's streams), so nothing is done there.

/// The most the JVM asks for on macOS, and Linux's default ceiling (`fs.nr_open`).
#[cfg(unix)]
const MOST: u64 = 0x10_0000;

#[cfg(unix)]
pub fn raise_open_files() {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

    let Rlimit { current, maximum } = getrlimit(Resource::Nofile);
    // `None` is unlimited.
    let Some(current) = current else { return };
    let wanted = maximum.map_or(MOST, |maximum| maximum.min(MOST));
    if current >= wanted {
        return;
    }
    let raised = Rlimit {
        current: Some(wanted),
        maximum,
    };
    if let Err(error) = setrlimit(Resource::Nofile, raised) {
        log::warn!(
            "Unable to raise the limit on open files from {current} to {wanted}: {error}. \
             With many connections or loaded regions, files may fail to open."
        );
    }
}

#[cfg(not(unix))]
pub fn raise_open_files() {}
