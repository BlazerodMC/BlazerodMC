//! A fault put in on purpose for each job of the player file thread.

use blazerod_nbt::Compound;

use super::*;
use crate::config::Config;
use crate::properties::Properties;
use crate::scratch::Scratch;
use crate::test_dir;
use crate::world::{self, World};

/// No retry happens before this: what a test sees is then not a matter of speed.
const NEVER: Duration = Duration::from_secs(3600);
const SOON: Duration = Duration::from_millis(10);
const SAVED_AT: [f64; 3] = [3.5, -60.0, 7.5];

fn start(name: &str, retry: Duration) -> (Scratch, World, Storage) {
    let path = test_dir(name);
    let properties = "level-type=flat\nwhite-list=false";
    let config = Config::load(&mut Properties::parse(properties).unwrap()).unwrap();
    let world = world::open(&config, &path).unwrap().unwrap();
    let crate::generator::Terrain::Flat(flat) = &world.terrain else {
        panic!("not flat");
    };
    let source = Source::new(&world.dir, world::flat_generator(flat)).unwrap();
    let arrivals = Arrivals {
        dir: world.dir.clone(),
        game_mode: Arc::new(Mutex::new(world.level.game_type)),
        forced: false,
        elsewhere: Arc::default(),
        spawn: Arc::new(Mutex::new(world.level.spawn.clone())),
        source: Arc::new(source),
    };
    let storage = Storage::timed(arrivals, retry, Duration::ZERO).unwrap();
    (path, world, storage)
}

fn fault(storage: &Storage, at: &'static str) {
    storage.faults.lock().unwrap().push(at);
}

fn load(storage: &Storage, uuid: u128) -> Prepared {
    let (reply, loaded) = oneshot::channel();
    storage.load(uuid, reply);
    loaded.blocking_recv().expect("the thread answers")
}

/// A new player moved to [`SAVED_AT`].
fn moved(storage: &Storage) -> Box<Player> {
    let mut player = load(storage, 1).unwrap();
    player.position = SAVED_AT;
    player
}

/// Returns once every job asked is done.
fn settle(storage: &Storage) {
    // Nothing is ever sent: the drop is what tells.
    let _ = storage.done().recv();
}

/// Asks for a player without waiting for it.
fn ask(storage: &Storage, uuid: u128) -> oneshot::Receiver<Prepared> {
    let (reply, loaded) = oneshot::channel();
    storage.load(uuid, reply);
    loaded
}

/// The answer, which must come: a test whose answer depends on a held search gives up instead.
fn answer(loaded: &mut oneshot::Receiver<Prepared>) -> Prepared {
    let mut answer = None;
    wait("no answer", || {
        answer = loaded.try_recv().ok();
        answer.is_some()
    });
    answer.unwrap()
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        thread::yield_now();
    }
}

fn player_file(world: &World) -> Option<Compound> {
    world.dir.load_player(1).unwrap().value
}

