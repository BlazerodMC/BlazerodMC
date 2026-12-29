use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::compression::{compress, decompress};
use super::faults::{self, Step};
use super::{Compression, MAX_CHUNK_BYTES, RegionFile, RegionStorage};
use crate::{ChunkPos, Error, logged};
use log::Level;

const ALL: [Compression; 3] = [Compression::Deflate, Compression::None, Compression::Lz4];

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("blazerod-region-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn mca(&self) -> PathBuf {
        self.0.join("r.0.0.mca")
    }

    fn open(&self, compression: Compression) -> RegionFile {
        RegionFile::open(&self.mca(), &self.0, compression, false).unwrap()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Congruential generator: fixed sequence, hence reproducible tests.
struct Random(u64);

impl Random {
    fn next(&mut self, bound: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % bound
    }

    fn bytes(&mut self, length: usize) -> Vec<u8> {
        (0..length).map(|_| self.next(256) as u8).collect()
    }
}

fn at(x: i32) -> ChunkPos {
    ChunkPos { x, z: 0 }
}

/// Small, compressible over several LZ4 blocks, and large enough for an `.mcc`.
fn samples() -> [Vec<u8>; 4] {
    let mut random = Random(1);
    [
        Vec::new(),
        random.bytes(100),
        b"chunk".repeat(40_000),
        random.bytes(1_100_000),
    ]
}

#[test]
fn round_trip_and_reopen() {
    for compression in ALL {
        let dir = Dir::new();
        let mut region = dir.open(compression);
        for (x, data) in samples().iter().enumerate() {
            region.write(at(x as i32), data).unwrap();
        }
        assert!(dir.0.join("c.3.0.mcc").is_file());
        assert!(region.timestamp(at(0)) > 0);
        region.close().unwrap();
        assert_eq!(fs::metadata(dir.mca()).unwrap().len() % 4096, 0);
        let mut region = dir.open(Compression::Deflate);
        for (x, data) in samples().iter().enumerate() {
            assert_eq!(region.read(at(x as i32)).unwrap().as_ref(), Some(data));
        }
        region.write(at(3), b"small").unwrap();
        assert!(!dir.0.join("c.3.0.mcc").exists());
        region.remove(at(3)).unwrap();
        assert_eq!(region.read(at(3)).unwrap(), None);
    }
}

#[test]
fn sectors_are_allocated_first_fit() {
    let dir = Dir::new();
    let mut region = dir.open(Compression::None);
    let sector = |x: i32| {
        let header = fs::read(dir.mca()).unwrap();
        let word = header[x as usize * 4..][..4].try_into().unwrap();
        u32::from_be_bytes(word) >> 8
    };
    region.write(at(0), &[0; 5000]).unwrap();
    region.write(at(1), &[0; 10]).unwrap();
    assert_eq!((sector(0), sector(1)), (2, 4));
    // The old slot is only freed after the write.
    region.write(at(0), &[0; 10]).unwrap();
    assert_eq!(sector(0), 5);
    region.write(at(2), &[0; 5000]).unwrap();
    assert_eq!(sector(2), 2);
}

const GZIP: u8 = 1;

/// Small (internal), random (external whatever the compression) and repetitive (external without
/// compression, internal otherwise), with an external threshold lowered to 2 sectors.
fn shapes(seed: u64) -> [Vec<u8>; 3] {
    let mut random = Random(seed);
    let text = format!("chunk {seed} ");
    [
        random.bytes(100),
        random.bytes(9000),
        text.repeat(2000).into_bytes(),
    ]
}

fn small_threshold(dir: &Dir, id: u8) -> RegionFile {
    let mut region = dir.open(Compression::None);
    region.compression = id;
    region.faults.external_sectors = Some(2);
    region
}

/// Any cut, at each disk operation, leaves either the complete old version or the new one, and the
/// other chunks intact.
#[test]
fn an_interrupted_change_leaves_old_or_new() {
    let (olds, news) = (shapes(10), shapes(20));
    let neighbors = shapes(30);
    let mut cases = Vec::new();
    for old_id in [GZIP, 2, 3, 4] {
        for new_compression in ALL {
            for old in &olds {
                // `None`: deletion.
                for new in news.iter().map(Some).chain([None]) {
                    cases.push((old_id, new_compression, old, new));
                }
            }
        }
    }
    let (next, interrupted) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..threads.min(cases.len()) {
            scope.spawn(|| {
                while let Some(&case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
                    interrupted.fetch_add(interrupt(case, &neighbors), Ordering::Relaxed);
                }
            });
        }
    });
    assert_eq!(interrupted.into_inner(), 1764);
}

