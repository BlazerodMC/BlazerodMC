use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use super::*;
use crate::test_dir;

const POS: ChunkPos = ChunkPos { x: 3, z: -2 };

fn entity(uuid: i32, note: &str) -> Compound {
    let mut entity = Compound::new();
    entity.insert("UUID", Tag::IntArray(vec![0, 0, 0, uuid]));
    entity.insert("note", Tag::String(note.into()));
    entity
}

fn start(dir: &Path) -> EntityFiles {
    let disk = Arc::new(Disk::new(dir.to_owned()));
    EntityFiles::start(dir.to_owned(), Compression::Deflate, false, disk).unwrap()
}

fn write(files: &EntityFiles, entities: Vec<Compound>, whole: bool) {
    files.ask(vec![EntityJob::Write {
        pos: POS,
        entities,
        whole,
    }]);
}

/// Asks what `POS` holds, and waits for the thread to end.
fn stored(files: EntityFiles) -> Option<Vec<Compound>> {
    files.ask(vec![EntityJob::Read {
        pos: POS,
        request: 7,
    }]);
    let EntityFiles {
        jobs, read, thread, ..
    } = files;
    drop(jobs);
    thread.join().unwrap();
    read.try_iter().next().map(|(pos, request, entities)| {
        assert_eq!((pos, request), (POS, 7));
        entities
    })
}

#[test]
fn what_joins_a_file_replaces_the_same_uuid_and_keeps_the_rest() {
    let dir = test_dir("entities-join");
    let files = start(&dir);
    write(&files, vec![entity(1, "old"), entity(2, "kept")], true);
    write(&files, vec![entity(1, "new"), entity(3, "added")], false);
    let all = vec![entity(2, "kept"), entity(1, "new"), entity(3, "added")];
    assert_eq!(stored(files), Some(all));
}

#[test]
fn a_chunk_emptied_is_removed_from_its_file() {
    let dir = test_dir("entities-empty");
    let files = start(&dir);
    write(&files, vec![entity(1, "one")], true);
    write(&files, Vec::new(), true);
    assert_eq!(stored(files), Some(Vec::new()));
}

#[test]
fn a_corrupt_file_is_copied_before_it_is_written_over() {
    let dir = test_dir("entities-corrupt");
    let file = dir.join("r.0.-1.mca");
    let damaged = vec![0xAB; 8192 + 100];
    fs::write(&file, &damaged).unwrap();
    let disk = Arc::new(Disk::new(dir.to_path_buf()));
    disk.left.store(0, Ordering::Relaxed);
    let files =
        EntityFiles::start(dir.to_path_buf(), Compression::Deflate, false, disk.clone()).unwrap();
    write(&files, vec![entity(1, "new")], false);
    assert_eq!(stored(files), Some(vec![entity(1, "new")]));
    // `reportChunkLoadFailure`.
    assert_eq!(disk.take_warnings(), 1);
    let copies: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().contains(".corrupted_"))
        .collect();
    assert_eq!(copies.len(), 1);
    assert_eq!(fs::read(&copies[0]).unwrap(), damaged);
}

/// `EntityStorage.loadEntities`: a `Position` which is not the one asked for, or none, is
/// reported, and the entities are read all the same.
#[test]
fn a_misplaced_entity_chunk_is_reported() {
    for (i, (position, description)) in [
        (Some(vec![POS.x, POS.z]), None),
        (
            Some(vec![POS.x + 9, POS.z]),
            Some("Chunk found in invalid location"),
        ),
        (None, Some("Chunk load failure")),
    ]
    .into_iter()
    .enumerate()
    {
        let dir = test_dir(&format!("entities-misplaced-{i}"));
        let mut root = Compound::new();
        root.insert("DataVersion", Tag::Int(DATA_VERSION));
        if let Some(position) = position {
            root.insert("Position", Tag::IntArray(position));
        }
        let list = vec![Tag::Compound(entity(1, "one"))];
        root.insert("Entities", Tag::List(list.into_iter().collect()));
        let mut nbt = Vec::new();
        write_named(&root, &mut nbt);
        let mut regions = RegionStorage::new(&dir, Compression::Deflate, false);
        regions.write(POS, &nbt).unwrap();
        regions.close().unwrap();
        let disk = Arc::new(Disk::new(dir.to_path_buf()));
        disk.report_in(&dir);
        let files =
            EntityFiles::start(dir.to_path_buf(), Compression::Deflate, false, disk).unwrap();
        assert_eq!(stored(files), Some(vec![entity(1, "one")]));
        let reports = crate::disk::reports(&dir);
        match description {
            Some(description) => {
                let [report] = <[_; 1]>::try_from(reports).unwrap();
                assert!(report.contains(description), "{report}");
                assert!(report.contains("Storage: entities"), "{report}");
            }
            None => assert!(reports.is_empty(), "{reports:?}"),
        }
    }
}

