//! What a write does before it needs the files, the NBT and its compression: most of its
//! cost, done for a batch on several threads.

use std::io;
use std::num::NonZeroUsize;
use std::panic::resume_unwind;
use std::thread;

use blazerod_game::generation::Generator;
use blazerod_game::loaded_chunks::LoadedChunk;
use blazerod_nbt::{Compound, MAX_DEPTH, Tag, write_named};
use blazerod_world::ChunkPos;
use blazerod_world::region::{Compression, RegionStorage};

use blazerod_world::saved_chunk::Dimension;

pub struct Encoded {
    pub nbt: Vec<u8>,
    /// What [`RegionStorage::pack`] makes of `nbt`.
    pub record: io::Result<Vec<u8>>,
}

/// `None` for a chunk unchanged since it was read: there is nothing to write.
pub fn one(
    compression: Compression,
    dimension: &Dimension,
    chunk: &LoadedChunk,
    time: i64,
    generator: &dyn Generator,
) -> Option<Encoded> {
    let saved = chunk.saved().filter(|_| chunk.is_unsaved())?;
    let mut root = saved.write(dimension);
    root.insert("LastUpdate", Tag::Long(time));
    if let Some(Tag::Compound(structures)) = root.get_mut("structures") {
        generator.write_made(chunk.chunk.pos(), structures);
    }
    leave_out_too_deep(&mut root, chunk.chunk.pos());
    let mut nbt = Vec::new();
    write_named(&root, &mut nbt);
    let record = RegionStorage::pack(compression, &nbt);
    Some(Encoded { nbt, record })
}

/// Takes out of `root` the block entities which would not be read back, so that each is lost
/// alone and never its chunk.
fn leave_out_too_deep(root: &mut Compound, pos: ChunkPos) {
    // The root and the list are two levels of the file.
    let readable = |entry: &&Tag| !matches!(entry, Tag::Compound(entry) if entry.nests_more_than(MAX_DEPTH - 2));
    let Some(Tag::List(list)) = root.get("block_entities") else {
        return;
    };
    if list.iter().all(|entry| readable(&entry)) {
        return;
    }
    let kept: Vec<Tag> = list.iter().filter(readable).cloned().collect();
    let lost = list.len() - kept.len();
    log::warn!(
        "Chunk [{}, {}]: {lost} block entities nest too deep to be read back and are not saved",
        pos.x,
        pos.z
    );
    root.insert("block_entities", Tag::List(kept));
}

/// [`one`] of each, in order. A panic is the caller's.
pub fn all(
    compression: Compression,
    dimension: &Dimension,
    chunks: &[(&LoadedChunk, i64)],
    generator: &dyn Generator,
) -> Vec<Option<Encoded>> {
    let each = |part: &[(&LoadedChunk, i64)]| -> Vec<_> {
        let part = part.iter();
        part.map(|&(chunk, time)| one(compression, dimension, chunk, time, generator))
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

#[cfg(test)]
mod tests {
    use blazerod_nbt::read_named;

    use super::*;

    /// An entry of `levels` compounds, itself counted.
    fn entry(levels: usize) -> Tag {
        let mut entry = Compound::new();
        for _ in 1..levels {
            let mut outer = Compound::new();
            outer.insert("a", Tag::Compound(entry));
            entry = outer;
        }
        Tag::Compound(entry)
    }

    #[test]
    fn a_block_entity_too_deep_to_be_read_back_is_lost_alone() {
        let pos = ChunkPos { x: 1, z: 2 };
        for (levels, kept) in [(MAX_DEPTH - 2, 2), (MAX_DEPTH - 1, 1)] {
            let mut root = Compound::new();
            let list = vec![entry(1), entry(levels)];
            root.insert("block_entities", Tag::List(list));
            leave_out_too_deep(&mut root, pos);
            let mut nbt = Vec::new();
            write_named(&root, &mut nbt);
            let (read, _) = read_named(&nbt, u64::MAX).unwrap();
            let Some(Tag::List(list)) = read.get("block_entities") else {
                panic!("no list");
            };
            assert_eq!(list.len(), kept, "{levels}");
        }
    }
}
