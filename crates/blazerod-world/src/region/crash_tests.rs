//! What a killed process leaves of the region files: the changes to the files are recorded
//! while chunks are written, replayed one by one into another folder, and every chunk is read
//! back after each of them and within each write. The start which finishes a journal is cut
//! the same way. A process which dies, not a machine
//! which loses power: what was written before is all there.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::disk::{self, Op};
use super::journal::{self, Recovery};
use super::{Compression, RegionStorage};
use crate::ChunkPos;

/// Uncompressed, so that the length of a chunk sets how many sectors it takes.
const COMPRESSION: Compression = Compression::None;
/// From this many sectors a chunk goes to a file of its own, far below the 256 of the server
/// so that a journal of the tests takes such a chunk.
const EXTERNAL_SECTORS: usize = 5;
/// A length beyond it; all the others are below.
const EXTERNAL: usize = EXTERNAL_SECTORS * 4096;

/// What the chunk at `pos` holds after its `generation`-th write. Every byte depends on both,
/// so that a chunk read from the sectors of another, or of an older one, is not mistaken.
fn content(pos: ChunkPos, generation: u32, length: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = [pos.x, pos.z, generation as i32]
        .iter()
        .flat_map(|word| word.to_be_bytes())
        .collect();
    let seed = (pos.x as u32)
        .wrapping_mul(0x9e37_79b9)
        .wrapping_add(pos.z as u32)
        .wrapping_mul(0x85eb_ca6b)
        .wrapping_add(generation);
    let drawn = (0..).map(|i: u32| (seed.wrapping_add(i).wrapping_mul(0x2545_f491) >> 24) as u8);
    bytes.extend(drawn.take(length.saturating_sub(bytes.len())));
    bytes
}

/// What each chunk holds; one which is not there is absent from the file.
type Chunks = BTreeMap<(i32, i32), Vec<u8>>;

/// One call, or one batch: the recorded changes up to `end`, and what it makes of the chunks.
struct Step {
    end: usize,
    before: Chunks,
    after: Chunks,
    /// A batch under a journal: after a start, all of it is there or none.
    group: Vec<(i32, i32)>,
}

struct Writer {
    storage: RegionStorage,
    journal: PathBuf,
    sync: bool,
    chunks: Chunks,
    steps: Vec<Step>,
    generation: u32,
}

impl Writer {
    fn step(&mut self, group: Vec<(i32, i32)>, change: impl FnOnce(&mut Self)) {
        let before = self.chunks.clone();
        change(self);
        self.steps.push(Step {
            end: disk::recorded(),
            before,
            after: self.chunks.clone(),
            group,
        });
    }

    /// The new content of the chunk `at`, of about `length` bytes.
    fn next(&mut self, at: (i32, i32), length: usize) -> (ChunkPos, Vec<u8>) {
        let pos = ChunkPos { x: at.0, z: at.1 };
        self.generation += 1;
        let nbt = content(pos, self.generation, length);
        self.chunks.insert(at, nbt.clone());
        (pos, nbt)
    }

    fn write(&mut self, at: (i32, i32), length: usize) {
        self.step(Vec::new(), |writer| {
            let (pos, nbt) = writer.next(at, length);
            writer.storage.write(pos, &nbt).unwrap();
        });
    }

    fn remove(&mut self, at: (i32, i32)) {
        self.step(Vec::new(), |writer| {
            writer.chunks.remove(&at);
            let pos = ChunkPos { x: at.0, z: at.1 };
            writer.storage.remove(pos).unwrap();
        });
    }

    /// A batch as the server writes one: the journal, the chunks while the headers are held,
    /// the headers, then the journal goes.
    fn batch(&mut self, chunks: &[((i32, i32), usize)]) {
        let group = chunks.iter().map(|&(at, _)| at).collect();
        self.step(group, |writer| {
            let chunks: Vec<_> = chunks
                .iter()
                .map(|&(at, length)| writer.next(at, length))
                .collect();
            let (storage, sync) = (&mut writer.storage, writer.sync);
            journal::record(&writer.journal, storage, &chunks, sync).unwrap();
            storage.hold();
            for (pos, nbt) in &chunks {
                let packed = RegionStorage::pack(COMPRESSION, nbt).unwrap();
                storage.write_packed(*pos, nbt, packed).unwrap();
            }
            if sync {
                storage.flush().unwrap();
            }
            storage.publish().unwrap();
            if sync {
                storage.flush().unwrap();
            }
            journal::done(&writer.journal).unwrap();
        });
    }
}