/// Cuts a change at each of its operations and returns the number of cuts.
fn interrupt(
    (old_id, new_compression, old, new): (u8, Compression, &Vec<u8>, Option<&Vec<u8>>),
    neighbors: &[Vec<u8>; 3],
) -> usize {
    // The starting files are written once, then copied: creating a directory per cut is expensive.
    let dir = Dir::new();
    let mut region = small_threshold(&dir, old_id);
    region.write(at(1), &neighbors[0]).unwrap();
    region.write(at(3), &neighbors[1]).unwrap();
    region.write(at(0), old).unwrap();
    drop(region);
    let files = || {
        fs::read_dir(&dir.0)
            .unwrap()
            .map(|entry| entry.unwrap().path())
    };
    let template: Vec<_> = files()
        .map(|path| (path.clone(), fs::read(path).unwrap()))
        .collect();

    let mut interrupted = 0;
    for step in 0.. {
        for part in [0, 1, 2, 4] {
            files().for_each(|path| fs::remove_file(path).unwrap());
            for (path, bytes) in &template {
                fs::write(path, bytes).unwrap();
            }
            let mut region = small_threshold(&dir, old_id);
            region.compression = new_compression.id();
            region.faults.cut = Some((step, part));
            let done = match new {
                Some(new) => region.write(at(0), new),
                None => region.remove(at(0)),
            };
            let case = format!("{old_id}->{new_compression:?} {step}/{part}");
            let check = |region: &mut RegionFile| {
                let read = region.read(at(0)).expect(&case);
                let is_old = read.as_ref() == Some(old);
                let is_new = read.as_ref() == new;
                assert!(is_new || (done.is_err() && is_old), "{case}");
                assert_eq!(region.read(at(1)).unwrap().unwrap(), neighbors[0]);
                assert_eq!(region.read(at(3)).unwrap().unwrap(), neighbors[1]);
            };
            // Hard stop: the disk as left, reread by another instance.
            check(&mut small_threshold(&dir, 2));
            // Write error: the same instance continues.
            region.faults.cut = None;
            check(&mut region);
            region.write(at(2), &neighbors[2]).unwrap();
            for region in [&mut region, &mut small_threshold(&dir, 2)] {
                check(region);
                assert_eq!(region.read(at(2)).unwrap().unwrap(), neighbors[2]);
            }
            // No operation to cut at this step: the previous one was the last.
            if done.is_ok() {
                return interrupted;
            }
            interrupted += 1;
        }
    }
    interrupted
}

/// Two failures in a row: the second replacement must not start from the state never written.
#[test]
fn repeated_failures_keep_a_complete_version() {
    let shapes = shapes(40);
    for (first, second) in [(0, 1), (1, 0), (1, 2), (2, 1)] {
        for step in 0..4 {
            let dir = Dir::new();
            let mut region = small_threshold(&dir, GZIP);
            region.write(at(0), &shapes[1]).unwrap();
            region.compression = 4;
            let mut allowed = vec![shapes[1].clone()];
            for (i, cut) in [(first, step), (second, 0), (second, 1), (second, 2)] {
                region.faults.cut = Some((cut, 0));
                let _ = region.write(at(0), &shapes[i]);
                allowed.push(shapes[i].clone());
                let read = small_threshold(&dir, 2).read(at(0)).unwrap().unwrap();
                assert!(allowed.contains(&read), "{first} {second} {step}");
            }
        }
    }
}

#[test]
fn an_external_chunk_keeps_its_compression_while_external() {
    let large = shapes(50)[1].clone();
    for old_id in [GZIP, 2, 3, 4] {
        for new in ALL {
            let dir = Dir::new();
            let mut region = small_threshold(&dir, old_id);
            region.write(at(0), &large).unwrap();
            region.compression = new.id();
            region.write(at(0), &large).unwrap();
            let file = fs::read(dir.mca()).unwrap();
            let sector = (u32::from_be_bytes(file[..4].try_into().unwrap()) >> 8) as usize;
            assert_eq!(file[sector * 4096 + 4], 0x80 | old_id);
            assert_eq!(region.read(at(0)).unwrap().unwrap(), large);
            // Internal again, it takes the configured compression.
            region.write(at(0), b"x").unwrap();
            let file = fs::read(dir.mca()).unwrap();
            let sector = (u32::from_be_bytes(file[..4].try_into().unwrap()) >> 8) as usize;
            assert_eq!(file[sector * 4096 + 4], new.id());
        }
    }
}

