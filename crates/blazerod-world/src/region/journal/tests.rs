use std::sync::atomic::{AtomicUsize, Ordering};

use super::super::Compression;
use super::*;

fn test_dir(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = format!("blazerod-{name}-{}-{n}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Three chunks in two region files; the last one has never been written.
const CHUNKS: [ChunkPos; 3] = [
    ChunkPos { x: 0, z: 0 },
    ChunkPos { x: 31, z: 5 },
    ChunkPos { x: 32, z: 5 },
];

struct World {
    dir: PathBuf,
    folder: PathBuf,
    journal: PathBuf,
}

impl World {
    /// The first two chunks hold `old`.
    fn new(name: &str) -> Self {
        let dir = test_dir(name);
        let folder = dir.join("region");
        fs::create_dir_all(&folder).unwrap();
        let world = Self {
            journal: dir.join(NAME),
            folder,
            dir,
        };
        for pos in &CHUNKS[..2] {
            world.regions().write(*pos, b"old").unwrap();
        }
        world
    }

    fn regions(&self) -> RegionStorage {
        RegionStorage::new(&self.folder, Compression::Deflate, false)
    }

    fn held(&self) -> Vec<Option<Vec<u8>>> {
        let mut regions = self.regions();
        let read = |&pos| regions.read(pos).unwrap();
        CHUNKS.iter().map(read).collect()
    }

    fn record(&self) {
        record(&self.journal, &mut self.regions(), &new(), true).unwrap();
    }

    fn recover(&self) -> Recovery {
        recover(&self.journal, &mut self.regions(), kept).unwrap()
    }

    fn file(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    /// Changes the bytes of the first region file.
    fn patch(&self, at: usize, bytes: &[u8]) -> Vec<u8> {
        let region = self.file("r.0.0.mca");
        let mut file = fs::read(&region).unwrap();
        file[at..at + bytes.len()].copy_from_slice(bytes);
        fs::write(region, &file).unwrap();
        file
    }
}

/// Where the tests copy a file to.
fn copy_of(file: &Path) -> PathBuf {
    beside(file, ".kept")
}

fn kept(file: &Path) -> io::Result<()> {
    if file.exists() {
        fs::copy(file, copy_of(file))?;
    }
    Ok(())
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn new() -> Vec<(ChunkPos, Vec<u8>)> {
    CHUNKS.iter().map(|&pos| (pos, b"new".to_vec())).collect()
}

fn all(content: &[u8]) -> Vec<Option<Vec<u8>>> {
    vec![Some(content.to_vec()); 3]
}

fn old() -> Vec<Option<Vec<u8>>> {
    vec![Some(b"old".to_vec()), Some(b"old".to_vec()), None]
}

/// A kill while the journal is being written, after it, after each chunk, and after the
/// last one: all the chunks are old, or all new.
#[test]
fn a_kill_at_any_step_gives_all_or_nothing() {
    let world = World::new("journal-cut");
    fs::write(beside(&world.journal, ".tmp"), &MAGIC[..7]).unwrap();
    assert_eq!(world.recover(), Recovery::Nothing);
    assert_eq!(world.held(), old());
    for written in 0..=3 {
        let world = World::new(&format!("journal-kill-{written}"));
        world.record();
        for (pos, nbt) in &new()[..written] {
            world.regions().write(*pos, nbt).unwrap();
        }
        assert_eq!(world.recover(), Recovery::Replayed(3), "{written} written");
        assert_eq!(world.held(), all(b"new"), "{written} written");
        assert!(!world.journal.exists());
        // What is edited from now on is never brought back.
        world.regions().write(CHUNKS[0], b"edited").unwrap();
        assert_eq!(world.recover(), Recovery::Nothing);
        assert_eq!(world.held()[0], Some(b"edited".to_vec()));
    }
}

/// A chunk saved by someone else since the journal was made is never written over, nor
/// are the others: by vanilla after our kill, by a tool, or by the player's edits.
#[test]
fn a_journal_older_than_a_chunk_is_set_aside() {
    for (name, changed) in [("first", 0), ("last", 2)] {
        let world = World::new(&format!("journal-newer-{name}"));
        world.record();
        world.regions().write(CHUNKS[1], b"new").unwrap();
        world.regions().write(CHUNKS[changed], b"edited").unwrap();
        let before = world.held();
        let Recovery::SetAside(aside, why) = world.recover() else {
            panic!("replayed");
        };
        assert!(why.contains("written since"), "{why}");
        assert!(aside.exists() && !world.journal.exists());
        assert_eq!(world.held(), before);
    }
    // A chunk removed since, as from a copy of the world made by hand without it.
    let world = World::new("journal-removed");
    world.record();
    world.regions().remove(CHUNKS[0]).unwrap();
    assert!(matches!(world.recover(), Recovery::SetAside(..)));
    assert_eq!(world.held()[1], Some(b"old".to_vec()));
}

#[test]
fn a_damaged_journal_is_set_aside() {
    let world = World::new("journal-damaged");
    world.record();
    let whole = fs::read(&world.journal).unwrap();
    for damaged in [
        Vec::new(),
        whole[..whole.len() - 1].to_vec(),
        [&whole[..40], &[0], &whole[41..]].concat(),
    ] {
        fs::write(&world.journal, damaged).unwrap();
        let Recovery::SetAside(aside, why) = world.recover() else {
            panic!("replayed");
        };
        assert_eq!(why, "it is damaged");
        fs::remove_file(aside).unwrap();
        assert_eq!(world.held(), old());
    }
}

/// A chunk a torn write left unreadable is written again, over a copy of its files: it may
/// as well be a newer chunk whose `.mcc` was left out of a copy of the world.
#[test]
fn an_unreadable_chunk_is_written_over_once_copied() {
    let world = World::new("journal-torn");
    world.record();
    // The stream of the chunk in the third sector.
    let torn = world.patch(2 * 4096 + 5, &[0; 4]);
    assert!(world.regions().read(CHUNKS[0]).is_err());
    // Without a copy, nothing is written.
    let full = |_: &Path| Err(io::Error::other("disk full"));
    recover(&world.journal, &mut world.regions(), full).unwrap_err();
    assert_eq!(fs::read(world.file("r.0.0.mca")).unwrap(), torn);
    assert!(world.journal.exists());
    assert_eq!(world.recover(), Recovery::Replayed(3));
    assert_eq!(world.held(), all(b"new"));
    assert_eq!(fs::read(copy_of(&world.file("r.0.0.mca"))).unwrap(), torn);
}

/// Writing into a region file drops the entries of its header which could not be read, of
/// chunks which are not in the journal too: the file is copied first.
#[test]
fn a_damaged_region_file_is_copied_before_it_is_written() {
    let world = World::new("journal-header");
    world.record();
    // The entry of a chunk past the end of the file.
    let damaged = world.patch(4, &0x00ff_ff01_u32.to_be_bytes());
    assert_eq!(world.recover(), Recovery::Replayed(3));
    assert_eq!(world.held(), all(b"new"));
    assert_eq!(
        fs::read(copy_of(&world.file("r.0.0.mca"))).unwrap(),
        damaged
    );
    // A sound file is not copied.
    assert!(!copy_of(&world.file("r.1.0.mca")).exists());
}

/// The `.mcc` beside a chunk which no header names is removed by its write: it is copied.
#[test]
fn an_orphan_external_file_is_copied() {
    let world = World::new("journal-orphan");
    world.record();
    let external = world.file("c.32.5.mcc");
    fs::write(&external, b"a chunk of another copy").unwrap();
    assert_eq!(world.recover(), Recovery::Replayed(3));
    let copy = fs::read(copy_of(&external)).unwrap();
    assert_eq!(copy, b"a chunk of another copy");
}

/// A chunk whose content cannot be judged is neither recorded nor written over.
#[test]
fn a_foreign_chunk_is_never_written_over() {
    let world = World::new("journal-foreign");
    world.record();
    // Its `before` as a journal would hold it if it had been recorded foreign.
    let mut journal = fs::read(&world.journal).unwrap();
    let body = journal.len() - 8;
    journal[MAGIC.len() + 12..MAGIC.len() + 24].copy_from_slice(&FOREIGN);
    let sum = checksum(&journal[..body]).to_le_bytes();
    journal[body..].copy_from_slice(&sum);
    // A custom compression.
    let foreign = world.patch(2 * 4096 + 4, &[127]);
    fs::write(&world.journal, &journal).unwrap();
    assert!(matches!(world.recover(), Recovery::SetAside(..)));
    assert_eq!(fs::read(world.file("r.0.0.mca")).unwrap(), foreign);
    let error = record(&world.journal, &mut world.regions(), &new(), true).unwrap_err();
    assert!(error.to_string().contains("cannot be judged"), "{error}");
    assert!(!world.journal.exists());
}

#[test]
fn what_could_not_be_replayed_is_not_recorded() {
    let world = World::new("journal-refused");
    let record =
        |chunks: &[(ChunkPos, Vec<u8>)]| record(&world.journal, &mut world.regions(), chunks, true);
    let twice = [new(), new()].concat();
    let large = vec![(CHUNKS[0], vec![0; LARGEST + 1])];
    for (chunks, why) in [(twice, "twice"), (large, "too large")] {
        let error = record(&chunks).unwrap_err();
        assert!(error.to_string().contains(why), "{error}");
        assert!(!world.journal.exists());
    }
    // Nor over the journal of an unfinished group, unless the new one holds all of it.
    record(&new()[..2]).unwrap();
    let first = fs::read(&world.journal).unwrap();
    for chunks in [&new()[..1], &new()[1..]] {
        let error = record(chunks).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&world.journal).unwrap(), first);
    }
    record(&new()).unwrap();
    assert_eq!(world.recover(), Recovery::Replayed(3));
    // Nor over one which cannot be read.
    fs::write(&world.journal, b"cut").unwrap();
    record(&new()).unwrap_err();
}

/// A new journal which may not last is not left behind by an error: the caller takes it for
/// not recorded. One which took the place of another is kept.
#[test]
fn a_journal_whose_folder_cannot_be_synced_goes() {
    let world = World::new("journal-unsynced");
    world.record();
    let failed = || Err(io::Error::other("sync"));
    settle(&world.journal, false, Ok(())).unwrap();
    assert!(world.journal.exists());
    settle(&world.journal, true, failed()).unwrap_err();
    assert!(world.journal.exists());
    settle(&world.journal, false, failed()).unwrap_err();
    assert!(!world.journal.exists());
}

/// Only a forged file holds a chunk too large: kept, it would make each start fail.
#[test]
fn a_journal_with_a_chunk_too_large_is_set_aside() {
    let world = World::new("journal-forged");
    let mut journal = MAGIC.to_vec();
    journal.extend(1_u32.to_le_bytes());
    journal.extend([0; 8]);
    journal.extend(hash(b"old"));
    journal.extend((LARGEST as u32 + 1).to_le_bytes());
    journal.resize(journal.len() + LARGEST + 1, 0);
    journal.extend(checksum(&journal).to_le_bytes());
    fs::write(&world.journal, journal).unwrap();
    assert!(matches!(world.recover(), Recovery::SetAside(..)));
    assert_eq!(world.held(), old());
}
