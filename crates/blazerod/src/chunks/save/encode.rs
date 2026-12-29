//! What a write does before it needs the files, the NBT and its compression: most of its
//! cost, done for a batch on several threads.

use std::io;
use std::num::NonZeroUsize;
use std::panic::resume_unwind;
use std::thread;

use blazerod_game::loaded_chunks::LoadedChunk;
use blazerod_nbt::{Tag, write_named};
use blazerod_world::region::{Compression, RegionStorage};

use crate::chunks::DIMENSION;

pub struct Encoded {
    pub nbt: Vec<u8>,
    /// What [`RegionStorage::pack`] makes of `nbt`.
    pub record: io::Result<Vec<u8>>,
}

/// `None` for a chunk unchanged since it was read: there is nothing to write.
pub fn one(compression: Compression, chunk: &LoadedChunk, time: i64) -> Option<Encoded> {
    let saved = chunk.saved().filter(|_| chunk.is_unsaved())?;
    let mut root = saved.write(&DIMENSION);
    root.insert("LastUpdate", Tag::Long(time));
    let mut nbt = Vec::new();
    write_named(&root, &mut nbt);
    let record = RegionStorage::pack(compression, &nbt);
    Some(Encoded { nbt, record })
}

/// [`one`] of each, in order. A panic is the caller's.
pub fn all(compression: Compression, chunks: &[(&LoadedChunk, i64)]) -> Vec<Option<Encoded>> {
    let each = |part: &[(&LoadedChunk, i64)]| -> Vec<_> {
        let part = part.iter();
        part.map(|&(chunk, time)| one(compression, chunk, time))
            .collect()
    };
    // The workers and the tick have as many threads: the standard library has no priority.
    let threads = thread::available_parallelism().map_or(1, NonZeroUsize::get) / 2;

    let size = chunks.len().div_ceil(threads.clamp(1, 4)).max(1);
    let mut parts = chunks.chunks(size);
    let first = parts.next().unwrap_or_default();
    thread::scope(|scope| {
        let others: Vec<_> = parts.map(|part| scope.spawn(move || each(part))).collect();
        let mut encoded = each(first);
        for other in others {
            encoded.extend(other.join().unwrap_or_else(|panic| resume_unwind(panic)));
        }
        encoded
    })
}
