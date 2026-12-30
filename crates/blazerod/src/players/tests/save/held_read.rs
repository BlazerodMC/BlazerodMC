//! An item in a chunk whose entities are still being read when the chunk is saved, released, or
//! the server stops: it is written, beside what the file held.

use blazerod_nbt::write_named;
use blazerod_text::english_message;
use blazerod_world::region::Compression;

use super::*;

const AT: ChunkPos = ChunkPos { x: 0, z: 0 };

/// The items the tests spawn, far enough apart not to be taken for one another.
const STORED: [f64; 3] = [2.5, -60.0, 2.5];
const HELD: [f64; 3] = [13.5, -60.0, 13.5];
const AGAIN: [f64; 3] = [2.5, -60.0, 13.5];

/// The column of each item in the file of [`AT`].
fn columns(dir: &WorldDir) -> Vec<[i32; 2]> {
    let folder = dir.dimension_dir("minecraft:overworld").unwrap();
    let mut regions = RegionStorage::read_only(folder.join("entities"));
    let Ok(Some(nbt)) = regions.read(AT) else {
        return Vec::new();
    };
    let (root, _) = read_named(&nbt, u64::MAX).unwrap();
    let Some(Tag::List(items)) = root.get("Entities") else {
        return Vec::new();
    };
    let column = |item: &Tag| match item {
        Tag::Compound(item) => match item.get("Pos") {
            Some(Tag::List(pos)) => match pos[..] {
                [Tag::Double(x), _, Tag::Double(z)] => [x.floor() as i32, z.floor() as i32],
                _ => panic!("{pos:?}"),
            },
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    let mut columns: Vec<_> = items.iter().map(column).collect();
    columns.sort_unstable();
    columns
}

/// Waits for the file to hold the items spawned at `spawned`, each once.
fn filed(dir: &WorldDir, spawned: &[[f64; 3]]) {
    let mut expected: Vec<_> = spawned
        .iter()
        .map(|at| [at[0] as i32, at[2] as i32])
        .collect();
    expected.sort_unstable();
    let deadline = patient();
    while columns(dir) != expected {
        waited(deadline);
    }
}

/// Ticks until the ticket of the entry has expired, and the chunk is released.
fn release_chunk(players: &mut Players) {
    let deadline = patient();
    while players.game.has_chunk(AT) {
        waited(deadline);
        players.tick();
        players.receive();
    }
    assert!(players.game.items().is_empty());
}

/// A world whose file of [`AT`] holds an item, opened again with the entity thread held before
/// it reads, until the sender is dropped. The chunk is there, with a second item in it.
fn held(name: &str) -> (Scratch, World, Players, std::sync::mpsc::Sender<()>) {
    let (path, world, mut players, _requests) = flat(name, "");
    hold(&mut players, AT);
    players.game.spawn_item(STORED, stone());
    players.close();
    assert_eq!(items_filed(&world.dir, AT), 1);
    drop(world);
    let (world, mut players, _requests) = reopen(&path, "");
    let (release, blocked) = std::sync::mpsc::channel::<()>();
    players.entity_files.ask_after(blocked, Vec::new());
    hold(&mut players, AT);
    assert!(players.game.items().is_empty(), "read already");
    players.game.spawn_item(HELD, stone());
    (path, world, players, release)
}

#[test]
fn an_item_in_a_chunk_being_read_is_written_by_a_later_full_save() {
    let (path, world, mut players, release) = held("held-save");
    players.save();
    // Left in the world, for a later one.
    assert_eq!(players.game.items().len(), 1);
    drop(release);
    let deadline = patient();
    while players.game.items().len() < 2 {
        waited(deadline);
        players.receive();
    }
    players.save();
    filed(&world.dir, &[STORED, HELD]);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn an_item_in_a_chunk_released_while_being_read_is_written() {
    let (path, world, mut players, release) = held("held-release");
    release_chunk(&mut players);
    drop(release);
    filed(&world.dir, &[STORED, HELD]);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn an_item_in_a_chunk_being_read_is_written_by_the_stop() {
    let (path, world, mut players, release) = held("held-stop");
    // Held until the stop has asked for every write.
    players.before_the_light = Some(Box::new(move |_| drop(release)));
    players.close();
    // At once: the stop has waited for it.
    let mut expected = [[2, 2], [13, 13]];
    expected.sort_unstable();
    assert_eq!(columns(&world.dir), expected);
    std::fs::remove_dir_all(path).unwrap();
}

/// The write of the release, then the read again, both behind the read which is held.
#[test]
fn items_of_a_chunk_released_and_asked_again_while_being_read_are_all_kept() {
    let (path, world, mut players, release) = held("held-again");
    release_chunk(&mut players);
    hold(&mut players, AT);
    players.game.spawn_item(AGAIN, stone());
    drop(release);
    let deadline = patient();
    while players.game.items().len() < 3 {
        waited(deadline);
        players.receive();
    }
    players.close();
    filed(&world.dir, &[STORED, HELD, AGAIN]);
    std::fs::remove_dir_all(path).unwrap();
}

/// What `save-all flush` answers on the console.
fn flushed(players: &mut Players) -> String {
    let lines = players.run_console("save-all flush", true).lines;
    lines.last().unwrap().clone()
}

/// `PersistentEntitySectionManager.saveAll` waits for the chunks being loaded.
#[test]
fn save_all_flush_writes_an_item_in_a_chunk_being_read() {
    let (path, world, mut players, release) = held("held-flush");
    // The read may end now; nothing takes its answer before the command.
    drop(release);
    assert_eq!(
        flushed(&mut players),
        format!(
            "System chat: {}",
            english_message("commands.save.success", &[])
        )
    );
    // At once: the command has waited for it.
    assert_eq!(columns(&world.dir), [[2, 2], [13, 13]]);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// An item whose chunk cannot be read, here one of another version, is not written: the command
/// says so.
#[test]
fn save_all_flush_says_when_an_item_is_in_a_chunk_which_cannot_be_read() {
    let (path, world, mut players, release) = held("held-unread");
    let folder = world.dir.dimension_dir("minecraft:overworld").unwrap();
    let mut regions = RegionStorage::new(folder.join("entities"), Compression::default(), false);
    let mut other_version = Compound::new();
    other_version.insert("DataVersion", Tag::Int(1));
    let mut nbt = Vec::new();
    write_named(&other_version, &mut nbt);
    regions.write(AT, &nbt).unwrap();
    regions.close().unwrap();
    drop(release);
    assert_eq!(
        flushed(&mut players),
        format!(
            "System chat: {}",
            english_message("commands.save.failed", &[])
        )
    );
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}