/// Chunks of two region files written over and over, their sizes changing so that sectors are
/// freed and used again, some going to their own file and back.
fn work(folder: &Path, sync: bool) -> (Vec<Op>, Vec<Step>) {
    disk::start();
    let mut writer = Writer {
        storage: RegionStorage::new(folder, COMPRESSION, sync),
        journal: folder.join(journal::NAME),
        sync,
        chunks: Chunks::new(),
        steps: Vec::new(),
        generation: 0,
    };
    let near: [(i32, i32); 4] = [(0, 0), (1, 0), (0, 1), (-1, 0)];
    let sizes = [100, 9000, 5000, 100, 13_000, 3000];
    for round in 0..3 {
        for (i, &at) in near.iter().enumerate() {
            writer.write(at, sizes[(round + i) % sizes.len()]);
        }
    }
    // Both region files are open by now, and stay so.
    for (_, region) in &mut writer.storage.cache {
        let region = region.as_mut().expect("both files exist");
        region.faults.external_sectors = Some(EXTERNAL_SECTORS);
    }
    writer.remove((1, 0));
    writer.write((2, 0), 5000);
    writer.write((1, 0), 9000);
    for round in 0..4 {
        let size = |i: usize| sizes[(round * 5 + i) % sizes.len()];
        let chunks: Vec<_> = near
            .iter()
            .enumerate()
            .map(|(i, &at)| (at, size(i)))
            .collect();
        writer.batch(&chunks);
        writer.write(near[round], size(2));
    }
    // To a file of its own, again, within a batch, and back.
    writer.write((0, 0), EXTERNAL + 10);
    writer.write((0, 0), EXTERNAL + 5000);
    writer.batch(&[((0, 1), 100), ((0, 0), 100), ((-1, 0), 9000)]);
    writer.batch(&[((1, 0), EXTERNAL + 20), ((0, 1), 5000)]);
    writer.remove((1, 0));
    writer.storage.close().unwrap();
    (disk::stop(), writer.steps)
}

/// Applies `op` to the copy of the files in `folder`; of a write, only its first `part` bytes.
fn apply(op: &Op, from: &Path, folder: &Path, part: Option<usize>) {
    let here = |path: &Path| folder.join(path.strip_prefix(from).unwrap());
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false);
    match op {
        Op::Create(path) => drop(fs::File::create(here(path)).unwrap()),
        Op::Write { path, at, bytes } => {
            let mut file = options.open(here(path)).unwrap();
            file.seek(SeekFrom::Start(*at)).unwrap();
            let length = part.unwrap_or(bytes.len());
            file.write_all(&bytes[..length]).unwrap();
        }
        Op::Rename(old, new) => fs::rename(here(old), here(new)).unwrap(),
        Op::Remove(path) => fs::remove_file(here(path)).unwrap(),
    }
}

/// Every chunk of the step reads back whole, as before it or as after it; those of a batch with
/// no journal left to finish, all as before or all as after.
fn check(folder: &Path, step: &Step, cut: &str, finished: bool) {
    let mut regions = RegionStorage::read_only(folder);
    let mut sides = [true, true];
    let all = step.before.keys().chain(step.after.keys());
    for &(x, z) in all.collect::<BTreeSet<_>>() {
        let pos = ChunkPos { x, z };
        let read = regions.read(pos);
        let read = read.unwrap_or_else(|error| panic!("{cut}: [{x}, {z}] {error}"));
        assert!(!regions.is_damaged(pos), "{cut}: damaged at [{x}, {z}]");
        let expected = [step.before.get(&(x, z)), step.after.get(&(x, z))];
        assert!(
            expected.contains(&read.as_ref()),
            "{cut}: [{x}, {z}] holds {:?}, not {:?}; first byte not as after: {:?}",
            read.as_deref().map(told),
            expected.map(|nbt| nbt.map(|nbt| told(nbt))),
            read.iter()
                .zip(expected[1])
                .find_map(|(read, after)| read.iter().zip(after).position(|(a, b)| a != b)),
        );
        if step.group.contains(&(x, z)) {
            sides = [0, 1].map(|side| sides[side] && expected[side] == read.as_ref());
        }
    }
    assert!(
        !finished || sides[0] || sides[1],
        "{cut}: the batch is half there"
    );
}