#[test]
fn a_failed_header_write_keeps_the_entry() {
    let dir = Dir::new();
    let mut region = dir.open(Compression::None);
    region.write(at(0), &[1; 5000]).unwrap();
    // Deletion: the failure must not make the next one believe there is nothing left.
    region.faults.cut = Some((0, 0));
    region.remove(at(0)).unwrap_err();
    region.faults.cut = None;
    assert!(region.has_chunk(at(0)));
    // A failed write reserves the sectors the disk may point to.
    region.faults.cut = Some((1, 4));
    region.write(at(0), &[2; 5000]).unwrap_err();
    // The data of the second chunk is written, not its header.
    region.faults.cut = Some((1, 0));
    region.write(at(1), &[3; 5000]).unwrap_err();
    let mut reopened = dir.open(Compression::None);
    assert_eq!(reopened.read(at(0)).unwrap().unwrap(), [2; 5000]);
    // Freed as soon as a header is written.
    region.faults.cut = None;
    region.write(at(1), &[3; 10]).unwrap();
    region.write(at(2), &[4; 5000]).unwrap();
    assert!(fs::metadata(dir.mca()).unwrap().len() <= 9 * 4096);
    region.remove(at(0)).unwrap();
    assert_eq!(dir.open(Compression::None).read(at(0)).unwrap(), None);
}

fn assert_corrupt(result: Result<Option<Vec<u8>>, Error>) {
    match result {
        Err(Error::Corrupt(_)) => {}
        other => panic!("expected: corrupt, got: {other:?}"),
    }
}

fn assert_io(result: Result<Option<Vec<u8>>, Error>) {
    match result {
        Err(Error::Io(_)) => {}
        other => panic!("expected: I/O error, got: {other:?}"),
    }
}

fn assert_unsupported(result: Result<Option<Vec<u8>>, Error>) {
    match result {
        Err(Error::Unsupported(_)) => {}
        other => panic!("expected: unsupported, got: {other:?}"),
    }
}

#[test]
fn an_oversized_chunk_is_unsupported_and_left_intact() {
    // Several LZ4 blocks, so that the limit is also crossed after the first one.
    let data = samples()[2].clone();
    for id in [GZIP, 2, 3, 4] {
        for external in [false, true] {
            let dir = Dir::new();
            let mut region = dir.open(Compression::None);
            assert_eq!(region.max_bytes(), MAX_CHUNK_BYTES);
            region.compression = id;
            region.faults.external_sectors = external.then_some(1);
            region.write(at(0), &data).unwrap();
            let mcc = dir.0.join("c.0.0.mcc");
            assert_eq!(mcc.is_file(), external);
            let before = (fs::read(dir.mca()).unwrap(), fs::read(&mcc).ok());

            region.faults.max_bytes = Some(data.len() - 1);
            assert_unsupported(region.read(at(0)));
            assert!(region.has_chunk(at(0)));
            assert_eq!((fs::read(dir.mca()).unwrap(), fs::read(&mcc).ok()), before);
            region.faults.max_bytes = Some(data.len());
            assert_eq!(region.read(at(0)).unwrap().unwrap(), data);

            // Only a write requested by the caller replaces the chunk.
            region.faults.max_bytes = Some(data.len() - 1);
            region.write(at(0), b"new!").unwrap();
            assert_eq!(region.read(at(0)).unwrap().unwrap(), b"new!");
        }
    }
}

/// A stream damaged after the limit cannot be told apart from a sound chunk: no regeneration.
#[test]
fn damage_beyond_the_limit_is_unsupported() {
    let data = shapes(90)[2].clone();
    for id in [GZIP, 2, 4] {
        let mut stream = Vec::new();
        compress(id, &data, &mut stream).unwrap();
        stream.pop();
        assert_corrupt(decompress(id, &stream, data.len()).map(Some));
        assert_unsupported(decompress(id, &stream, 100).map(Some));
    }
}

#[test]
fn every_damaged_stream_is_corrupt() {
    let data = shapes(60)[2].clone();
    for id in [GZIP, 2, 4] {
        let mut stream = Vec::new();
        compress(id, &data, &mut stream).unwrap();
        for length in 0..stream.len() {
            assert_corrupt(decompress(id, &stream[..length], MAX_CHUNK_BYTES).map(Some));
        }
        assert_corrupt(decompress(id, &[0x55; 40], MAX_CHUNK_BYTES).map(Some));
        // The end carries the checksum (before the size in gzip, in the final block in LZ4).
        let last = stream.len() - if id == GZIP { 5 } else { 1 };
        stream[last] ^= 0x40;
        assert_corrupt(decompress(id, &stream, MAX_CHUNK_BYTES).map(Some));
    }
}