#[test]
fn a_panic_while_loading_refuses_that_login_only() {
    let (path, _world, storage) = start("storage-load", NEVER);
    fault(&storage, "load");
    assert!(matches!(load(&storage, 1), Err(Refusal::Unreadable)));
    assert!(load(&storage, 1).is_ok());
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_save_which_panics_is_kept_read_back_and_written_at_the_close() {
    let (path, world, storage) = start("storage-kept", NEVER);
    let player = moved(&storage);
    fault(&storage, "save");
    storage.save(1, "p".to_owned(), player);
    // Back at once: the file does not exist, what is kept is read.
    assert_eq!(load(&storage, 1).unwrap().position, SAVED_AT);
    assert!(player_file(&world).is_none());
    storage.close();
    assert!(player_file(&world).is_some());
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_save_which_panics_is_tried_again_while_running() {
    let (path, world, storage) = start("storage-retry", SOON);
    let player = moved(&storage);
    fault(&storage, "save");
    storage.save(1, "p".to_owned(), player);
    wait("not tried again", || player_file(&world).is_some());
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_save_which_the_disk_refuses_is_tried_again() {
    let (path, world, storage) = start("storage-refused", SOON);
    let player = moved(&storage);
    // A file where the folder of the player files is to be.
    let folder = world.dir.root().join("players");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::write(&folder, "in the way").unwrap();
    storage.save(1, "p".to_owned(), player);
    settle(&storage);
    assert_eq!(load(&storage, 1).unwrap().position, SAVED_AT);
    std::fs::remove_file(&folder).unwrap();
    wait("not tried again", || player_file(&world).is_some());
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_level_which_panics_is_written_later() {
    let (path, world, storage) = start("storage-level", NEVER);
    let mut level = world.level.clone();
    level.time = 12_345;
    fault(&storage, "level");
    storage.save_level(level);
    settle(&storage);
    let time = || world.dir.load_level().unwrap().unwrap().value.time;
    assert_ne!(time(), 12_345);
    storage.close();
    assert_eq!(time(), 12_345);
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn sequences_which_panic_are_written_later() {
    let (path, world, storage) = start("storage-sequences", NEVER);
    fault(&storage, "sequences");
    storage.save_sequences(Tag::Int(7));
    settle(&storage);
    let saved = || {
        let data = world.dir.load_saved_data(None, RANDOM_SEQUENCES);
        data.unwrap()
    };
    assert_eq!(saved(), None);
    storage.close();
    assert_eq!(saved(), Some(Tag::Int(7)));
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_panic_while_telling_that_the_jobs_are_done_still_tells() {
    let (path, _world, storage) = start("storage-done", NEVER);
    fault(&storage, "done");
    settle(&storage);
    assert!(load(&storage, 1).is_ok());
    assert!(storage.faults.lock().unwrap().is_empty());
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_search_under_way_holds_neither_a_save_nor_another_login() {
    let (path, world, storage) = start("storage-held", NEVER);
    // Of another player than the one searched for.
    let player = moved(&storage);
    let hold = storage.searches.hold.clone();
    let held = hold.lock().unwrap();
    let mut new = ask(&storage, 2);
    storage.save(1, "p".to_owned(), player);
    let mut back = ask(&storage, 1);
    assert_eq!(answer(&mut back).unwrap().position, SAVED_AT);
    assert!(player_file(&world).is_some());
    assert!(new.try_recv().is_err(), "searched already");
    drop(held);
    let position = answer(&mut new).unwrap().position;
    // Around the spawn, not the placeholder of a player not placed yet.
    assert_eq!(position.map(|c| c.rem_euclid(1.0)), [0.5, 0.0, 0.5]);
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_search_whose_connection_is_gone_is_not_made() {
    let (path, _world, storage) = start("storage-given-up", NEVER);
    let hold = storage.searches.hold.clone();
    let held = hold.lock().unwrap();
    let mut first = ask(&storage, 1);
    let gone = ask(&storage, 2);
    let mut last = ask(&storage, 3);
    // Once this is done, the three are queued.
    settle(&storage);
    drop(gone);
    drop(held);
    assert!(answer(&mut first).is_ok());
    assert!(answer(&mut last).is_ok());
    let made = &storage.searches.made;
    assert_eq!(made.load(std::sync::atomic::Ordering::SeqCst), 2);
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn the_searches_which_wait_are_bounded() {
    let (path, _world, storage) = start("storage-bound", NEVER);
    let hold = storage.searches.hold.clone();
    let held = hold.lock().unwrap();
    let asked: Vec<_> = (0..SEARCHES as u128 + 2)
        .map(|uuid| ask(&storage, uuid))
        .collect();
    settle(&storage);
    drop(held);
    let refused = asked
        .into_iter()
        .filter_map(|mut loaded| answer(&mut loaded).err())
        .inspect(|refusal| assert!(matches!(refusal, Refusal::Terrain(_))))
        .count();
    // The first may or may not have left the queue before the others arrived.
    assert!((1..=2).contains(&refused), "{refused} refused");
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_panic_while_searching_refuses_that_login_only() {
    let (path, _world, storage) = start("storage-search", NEVER);
    fault(&storage, "search");
    assert!(matches!(load(&storage, 1), Err(Refusal::Unreadable)));
    assert!(load(&storage, 1).is_ok());
    assert!(storage.is_alive());
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn the_death_of_the_search_thread_is_seen() {
    let (path, _world, storage) = start("storage-search-dead", NEVER);
    fault(&storage, "search-thread");
    let mut loaded = ask(&storage, 1);
    wait("still alive", || !storage.is_alive());
    assert!(loaded.try_recv().is_err());
    // Those after it are told, not left to wait.
    assert!(matches!(load(&storage, 2), Err(Refusal::Unreadable)));
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

fn sequences(world: &World) -> Option<Tag> {
    world.dir.load_saved_data(None, RANDOM_SEQUENCES).unwrap()
}

#[test]
fn a_kept_save_is_not_written_over_a_newer_one() {
    let (path, world, storage) = start("storage-newer", NEVER);
    fault(&storage, "sequences");
    storage.save_sequences(Tag::Int(1));
    storage.save_sequences(Tag::Int(2));
    storage.close();
    assert_eq!(sequences(&world), Some(Tag::Int(2)));
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn of_two_saves_which_fail_the_newer_is_kept() {
    let (path, world, storage) = start("storage-two", NEVER);
    for value in [1, 2] {
        fault(&storage, "sequences");
        storage.save_sequences(Tag::Int(value));
        settle(&storage);
    }
    storage.close();
    assert_eq!(sequences(&world), Some(Tag::Int(2)));
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn the_stop_tries_more_than_once() {
    let (path, world, storage) = start("storage-tries", NEVER);
    fault(&storage, "sequences");
    fault(&storage, "sequences");
    storage.save_sequences(Tag::Int(3));
    storage.close();
    assert_eq!(sequences(&world), Some(Tag::Int(3)));
    std::fs::remove_dir_all(path).unwrap();
}

/// Both what the disk refused and what still waited for its turn.
#[test]
fn a_thread_which_dies_writes_what_it_holds() {
    let (path, world, storage) = start("storage-dying", NEVER);
    let mut level = world.level.clone();
    level.time = 777;
    // The thread cannot go past a fault point while this is held.
    let mut faults = storage.faults.lock().unwrap();
    storage.save_sequences(Tag::Int(4));
    storage.save_level(level);
    faults.extend(["thread", "sequences"]);
    drop(faults);
    wait("still alive", || !storage.is_alive());
    assert_eq!(sequences(&world), Some(Tag::Int(4)));
    assert_eq!(world.dir.load_level().unwrap().unwrap().value.time, 777);
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_panic_of_a_write_after_the_death_keeps_the_other_saves() {
    let (path, world, storage) = start("storage-fallback", NEVER);
    fault(&storage, "thread");
    drop(storage.done());
    wait("still alive", || !storage.is_alive());
    fault(&storage, "fallback");
    storage.save_level(world.level.clone());
    storage.save_sequences(Tag::Int(5));
    assert_eq!(sequences(&world), Some(Tag::Int(5)));
    assert!(storage.faults.lock().unwrap().is_empty());
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// A map and the counter of ids are read back, from memory while the disk refuses them; a
/// file which cannot be read gives nothing and is left as it is.
#[test]
fn maps_are_written_and_read_back() {
    let (path, world, storage) = start("storage-maps", NEVER);
    let read = |id| {
        storage.load_map(id);
        settle(&storage);
        storage.maps_read().collect::<Vec<_>>()
    };
    assert_eq!(read(4), [(4, None)]);
    let tag = |n| {
        let mut data = Compound::new();
        data.insert("n", Tag::Int(n));
        Tag::Compound(data)
    };
    storage.save_map(Some(4), tag(1));
    storage.save_map(None, tag(2));
    assert_eq!(read(4), [(4, Some(tag(1)))]);
    let file = path.join("data/minecraft/maps");
    assert!(file.join("4.dat").is_file() && file.join("last_id.dat").is_file());
    let load = world.dir.load_saved_data(None, "minecraft:maps/last_id");
    assert_eq!(load.unwrap(), Some(tag(2)));

    fault(&storage, "map");
    storage.save_map(Some(4), tag(3));
    assert_eq!(read(4), [(4, Some(tag(3)))]);

    std::fs::write(file.join("5.dat"), b"not NBT").unwrap();
    assert_eq!(read(5), [(5, None)]);
    assert_eq!(std::fs::read(file.join("5.dat")).unwrap(), b"not NBT");
    storage.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// Read from `players/stats` at a join, kept by a save which waits, written with the player.
#[test]
fn the_statistics_of_a_player_are_read_and_written_with_them() {
    let (path, world, storage) = start("storage-statistics", NEVER);
    let file = r#"{"stats":{"minecraft:custom":{"minecraft:jump":3}},"DataVersion":4000}"#;
    world.dir.save_statistics(1, file).unwrap();
    let player = moved(&storage);
    let read = Statistics::read(file, 1);
    assert_eq!(*player.statistics, read);
    fault(&storage, "save");
    storage.save(1, "p".to_owned(), player);
    assert_eq!(*load(&storage, 1).unwrap().statistics, read);
    storage.close();
    let written = world.dir.load_statistics(1).unwrap().unwrap();
    assert_eq!(Statistics::read(&written, 1), read);
    assert_ne!(written, file);
    assert_eq!(world.dir.load_statistics(2).unwrap(), None);
    std::fs::remove_dir_all(path).unwrap();
}

/// Read from `players/advancements` at a join, kept by a save which waits, written with the
/// player.
#[test]
fn the_advancements_of_a_player_are_read_and_written_with_them() {
    let (path, world, storage) = start("storage-advancements", NEVER);
    let file = r#"{"example:of/a_pack":{"criteria":{"x":"y"},"done":true},"DataVersion":4000}"#;
    world.dir.save_advancements(1, file).unwrap();
    let player = moved(&storage);
    let read = Advancements::read(file, 1);
    assert_eq!(*player.advancements, read);
    fault(&storage, "save");
    storage.save(1, "p".to_owned(), player);
    assert_eq!(*load(&storage, 1).unwrap().advancements, read);
    storage.close();
    // Nothing was earned: the file is not written again.
    assert_eq!(world.dir.load_advancements(1).unwrap().unwrap(), file);
    assert_eq!(world.dir.load_advancements(2).unwrap(), None);
    std::fs::remove_dir_all(path).unwrap();
}