/// Which chunk and generation the bytes are of, and how many they are.
fn told(nbt: &[u8]) -> ([i32; 3], usize) {
    let word = |i: usize| {
        nbt.get(4 * i..4 * i + 4)
            .map_or(0, |b| i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    ([word(0), word(1), word(2)], nbt.len())
}

/// Where a kill may tear the write `op`, to be applied in `folder`: in its middle; a region
/// header between two of the entries it changes.
fn torn(op: &Op, from: &Path, folder: &Path) -> Vec<usize> {
    let Op::Write { path, at, bytes } = op else {
        return Vec::new();
    };
    if *at != 0 || path.extension().is_none_or(|extension| extension != "mca") {
        return vec![bytes.len() / 2];
    }
    let was = fs::read(folder.join(path.strip_prefix(from).unwrap())).unwrap_or_default();
    let entry = |bytes: &[u8], i: usize| {
        bytes
            .get(i..i + 4)
            .map_or([0; 4], |b| b.try_into().unwrap())
    };
    let changed: Vec<usize> = (0..bytes.len())
        .step_by(4)
        .filter(|&i| entry(bytes, i) != entry(&was, i))
        .collect();
    let between = changed.len().saturating_sub(1);
    changed[..between].iter().map(|i| i + 4).collect()
}

/// Makes `to` a copy of the files of `folder`.
fn copy(folder: &Path, to: &Path) {
    let _ = fs::remove_dir_all(to);
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
}

/// What a start does of the journal in `folder`.
fn recover(folder: &Path, cut: &str) {
    let mut regions = RegionStorage::new(folder, COMPRESSION, false);
    let journal = folder.join(journal::NAME);
    let recovered = journal::recover(&journal, &mut regions, |_| Ok(())).unwrap();
    assert!(
        !matches!(recovered, Recovery::SetAside(..)),
        "{cut}: {recovered:?}"
    );
}

/// What a kill leaves must read back; and with a journal there, so must what a start makes of
/// it, the whole batch then there or not at all.
fn killed(folder: &Path, scratch: &Path, step: &Step, cut: &str) {
    if !folder.join(journal::NAME).exists() {
        check(folder, step, cut, true);
        return;
    }
    check(folder, step, cut, false);
    copy(folder, scratch);
    recover(scratch, cut);
    check(scratch, step, cut, true);
}

/// The start which finishes the journal in `folder` is killed too, at any point of its writes:
/// the next one must still finish.
fn killed_again(folder: &Path, root: &Path, step: &Step, cut: &str) {
    let [from, to, scratch] = ["recovering", "cut", "scratch"].map(|name| root.join(name));
    copy(folder, &from);
    copy(folder, &to);
    disk::start();
    recover(&from, cut);
    for (i, op) in disk::stop().iter().enumerate() {
        for part in torn(op, &from, &to) {
            apply(op, &from, &to, Some(part));
            let cut = format!("{cut}, then recovery change {i} cut at byte {part}");
            killed(&to, &scratch, step, &cut);
        }
        apply(op, &from, &to, None);
        let cut = format!("{cut}, then after recovery change {i}");
        killed(&to, &scratch, step, &cut);
    }
}

/// One run of [`work`], cut everywhere. Without `sync` sectors are used again sooner; with it
/// the storage waits between its writes.
fn kill_everywhere(sync: bool) {
    let name = format!("blazerod-world-crash-{}-{sync}", std::process::id());
    let root = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&root);
    let [written, replayed, scratch] = ["written", "replayed", "scratch"].map(|f| root.join(f));
    fs::create_dir_all(&written).unwrap();
    fs::create_dir_all(&replayed).unwrap();
    let (ops, steps) = work(&written, sync);
    let mut of = steps.iter();
    let mut step = of.next().unwrap();
    // The end of the last batch whose recovery was cut.
    let mut recovered_to = 0;
    for (i, op) in ops.iter().enumerate() {
        while i >= step.end {
            // Closing the files writes no chunk: the last state holds.
            match of.next() {
                Some(next) => step = next,
                None => break,
            }
        }
        // A recovery is cut with all of the batch to redo, and with a header half published.
        let mut again = |cut: &str, torn_header: bool| {
            let journal = replayed.join(journal::NAME).exists();
            if journal && (torn_header || recovered_to != step.end) {
                recovered_to = step.end;
                killed_again(&replayed, &root, step, cut);
            }
        };
        for part in torn(op, &written, &replayed) {
            apply(op, &written, &replayed, Some(part));
            let cut = format!("sync {sync}, change {i} cut at byte {part}");
            killed(&replayed, &scratch, step, &cut);
            let header = matches!(op, Op::Write { path, at: 0, .. }
                if path.extension().is_some_and(|extension| extension == "mca"));
            again(&cut, header);
        }
        apply(op, &written, &replayed, None);
        let cut = format!("sync {sync}, after change {i} ({op:.40?})");
        killed(&replayed, &scratch, step, &cut);
        again(&cut, false);
    }
    // The replay ends as the files the storage wrote.
    for entry in fs::read_dir(&written).unwrap() {
        let entry = entry.unwrap();
        let replayed = fs::read(replayed.join(entry.file_name())).unwrap();
        assert!(
            fs::read(entry.path()).unwrap() == replayed,
            "{:?}: a change was not recorded",
            entry.file_name()
        );
    }
    let count = |folder: &Path| fs::read_dir(folder).unwrap().count();
    assert_eq!(count(&written), count(&replayed));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_kill_at_any_point_of_the_writes_leaves_every_chunk_whole() {
    // Each thread records its own changes.
    std::thread::scope(|scope| {
        scope.spawn(|| kill_everywhere(false));
        kill_everywhere(true);
    });
}