#[test]
fn another_data_version_is_neither_read_nor_written() {
    let dir = test_dir("entities-version");
    let mut root = Compound::new();
    root.insert("DataVersion", Tag::Int(DATA_VERSION - 1));
    root.insert("Position", Tag::IntArray(vec![POS.x, POS.z]));
    let mut nbt = Vec::new();
    write_named(&root, &mut nbt);
    let mut regions = RegionStorage::new(&dir, Compression::Deflate, false);
    regions.write(POS, &nbt).unwrap();
    regions.close().unwrap();
    let file = dir.join("r.0.-1.mca");
    let before = fs::read(&file).unwrap();
    let disk = Arc::new(Disk::new(dir.to_path_buf()));
    disk.report_in(&dir);
    let files = EntityFiles::start(dir.to_path_buf(), Compression::Deflate, false, disk).unwrap();
    write(&files, vec![entity(1, "new")], false);
    assert_eq!(stored(files), None);
    assert_eq!(fs::read(&file).unwrap(), before);
    // Vanilla converts it and reports nothing.
    assert!(crate::disk::reports(&dir).is_empty());
}

#[test]
fn nothing_is_written_before_the_players_are() {
    let dir = test_dir("entities-order");
    let files = start(&dir);
    let (players, written) = mpsc::channel();
    files.ask_after(
        written,
        vec![EntityJob::Write {
            pos: POS,
            entities: vec![entity(1, "one")],
            whole: true,
        }],
    );
    thread::sleep(Duration::from_millis(200));
    assert!(!dir.join("r.0.-1.mca").exists());
    drop(players);
    assert_eq!(stored(files), Some(vec![entity(1, "one")]));
}

/// `reportChunkSaveFailure`: said once for a write, not for each of our retries.
#[test]
fn a_chunk_which_cannot_be_written_asks_about_the_disk_once() {
    let dir = test_dir("entities-low-disk");
    let file = dir.join("r.0.-1.mca");
    fs::create_dir(&file).unwrap();
    let disk = Arc::new(Disk::new(dir.to_path_buf()));
    disk.left.store(0, Ordering::Relaxed);
    disk.report_in(&dir);
    let mut files = Files::new(dir.to_path_buf(), Compression::Deflate, false, disk.clone());
    files.write(POS, vec![entity(1, "new")], true);
    assert_eq!(disk.take_warnings(), 1);
    let [report] = <[_; 1]>::try_from(crate::disk::reports(&dir)).unwrap();
    assert!(report.contains("Chunk save failure"), "{report}");
    assert!(report.contains("Storage: entities"), "{report}");
    files.retry();
    files.retry();
    assert_eq!(disk.take_warnings(), 0);
    // A new write is a new report.
    files.write(POS, vec![entity(1, "newer")], true);
    assert_eq!(disk.take_warnings(), 1);
    fs::remove_dir(&file).unwrap();
    files.retry();
    assert_eq!(disk.take_warnings(), 0);
    assert!(files.unwritten.is_empty());
}

#[test]
fn an_entity_too_deep_to_be_read_back_is_lost_alone() {
    let dir = test_dir("entities-deep");
    let files = start(&dir);
    // The entity and its `levels - 1` compounds below it.
    let deep = |uuid, levels: usize| {
        let mut held = Compound::new();
        for _ in 2..levels {
            let mut outer = Compound::new();
            outer.insert("a", Tag::Compound(held));
            held = outer;
        }
        let mut entity = entity(uuid, "deep");
        entity.insert("held", Tag::Compound(held));
        entity
    };
    let kept = deep(1, MAX_DEPTH - 2);
    write(&files, vec![deep(2, MAX_DEPTH - 1), kept.clone()], true);
    assert_eq!(stored(files), Some(vec![kept]));
}
