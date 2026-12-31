//! World: chunks and sections, flat terrain, region files and saved data.
//!
//! Reading what is on disk: only content proven corrupted and a missing file allow the fallback
//! (backup copy, regeneration). See [`Error`].

#![forbid(unsafe_code)]

pub mod chunk;
mod error;
pub mod flat;
pub mod heightmap;
pub mod light;
#[cfg(test)]
mod logged;
pub mod poi;
pub mod region;
pub mod save;
pub mod saved_chunk;
pub mod section;
pub mod ticks;

pub use error::Error;

/// Coordinates of a chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}