#[test]
fn external_file_failures() {
    let dir = Dir::new();
    let large = shapes(70)[1].clone();
    let mut region = small_threshold(&dir, 2);
    region.write(at(0), &large).unwrap();
    let mcc = dir.0.join("c.0.0.mcc");

    // Access denied, too many open files, sharing violation (Unix and Windows codes).
    for code in [13, 24, 4, 32] {
        region.faults.open_error = Some(code);
        assert_io(region.read(at(0)));
    }
    region.faults.open_error = None;

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let lock = fs::OpenOptions::new().read(true).share_mode(0).open(&mcc);
        assert_io(region.read(at(0)));
        drop(lock);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&mcc, fs::Permissions::from_mode(0o000)).unwrap();
        // Without effect for the superuser.
        if fs::File::open(&mcc).is_err() {
            assert_io(region.read(at(0)));
        }
        fs::set_permissions(&mcc, fs::Permissions::from_mode(0o644)).unwrap();
    }
    // A failure on metadata, even before opening.
    for code in [13, 24, 4, 32] {
        region.faults.metadata_error = Some(code);
        assert_io(region.read(at(0)));
    }
    region.faults.metadata_error = None;
    assert_eq!(region.read(at(0)).unwrap().unwrap(), large);

    let too_big = fs::File::create(&mcc).unwrap();
    too_big.set_len(MAX_CHUNK_BYTES as u64 + 1).unwrap();
    drop(too_big);
    region.faults.open_error = Some(13);
    // The size is rejected before opening.
    assert_unsupported(region.read(at(0)));
    region.faults.open_error = None;
    fs::remove_file(&mcc).unwrap();
    assert_corrupt(region.read(at(0)));
    fs::create_dir(&mcc).unwrap();
    assert_corrupt(region.read(at(0)));
}

#[test]
fn an_unreadable_region_file_is_an_io_error() {
    let dir = Dir::new();
    let mut storage = RegionStorage::new(&dir.0, Compression::Deflate, false);
    storage.write(at(0), b"x").unwrap();
    storage.cache.clear();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(dir.mca());
        assert_io(storage.read(at(0)));
        drop(lock);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::metadata(dir.mca()).is_err() {
            assert_io(storage.read(at(0)));
        }
        fs::set_permissions(&dir.0, fs::Permissions::from_mode(0o755)).unwrap();
    }
    // The failure is not cached as an absence.
    assert_eq!(storage.read(at(0)).unwrap().unwrap(), b"x");
}

#[test]
fn external_threshold_and_size_limit() {
    let dir = Dir::new();
    let mut region = dir.open(Compression::None);
    let mcc = dir.0.join("c.0.0.mcc");
    // 5 header bytes: at most 255 sectors stay internal.
    let mut data = vec![7; 255 * 4096 - 5];
    region.write(at(0), &data).unwrap();
    assert!(!mcc.exists());
    data.push(7);
    region.write(at(0), &data).unwrap();
    assert!(mcc.is_file());
    region.remove(at(0)).unwrap();
    assert!(!mcc.exists());
    let error = region
        .write(at(0), &vec![0; MAX_CHUNK_BYTES + 1])
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
}

#[test]
fn corrupt_entries_do_not_lose_other_chunks() {
    let dir = Dir::new();
    let mut region = dir.open(Compression::None);
    region.write(at(0), b"intact").unwrap();
    region.write(at(1), b"other").unwrap();
    region.close().unwrap();
    let good = fs::read(dir.mca()).unwrap();

    let patched = |position: usize, bytes: &[u8]| {
        let mut file = good.clone();
        file[position..position + bytes.len()].copy_from_slice(bytes);
        fs::write(dir.mca(), file).unwrap();
        dir.open(Compression::None)
    };
    let second = 3 * 4096;
    // Wrong, negative or zero length; unknown compression; missing `.mcc`.
    for bytes in [
        &[0, 1, 0, 0, 3][..],
        &[0xff, 0, 0, 0, 3],
        &[0x80, 0, 0, 0, 3],
        &[0, 0, 0, 0, 3],
        &[0, 0, 0, 6, 9],
        &[0, 0, 0, 1, 0x82],
    ] {
        let mut region = patched(second, bytes);
        assert_corrupt(region.read(at(1)));
        assert_eq!(region.read(at(0)).unwrap().unwrap(), b"intact");
    }
    // Entries pointing at the header, empty, or outside the file.
    for entry in [[0, 0, 1, 1], [0, 0, 3, 0], [0, 0, 200, 1]] {
        let mut region = patched(4, &entry);
        assert_eq!(region.read(at(1)).unwrap(), None);
        assert_eq!(region.read(at(0)).unwrap().unwrap(), b"intact");
    }
    // Two entries on the same sector: deleting one does not free that sector.
    let mut region = patched(4, &[0, 0, 2, 1]);
    region.remove(at(1)).unwrap();
    region.write(at(2), b"new!").unwrap();
    assert_eq!(region.read(at(0)).unwrap().unwrap(), b"intact");
}

