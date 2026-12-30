//! Anvil region files (`.mca`) and external chunks (`.mcc`).
//!
//! Format and allocation follow vanilla's `RegionFile` and `RegionFileStorage`. The interface is
//! synchronous and handles the uncompressed NBT bytes of a chunk.
//!
//! Reading returns an [`Error`], which says whether the chunk can be treated as absent. The other
//! operations only fail on I/O (or a rejected argument) and return an `io::Result`.

mod compression;
#[cfg(test)]
mod crash_tests;
mod disk;
#[cfg(any(test, feature = "faults"))]
pub mod faults;
mod file;
pub mod journal;
mod storage;
#[cfg(test)]
mod tests;

pub use compression::Compression;
pub use file::RegionFile;
pub use storage::RegionStorage;

use crate::Error;

/// Maximum size of a decompressed chunk. Vanilla has none; without it a forged file would exhaust
/// memory. Same value as Paper's write limit. Beyond it, reading returns [`Error::Unsupported`].
pub const MAX_CHUNK_BYTES: usize = 500 * 1024 * 1024;

/// Beyond the limit, the end of the stream is generally not read and nothing proves the chunk is
/// corrupted. When in doubt, the error forbids regeneration.
fn too_big() -> Error {
    Error::Unsupported("chunk too large to be read".into())
}

fn corrupt(message: impl Into<String>) -> Error {
    Error::Corrupt(message.into())
}