#[test]
fn fuzzed_headers_and_sectors_never_panic() {
    let dir = Dir::new();
    let mut random = Random(3);
    for compression in ALL {
        fs::write(dir.mca(), []).unwrap();
        let mut region = dir.open(compression);
        for x in 0..4 {
            region.write(at(x), &b"filler".repeat(1000)).unwrap();
        }
        region.close().unwrap();
        let good = fs::read(dir.mca()).unwrap();
        for _ in 0..200 {
            let mut file = good.clone();
            for _ in 0..1 + random.next(6) {
                // Half of the hits target the entries and the starts of used sectors.
                let position = match random.next(4) {
                    0 => random.next(16),
                    1 => 8192 + 4096 * random.next(4) + random.next(32),
                    _ => random.next(file.len() as u64),
                } as usize;
                if let Some(byte) = file.get_mut(position) {
                    *byte = random.next(256) as u8;
                }
            }
            if random.next(4) == 0 {
                file.truncate(random.next(file.len() as u64) as usize);
            }
            fs::write(dir.mca(), file).unwrap();
            let mut region = dir.open(compression);
            for x in 0..5 {
                let _ = region.read(at(x));
            }
            region.write(at(0), b"new!").unwrap();
            assert_eq!(region.read(at(0)).unwrap().unwrap(), b"new!");
        }
    }
    for id in 0..=255 {
        for length in 0..64 {
            let _ = decompress(id, &random.bytes(length), MAX_CHUNK_BYTES);
        }
    }
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// Stream produced by `LZ4BlockOutputStream` (lz4-java 1.12.1-mojang) for `LZ4_PLAIN`.
const LZ4_PLAIN: &[u8] = b"BlazerodBlazerodBlazerodBlazerodBlazerodBlazerod";
const LZ4_VANILLA: &str = "4c5a34426c6f636b26120000003000000072be200e8f426c617a65726f64080010507a65726f644c5a34426c6f636b16000000000000000000000000";

#[test]
fn reads_and_writes_the_lz4_java_block_format() {
    let vanilla = hex(LZ4_VANILLA);
    assert_eq!(decompress(4, &vanilla, MAX_CHUNK_BYTES).unwrap(), LZ4_PLAIN);
    // Without the final block, or with a wrong checksum, lz4-java rejects it.
    decompress(4, &vanilla[..vanilla.len() - 21], MAX_CHUNK_BYTES).unwrap_err();
    let mut wrong = vanilla.clone();
    wrong[17] ^= 1;
    decompress(4, &wrong, MAX_CHUNK_BYTES).unwrap_err();

    let mut ours = Vec::new();
    compress(4, b"short", &mut ours).unwrap();
    assert_eq!(&ours[..9], b"LZ4Block\x16");
    assert_eq!(ours.len(), 21 + 5 + 21);
}

/// Stream produced by `java.util.zip.GZIPOutputStream` for `LZ4_PLAIN`.
const GZIP_VANILLA: &str = "1f8b08000000000000ff73ca49ac4a2dca4f712292060045fc8ca930000000";

#[test]
fn reads_the_java_gzip_format() {
    assert_eq!(
        decompress(GZIP, &hex(GZIP_VANILLA), MAX_CHUNK_BYTES).unwrap(),
        LZ4_PLAIN
    );
}

/// Stream of `RegionFileVersion.wrap` (vanilla 26.4.1 classes, lz4-java 1.12.1-mojang): three
/// compressed blocks, then one block that LZ4 could not shrink.
const LZ4_REPEAT: &str = include_str!("lz4_repeat.hex");
const NOISE: &str = "1667239482dabcec3453ff1f9578feecbdcb041652abbab262d78a14d2742bed\
                     2f107d1cd427d38ac9922b12226facc6";
const NOISE_LZ4: &str = "4c5a34426c6f636b163000000030000000a55d50061667239482dabcec3453ff\
                         1f9578feecbdcb041652abbab262d78a14d2742bed2f107d1cd427d38ac9922b\
                         12226facc64c5a34426c6f636b16000000000000000000000000";
const ZLIB_VANILLA: &str = "789c73ca49ac4a2dca4f7122920600d3371333";

/// STO-0027: each `RegionFileVersion` compression is read as vanilla writes it, and rewritten under
/// the same identifier.
#[test]
fn every_region_compression_reads_vanilla_streams() {
    let plain = b"chunk".repeat(30_000);
    let repeat = hex(LZ4_REPEAT.trim());
    assert_eq!(decompress(4, &repeat, MAX_CHUNK_BYTES).unwrap(), plain);
    let noise = hex(NOISE);
    let vanilla = hex(NOISE_LZ4);
    assert_eq!(decompress(4, &vanilla, MAX_CHUNK_BYTES).unwrap(), noise);
    // A block kept raw comes out bit for bit as from lz4-java.
    let mut ours = Vec::new();
    compress(4, &noise, &mut ours).unwrap();
    assert_eq!(ours, vanilla);
    for (id, stream) in [
        (GZIP, GZIP_VANILLA),
        (2, ZLIB_VANILLA),
        (3, "426c617a65726f64"),
    ] {
        let expected: &[u8] = if id == 3 { b"Blazerod" } else { LZ4_PLAIN };
        let read = decompress(id, &hex(stream), MAX_CHUNK_BYTES).unwrap();
        assert_eq!(read, expected, "{id}");
    }
    for id in [GZIP, 2, 3, 4] {
        let mut ours = Vec::new();
        compress(id, &plain, &mut ours).unwrap();
        let read = decompress(id, &ours, MAX_CHUNK_BYTES).unwrap();
        assert_eq!(read, plain, "{id}");
    }
}

/// The configuration chooses the identifier written; the file says how to be read.
#[test]
fn the_configured_compression_is_written_and_any_is_read() {
    let dir = Dir::new();
    for (i, name, id) in [(0, "deflate", 2), (1, "none", 3), (2, "lz4", 4)] {
        let mut region = dir.open(Compression::from_option(name).unwrap());
        region.write(at(i), b"chunk").unwrap();
        region.close().unwrap();
        let file = fs::read(dir.mca()).unwrap();
        assert_eq!(file[(2 + i as usize) * 4096 + 4], id, "{name}");
    }
    let mut region = dir.open(Compression::Deflate);
    for i in 0..3 {
        assert_eq!(region.read(at(i)).unwrap().unwrap(), b"chunk");
    }
}

/// A custom compression is not corrupted: nothing allows regenerating it.
#[test]
fn a_custom_compression_is_unsupported() {
    let dir = Dir::new();
    let mut region = dir.open(Compression::None);
    region.write(at(0), b"chunk").unwrap();
    region.close().unwrap();
    let mut file = fs::read(dir.mca()).unwrap();
    file[2 * 4096 + 4] = 127;
    fs::write(dir.mca(), &file).unwrap();
    let read = dir.open(Compression::None).read(at(0));
    assert!(matches!(read, Err(Error::Unsupported(_))), "{read:?}");
    assert_eq!(fs::read(dir.mca()).unwrap(), file);
}

#[test]
fn storage_bounds_open_files_and_lists_chunks() {
    let dir = Dir::new();
    let folder = dir.0.join("region");
    let mut storage = RegionStorage::new(&folder, Compression::Deflate, true);
    assert_eq!(storage.read(at(0)).unwrap(), None);
    storage.remove(at(0)).unwrap();
    assert_eq!(storage.chunks().unwrap(), []);
    assert!(!folder.exists());

    let positions: Vec<ChunkPos> = (-150..150).map(|r| at(r * 32 - 1)).collect();
    for &pos in &positions {
        storage.write(pos, &pos.x.to_be_bytes()).unwrap();
    }
    assert_eq!(storage.cache.len(), 256);
    // Evicted files are closed: padded to a whole sector.
    let first = fs::metadata(folder.join("r.-151.0.mca")).unwrap().len();
    assert_eq!(first % 4096, 0);
    assert_eq!(storage.chunks().unwrap(), positions);
    for &pos in &positions {
        assert_eq!(storage.read(pos).unwrap().unwrap(), pos.x.to_be_bytes());
    }
    storage.flush().unwrap();
    storage.close().unwrap();
}

#[test]
fn option_names() {
    assert_eq!(Compression::from_option("lz4"), Some(Compression::Lz4));
    assert_eq!(Compression::from_option("gzip"), None);
    assert_eq!(Compression::default(), Compression::Deflate);
}

#[test]
fn ignored_entries_and_corrupt_chunks_are_logged() {
    logged::install();
    let dir = Dir::new();
    // Three impossible entries and one pointing to an empty sector, in a truncated header.
    let mut header = [1u32 << 8 | 1, 2 << 8, 9 << 8 | 1, 2 << 8 | 1]
        .map(u32::to_be_bytes)
        .concat();
    header.resize(8_192, 0);
    fs::write(dir.mca(), &header[..4096]).unwrap();
    drop(dir.open(Compression::Deflate));
    header.resize(3 * 4_096, 0);
    fs::write(dir.mca(), &header).unwrap();
    assert!(dir.open(Compression::Deflate).read(at(3)).is_err());

    for (level, text) in [
        (Level::Warn, "has truncated header: 4096"),
        (Level::Warn, "at index: 0; sector 1 overlaps with header"),
        (Level::Warn, "at index: 1; size has to be > 0"),
        (Level::Warn, "at index: 2; sector 9 is out of bounds"),
        (Level::Error, "Chunk [3, 0] of "),
    ] {
        logged::assert_logged(level, text);
    }
}

#[test]
fn external_chunks_are_logged() {
    logged::install();
    let dir = Dir::new();
    let mut region = dir.open(Compression::None);
    region.write(at(0), &samples()[3]).unwrap();
    region.close().unwrap();
    logged::assert_logged(Level::Warn, "Saving oversized chunk [0, 0] (");

    // The length of the reference to the `.mcc` also announces an internal stream.
    let mut file = fs::read(dir.mca()).unwrap();
    file[2 * 4096 + 3] = 2;
    fs::write(dir.mca(), file).unwrap();
    dir.open(Compression::None).read(at(0)).unwrap();
    logged::assert_logged(Level::Warn, "Chunk has both internal and external streams");
}

#[test]
fn readers_of_a_directory_share_the_limit_of_open_files() {
    let dir = Dir::new();
    for (readers, kept) in [(1, 256), (12, 21), (1000, 1)] {
        let mut storage = RegionStorage::read_only(&dir.0).one_of(readers);
        for region in 0..300 {
            assert!(storage.read(at(32 * region)).unwrap().is_none());
        }
        assert_eq!(storage.cache.len(), kept, "{readers}");
    }
}

/// Until they are published, the files show the old chunks whole, however many writes
/// follow: no sector they point to is written over.
#[test]
fn held_writes_leave_the_old_chunks_until_published() {
    let dir = Dir::new();
    let mut region = RegionStorage::new(&dir.0, Compression::None, true);
    for x in 0..4 {
        region.write(at(x), &[x as u8; 5000]).unwrap();
    }
    let read = |x| {
        let mut reader = RegionStorage::read_only(&dir.0);
        reader.read(at(x)).unwrap().unwrap()
    };

    region.hold();
    for round in 1..3 {
        for x in 0..4 {
            region.write(at(x), &[10 * round + x as u8; 5000]).unwrap();
        }
    }
    assert_eq!(region.read(at(2)).unwrap().unwrap(), [22; 5000]);
    for x in 0..4 {
        assert_eq!(read(x), [x as u8; 5000]);
    }

    region.publish().unwrap();
    for x in 0..4 {
        assert_eq!(read(x), [20 + x as u8; 5000]);
    }
}

/// A held write does not wait for the disk.
#[test]
fn held_writes_wait_for_the_disk_once_published() {
    let dir = Dir::new();
    let mut region = RegionFile::open(&dir.mca(), &dir.0, Compression::Deflate, true).unwrap();
    region.write(at(0), b"first").unwrap();
    let synced = region.faults.syncs;
    region.hold();
    for x in 0..8 {
        region.write(at(x), b"held").unwrap();
    }
    assert_eq!(region.faults.syncs, synced);
    region.publish().unwrap();
    assert_eq!(region.faults.syncs, synced);
}

/// A header on disk may still point to an `.mcc`: it is not removed before the header
/// points elsewhere, so such a write is not held.
#[test]
fn a_held_write_over_an_external_chunk_never_leaves_it_unreadable() {
    let dir = Dir::new();
    let mut region = RegionStorage::new(&dir.0, Compression::None, true);
    region.write(at(0), &samples()[3]).unwrap();

    region.hold();
    region.write(at(0), b"small").unwrap();
    let mut reader = RegionStorage::read_only(&dir.0);
    assert_eq!(reader.read(at(0)).unwrap().unwrap(), b"small");
    region.publish().unwrap();
}

/// A header which cannot be written leaves the file as the disk has it, not held: the
/// write which follows reaches the disk.
#[test]
fn a_failed_publish_leaves_nothing_held() {
    let dir = Dir::new();
    let mut region = RegionFile::open(&dir.mca(), &dir.0, Compression::None, true).unwrap();
    region.write(at(0), b"old").unwrap();
    region.hold();
    region.write(at(0), b"new").unwrap();
    region.faults.cut = Some((0, 0));
    assert!(region.publish().is_err());
    region.faults.cut = None;
    assert_eq!(region.read(at(0)).unwrap().unwrap(), b"old");
    region.write(at(1), b"after").unwrap();
    let mut reader = RegionFile::open_read_only(&dir.mca(), &dir.0).unwrap();
    assert_eq!(reader.read(at(0)).unwrap().unwrap(), b"old");
    assert_eq!(reader.read(at(1)).unwrap().unwrap(), b"after");
}

/// A file which cannot be flushed does not keep the others from it.
#[test]
fn every_file_is_flushed_even_after_one_which_fails() {
    let dir = Dir::new();
    let mut storage = RegionStorage::new(&dir.0, Compression::None, true);
    storage.hold();
    for x in [0, 32, 64] {
        storage.write(at(x), b"chunk").unwrap();
    }
    let middle = dir.0.join("r.1.0.mca");
    faults::fail(&middle, Step::Flush, 0, 1);
    assert!(storage.flush().is_err());
    assert_eq!(faults::clear(&middle), 0);
    let synced = storage
        .cache
        .iter()
        .filter_map(|(_, region)| region.as_ref());
    let synced: usize = synced.map(|region| region.faults.syncs).sum();
    assert_eq!(synced, 2);
    storage.discard();
    assert!(storage.read(at(0)).unwrap().is_none());
}

/// A file closed to make room would publish its part of a batch: none is while held.
#[test]
fn a_held_file_is_not_closed_to_make_room() {
    let dir = Dir::new();
    let mut storage = RegionStorage::new(&dir.0, Compression::None, true).one_of(256);
    storage.hold();
    storage.write(at(0), b"first").unwrap();
    storage.write(at(32), b"second").unwrap();
    let mut reader = RegionStorage::read_only(&dir.0);
    assert!(reader.read(at(0)).unwrap().is_none());
    storage.publish().unwrap();
    let mut reader = RegionStorage::read_only(&dir.0);
    assert_eq!(reader.read(at(0)).unwrap().unwrap(), b"first");
}

/// Sectors freed by a batch are used again by the next ones: a file written over and over
/// stops growing, at the chunks it holds and about one batch.
#[test]
fn a_file_written_over_and_over_by_batches_stops_growing() {
    let dir = Dir::new();
    let size = |held: bool| {
        let name = dir.0.join(format!("{held}"));
        let mut storage = RegionStorage::new(&name, Compression::None, false);
        let sizes: Vec<u64> = (0..6)
            .map(|round| {
                for batch in 0..4 {
                    if held {
                        storage.hold();
                    }
                    for x in 0..64 {
                        let pos = ChunkPos {
                            x: x % 32,
                            z: batch * 2 + x / 32,
                        };
                        storage.write(pos, &[round; 5000]).unwrap();
                    }
                    storage.publish().unwrap();
                }
                fs::metadata(name.join("r.0.0.mca")).unwrap().len() / 4096
            })
            .collect();
        sizes
    };
    let (one_by_one, held) = (size(false), size(true));
    println!("sectors after each round: one by one {one_by_one:?}, by batches {held:?}");
    // 256 chunks of two sectors and the header, then one batch of 64.
    assert_eq!(held[5], held[1]);
    assert!(held[5] <= 2 + 2 * (256 + 64), "{held:?}");
}

/// A sector freed by a batch is out of use until its header is on the disk: a power cut
/// before that leaves a header which still points to it.
#[test]
fn a_sector_freed_by_a_batch_waits_for_its_header_to_be_on_disk() {
    let dir = Dir::new();
    let mut region = RegionStorage::new(&dir.0, Compression::None, true);
    region.write(at(0), &[1; 5000]).unwrap();
    region.hold();
    region.write(at(0), &[2; 5000]).unwrap();
    region.publish().unwrap();
    let old = || fs::read(dir.0.join("r.0.0.mca")).unwrap()[8192..16384].to_vec();
    let before = old();
    region.write(at(1), &[3; 5000]).unwrap();
    assert_eq!(before, old());
}

/// The header published early for an `.mcc` waits for the chunks it points to, as that
/// of a batch does.
#[test]
fn an_early_header_waits_for_its_chunks_to_be_on_disk() {
    let dir = Dir::new();
    let mut region = RegionStorage::new(&dir.0, Compression::None, true);
    region.write(at(0), &samples()[3]).unwrap();
    region.hold();
    region.write(at(1), b"held").unwrap();
    let file = dir.mca();
    faults::fail(&file, Step::Flush, 0, 1);
    assert!(region.write(at(0), b"small").is_err());
    assert_eq!(faults::clear(&file), 0);
    let mut reader = RegionStorage::read_only(&dir.0);
    assert!(reader.read(at(1)).unwrap().is_none());
}

/// A header which failed may be on the disk all the same: what it points to is not
/// written over before the next one.
#[test]
fn the_sectors_of_a_failed_header_stay_reserved() {
    let dir = Dir::new();
    let mut region = RegionFile::open(&dir.mca(), &dir.0, Compression::None, true).unwrap();
    region.write(at(0), b"old").unwrap();
    region.hold();
    region.write(at(0), b"new").unwrap();
    // Written whole, and reported as failed.
    region.faults.cut = Some((0, 4));
    assert!(region.publish().is_err());
    // The next write is cut before its own header.
    region.faults.cut = Some((1, 0));
    assert!(region.write(at(1), b"other").is_err());
    let mut reader = RegionFile::open_read_only(&dir.mca(), &dir.0).unwrap();
    assert_eq!(reader.read(at(0)).unwrap().unwrap(), b"new");
}
