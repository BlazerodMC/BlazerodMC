use std::fs;
use std::io::Write;
use std::path::PathBuf;

use blazerod_nbt::{Compound, MAX_DEPTH, Tag, write_named};
use flate2::{Compression, write::GzEncoder};
use log::Level;

use super::file::{FAULT, MAX_BYTES};
use super::*;
use crate::logged;

const UUID: u128 = 0x069a79f4_44e9_4726_a5be_fca90e38aaf5;
const PLAYER: &str = "069a79f4-44e9-4726-a5be-fca90e38aaf5";

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("blazerod-save-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Self(path)
    }

    fn world(&self) -> WorldDir {
        WorldDir::open(&self.0).unwrap()
    }

    /// Names of the files of a subdirectory that start with `prefix`.
    fn files(&self, sub: &str, prefix: &str) -> usize {
        fs::read_dir(self.0.join(sub))
            .unwrap()
            .filter(|entry| {
                let name = entry.as_ref().unwrap().file_name();
                name.to_string_lossy().starts_with(prefix)
            })
            .count()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn compound(entries: &[(&str, Tag)]) -> Compound {
    let mut compound = Compound::new();
    for (name, tag) in entries {
        compound.insert(*name, tag.clone());
    }
    compound
}

fn gzip(root: &Compound) -> Vec<u8> {
    let mut nbt = Vec::new();
    write_named(root, &mut nbt);
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&nbt).unwrap();
    encoder.finish().unwrap()
}

fn level(name: &str, time: i64) -> LevelData {
    let mut level = LevelData::new(name);
    level.time = time;
    level
}

fn loaded_time(world: &WorldDir) -> i64 {
    world.load_level().unwrap().unwrap().value.time
}

fn player_value(marker: i32) -> Compound {
    compound(&[("Score", Tag::Int(marker))])
}

fn loaded_score(world: &WorldDir) -> Option<i64> {
    let player = world.load_player(UUID).unwrap().value?;
    number(&player, "Score")
}

#[test]
fn level_round_trip_and_backup() {
    let dir = Dir::new("level");
    let world = dir.world();
    assert!(world.load_level().unwrap().is_none());

    let mut first = level("world é", 7);
    first.game_type = GameType::Adventure;
    first.difficulty = Difficulty::Hard;
    first.hardcore = true;
    first.allow_commands = true;
    first.spawn.pos = [1, -60, 3];
    first.spawn.yaw = -90.0;
    world.save_level(&first).unwrap();
    let read = world.load_level().unwrap().unwrap();
    assert!(read.recovered.is_none());
    let mut expected = first.clone();
    expected.data = read.value.data.clone();
    assert_eq!(read.value, expected);
    assert!(!dir.0.join("level.dat_old").exists());

    world.save_level(&level("world", 8)).unwrap();
    assert!(dir.0.join("level.dat_old").is_file());
    assert_eq!(loaded_time(&world), 8);
    assert_eq!(dir.files(".", "level"), 2);
}

#[test]
fn unknown_fields_are_preserved() {
    let dir = Dir::new("unknown");
    let world = dir.world();
    world.save_level(&level("a", 1)).unwrap();
    let mut data = world.load_level().unwrap().unwrap().value.data;
    let extra = Tag::Compound(compound(&[("x", Tag::LongArray(vec![1, 2]))]));
    data.insert("mod:extra", extra.clone());
    let mut spawn = match data.get("spawn") {
        Some(Tag::Compound(spawn)) => spawn.clone(),
        other => panic!("{other:?}"),
    };
    spawn.insert("unknown", Tag::Short(3));
    data.insert("spawn", Tag::Compound(spawn.clone()));
    let root = compound(&[("Data", Tag::Compound(data))]);
    fs::write(dir.0.join("level.dat"), gzip(&root)).unwrap();

    let value = world.load_level().unwrap().unwrap().value;
    world.save_level(&value).unwrap();
    let saved = world.load_level().unwrap().unwrap().value.data;
    assert_eq!(saved.get("mod:extra"), Some(&extra));
    assert_eq!(saved.get("spawn"), Some(&Tag::Compound(spawn)));
}

#[test]
fn other_versions_are_refused_and_untouched() {
    let dir = Dir::new("version");
    let world = dir.world();
    for (version, word) in [(4000, "older"), (DATA_VERSION + 1, "newer")] {
        let data = compound(&[
            ("DataVersion", Tag::Int(version)),
            ("version", Tag::Int(19133)),
        ]);
        let bytes = gzip(&compound(&[("Data", Tag::Compound(data.clone()))]));
        // Also when the rejected file comes from the backup: nothing is moved.
        fs::write(dir.0.join("level.dat"), b"wreck").unwrap();
        fs::write(dir.0.join("level.dat_old"), &bytes).unwrap();
        let error = world.load_level().unwrap_err();
        assert!(matches!(error, Error::Unsupported(_)));
        assert!(error.to_string().contains(word), "{error}");
        assert_eq!(fs::read(dir.0.join("level.dat")).unwrap(), b"wreck");
        assert_eq!(fs::read(dir.0.join("level.dat_old")).unwrap(), bytes);

        fs::create_dir_all(dir.0.join("players/data")).unwrap();
        let file = dir.0.join(format!("players/data/{PLAYER}.dat"));
        fs::write(&file, gzip(&data)).unwrap();
        let error = world.load_player(UUID).unwrap_err();
        assert!(matches!(error, Error::Unsupported(_)));
        assert_eq!(fs::read(&file).unwrap(), gzip(&data));
    }
}

#[test]
fn corrupted_level_falls_back_and_is_set_aside() {
    logged::install();
    let dir = Dir::new("fallback");
    let world = dir.world();
    world.save_level(&level("a", 1)).unwrap();
    world.save_level(&level("a", 2)).unwrap();
    fs::write(dir.0.join("level.dat"), b"not gzip").unwrap();
    let loaded = world.load_level().unwrap().unwrap();
    assert_eq!(loaded.value.time, 1);
    assert!(loaded.recovered.is_some());
    logged::assert_logged(Level::Warn, "Failed to load world data from ");
    logged::assert_logged(Level::Info, "Attempting to use fallback ");
    assert_eq!(dir.files(".", "level.dat_corrupted_"), 1);
    assert!(!dir.0.join("level.dat_old").exists());
    assert_eq!(loaded_time(&world), 1);

    // Both unreadable: error, without moving anything.
    fs::write(dir.0.join("level.dat"), b"x").unwrap();
    assert!(world.load_level().is_err());
    assert!(dir.0.join("level.dat").is_file());
}

/// Every truncation and every wrong byte: a value or an error, never a panic.
#[test]
fn damaged_files_never_panic() {
    let dir = Dir::new("damaged");
    let world = dir.world();
    world.save_level(&level("a", 5)).unwrap();
    let path = dir.0.join("level.dat");
    let good = fs::read(&path).unwrap();
    for length in 0..good.len() {
        fs::write(&path, &good[..length]).unwrap();
        // As in vanilla, only the end of the gzip stream may be missing.
        let read = LevelData::read_raw(&path);
        // The checksum and the size, 8 bytes, may be missing.
        assert!(read.is_ok() || length < good.len() - 8, "{length}");
        if let Ok(data) = read {
            assert!(length >= good.len() - 9, "{length}");
            assert_eq!(number(&data, "Time"), Some(5));
        }
    }
    for index in 0..good.len() {
        let mut bad = good.clone();
        bad[index] ^= 0x5a;
        fs::write(&path, &bad).unwrap();
        let _ = world.load_level();
        let _ = fs::remove_file(dir.0.join("level.dat_old"));
    }
}

#[test]
fn player_round_trip_backup_and_corruption() {
    let dir = Dir::new("player");
    let world = dir.world();
    let new = world.load_player(UUID).unwrap();
    assert!(new.value.is_none() && new.recovered.is_none());

    let position = Tag::List(vec![Tag::Double(1.5), Tag::Double(64.0), Tag::Double(-3.0)]);
    let data = compound(&[("Pos", position.clone()), ("Health", Tag::Float(7.5))]);
    world.save_player(UUID, data).unwrap();
    drop(world);
    let world = dir.world();
    let read = world.load_player(UUID).unwrap().value.unwrap();
    assert_eq!(read.get("Pos"), Some(&position));
    assert_eq!(read.get("Health"), Some(&Tag::Float(7.5)));
    assert_eq!(number(&read, "DataVersion"), Some(i64::from(DATA_VERSION)));

    world.save_player(UUID, player_value(1)).unwrap();
    world.save_player(UUID, player_value(2)).unwrap();
    fs::write(dir.0.join(format!("players/data/{PLAYER}.dat")), b"wreck").unwrap();
    let loaded = world.load_player(UUID).unwrap();
    assert!(loaded.recovered.is_some());
    assert_eq!(number(&loaded.value.unwrap(), "Score"), Some(1));
    assert_eq!(
        dir.files("players/data", &format!("{PLAYER}_corrupted_")),
        1
    );

    fs::write(dir.0.join(format!("players/data/{PLAYER}.dat_old")), b"").unwrap();
    let loaded = world.load_player(UUID).unwrap();
    assert!(loaded.value.is_none() && loaded.recovered.is_some());
}

/// Stop at each step: a complete version stays readable.
#[test]
fn interrupted_writes_leave_a_complete_version() {
    for steps in 0..8 {
        let dir = Dir::new(&format!("interrupted-{steps}"));
        let world = dir.world();
        for time in [1, 2] {
            world.save_level(&level("a", time)).unwrap();
            world.save_player(UUID, player_value(time as i32)).unwrap();
            world
                .save_saved_data(None, "raids", Tag::Long(time))
                .unwrap();
        }
        let interrupt = || FAULT.with(|fault| fault.set(Some((steps, true))));
        interrupt();
        let _ = world.save_level(&level("a", 3));
        interrupt();
        let _ = world.save_player(UUID, player_value(3));
        interrupt();
        let _ = world.save_saved_data(None, "raids", Tag::Long(3));
        FAULT.with(|fault| fault.set(None));

        assert!((2..=3).contains(&loaded_time(&world)), "{steps}");
        // `.dat` missing: `.dat_old` is used, without reporting anything corrupted.
        assert!(matches!(loaded_score(&world), Some(2..=3)), "{steps}");
        let saved = world.load_saved_data(None, "raids").unwrap().unwrap();
        assert!(saved == Tag::Long(2) || saved == Tag::Long(3), "{steps}");
    }
}

/// Putting `level.dat_old` back in place can also stop partway.
#[test]
fn interrupted_restore_stays_readable() {
    for steps in 0..4 {
        let dir = Dir::new(&format!("restore-{steps}"));
        let world = dir.world();
        world.save_level(&level("a", 1)).unwrap();
        world.save_level(&level("a", 2)).unwrap();
        fs::write(dir.0.join("level.dat"), b"wreck").unwrap();
        FAULT.with(|fault| fault.set(Some((steps, true))));
        assert_eq!(loaded_time(&world), 1);
        FAULT.with(|fault| fault.set(None));
        assert_eq!(loaded_time(&world), 1, "{steps}");
    }
}

/// A directory in place of the file: the read fails without anything being corrupted.
#[test]
fn system_failures_are_not_reported_as_corruption() {
    let dir = Dir::new("io");
    let world = dir.world();
    fs::create_dir_all(dir.0.join("level.dat")).unwrap();
    fs::create_dir_all(dir.0.join("data/minecraft/raids.dat")).unwrap();
    assert!(matches!(world.load_level(), Err(Error::Io(_))));
    let saved = world.load_saved_data(None, "raids");
    assert!(matches!(saved, Err(Error::Io(_))));
    fs::write(dir.0.join("data/minecraft/map.dat"), b"wreck").unwrap();
    let saved = world.load_saved_data(None, "map");
    assert!(matches!(saved, Err(Error::Corrupt(_))));
}

/// Makes a file unreadable without losing it, for as long as the value lives: exclusive lock on
/// Windows, link to itself on Unix (which even `root` cannot read).
struct Unreadable {
    #[cfg(windows)]
    _file: fs::File,
    #[cfg(unix)]
    path: PathBuf,
}

impl Unreadable {
    fn new(path: PathBuf) -> Self {
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let mut options = fs::OpenOptions::new();
            let _file = options.read(true).share_mode(0).open(path).unwrap();
            Self { _file }
        }
        #[cfg(unix)]
        {
            fs::rename(&path, held(&path)).unwrap();
            std::os::unix::fs::symlink(&path, &path).unwrap();
            Self { path }
        }
    }
}

#[cfg(unix)]
impl Drop for Unreadable {
    fn drop(&mut self) {
        fs::remove_file(&self.path).unwrap();
        fs::rename(held(&self.path), &self.path).unwrap();
    }
}

/// Waiting name, specific to each file: `.dat` and `.dat_old` do not share one.
#[cfg(unix)]
fn held(path: &std::path::Path) -> PathBuf {
    let mut held = path.as_os_str().to_owned();
    held.push(".held");
    held.into()
}

/// Content of each file of a directory.
fn snapshot(directory: &std::path::Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut files: Vec<_> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| !path.ends_with("session.lock") && !path.is_dir())
        .map(|path| (path.clone(), fs::read(path).ok()))
        .collect();
    files.sort();
    files
}

#[test]
fn a_locked_level_is_an_error_and_nothing_changes() {
    for name in ["level.dat", "level.dat_old"] {
        let dir = Dir::new(&format!("locked-{name}"));
        let world = dir.world();
        world.save_level(&level("a", 100)).unwrap();
        world.save_level(&level("a", 200)).unwrap();
        if name == "level.dat_old" {
            fs::write(dir.0.join("level.dat"), b"wreck").unwrap();
        }
        let before = snapshot(&dir.0);
        {
            let _locked = Unreadable::new(dir.0.join(name));
            assert!(matches!(world.load_level(), Err(Error::Io(_))));
            if name == "level.dat" {
                for _ in 0..2 {
                    let saved = world.save_level(&level("a", 1));
                    assert!(matches!(saved, Err(Error::Io(_))));
                }
            }
        }
        assert_eq!(snapshot(&dir.0), before);
    }
}

#[test]
fn locked_player_files_are_errors_and_nothing_changes() {
    for (locked, corrupt_main) in [
        (&["dat"][..], false),
        (&["dat", "dat_old"][..], false),
        (&["dat_old"][..], true),
    ] {
        let dir = Dir::new(&format!("locked-player-{}-{corrupt_main}", locked.len()));
        let world = dir.world();
        world.save_player(UUID, player_value(100)).unwrap();
        world.save_player(UUID, player_value(200)).unwrap();
        let directory = dir.0.join("players/data");
        if corrupt_main {
            fs::write(directory.join(format!("{PLAYER}.dat")), b"wreck").unwrap();
        }
        let before = snapshot(&directory);
        {
            let _locked: Vec<_> = locked
                .iter()
                .map(|suffix| Unreadable::new(directory.join(format!("{PLAYER}.{suffix}"))))
                .collect();
            assert!(matches!(world.load_player(UUID), Err(Error::Io(_))));
            if !corrupt_main {
                for _ in 0..2 {
                    let saved = world.save_player(UUID, player_value(1));
                    assert!(matches!(saved, Err(Error::Io(_))));
                }
            }
        }
        assert_eq!(snapshot(&directory), before, "{locked:?}");
    }
}

/// The last rename fails: the old file comes back into place, the temporary one disappears.
#[test]
fn a_failed_save_restores_the_file_and_removes_its_temporary() {
    let dir = Dir::new("rollback");
    let world = dir.world();
    let save = |time: i32| {
        [
            world.save_level(&level("a", time.into())),
            world.save_player(UUID, player_value(time)),
            world.save_saved_data(None, "raids", Tag::Int(time)),
        ]
    };
    assert!(save(1).iter().all(Result::is_ok));
    let others = dir.0.join("level999.dat");
    fs::write(&others, b"someone else's").unwrap();
    let fail_at = |step| FAULT.with(|fault| fault.set(Some((step, false))));

    // Steps: the rotation, then the final rename.
    fail_at(1);
    assert!(world.save_level(&level("a", 2)).is_err());
    fail_at(1);
    assert!(world.save_player(UUID, player_value(2)).is_err());
    // Without a backup copy, the final rename is the first step.
    fail_at(0);
    assert!(world.save_saved_data(None, "raids", Tag::Int(2)).is_err());

    assert!(dir.0.join("level.dat").is_file());
    assert!(dir.0.join(format!("players/data/{PLAYER}.dat")).is_file());
    assert_eq!(loaded_time(&world), 1);
    assert_eq!(loaded_score(&world), Some(1));
    let saved = world.load_saved_data(None, "raids").unwrap();
    assert_eq!(saved, Some(Tag::Int(1)));
    assert_eq!(dir.files(".", "level"), 2);
    assert_eq!(dir.files("players/data", PLAYER), 1);
    assert_eq!(dir.files("data/minecraft", ""), 1);
    assert!(others.is_file());
}

/// A restore that fails does not put the corrupted file back in place.
#[test]
fn a_failed_restore_leaves_the_corrupted_file_aside() {
    logged::install();
    let dir = Dir::new("failed-restore");
    let world = dir.world();
    world.save_level(&level("a", 1)).unwrap();
    world.save_level(&level("a", 2)).unwrap();
    fs::write(dir.0.join("level.dat"), b"wreck").unwrap();
    FAULT.with(|fault| fault.set(Some((1, false))));
    assert_eq!(loaded_time(&world), 1);
    logged::assert_logged(Level::Warn, "Failed to restore ");
    assert!(!dir.0.join("level.dat").exists());
    assert!(dir.0.join("level.dat_old").is_file());
    assert_eq!(dir.files(".", "level.dat_corrupted_"), 1);
}

/// A corrupted main file does not become the backup copy, even if writing stops.
#[test]
fn a_corrupted_file_never_replaces_the_backup() {
    for steps in 0..2 {
        let dir = Dir::new(&format!("keep-backup-{steps}"));
        let world = dir.world();
        world.save_player(UUID, player_value(1)).unwrap();
        world.save_player(UUID, player_value(2)).unwrap();
        fs::write(dir.0.join(format!("players/data/{PLAYER}.dat")), b"wreck").unwrap();
        FAULT.with(|fault| fault.set(Some((steps, true))));
        let _ = world.save_player(UUID, player_value(3));
        FAULT.with(|fault| fault.set(None));
        assert!(matches!(loaded_score(&world), Some(1 | 3)), "{steps}");
    }
}

/// Too large is not corrupted: no fallback to the backup copy, and no write.
#[test]
fn an_oversized_file_is_refused_without_fallback_or_write() {
    let dir = Dir::new("oversized");
    let world = dir.world();
    world.save_player(UUID, player_value(5)).unwrap();
    let mut big = player_value(6);
    big.insert("DataVersion", Tag::Int(DATA_VERSION));
    big.insert("big", Tag::ByteArray(vec![0; 2000]));
    let directory = dir.0.join("players/data");
    fs::copy(
        directory.join(format!("{PLAYER}.dat")),
        directory.join(format!("{PLAYER}.dat_old")),
    )
    .unwrap();
    fs::write(directory.join(format!("{PLAYER}.dat")), gzip(&big)).unwrap();
    let before = snapshot(&directory);

    MAX_BYTES.set(1000);
    let loaded = world.load_player(UUID);
    assert!(matches!(loaded, Err(Error::Unsupported(_))), "{loaded:?}");
    let saved = world.save_player(UUID, player_value(7));
    assert!(matches!(saved, Err(Error::Unsupported(_))), "{saved:?}");
    assert_eq!(snapshot(&directory), before);
}

#[test]
fn a_corrupted_backup_alone_is_reported() {
    logged::install();
    let dir = Dir::new("lone-backup");
    let world = dir.world();
    fs::create_dir_all(dir.0.join("players/data")).unwrap();
    fs::write(dir.0.join(format!("players/data/{PLAYER}.dat_old")), b"x").unwrap();
    let loaded = world.load_player(UUID).unwrap();
    assert!(loaded.value.is_none());
    assert!(matches!(loaded.recovered, Some(Error::Corrupt(_))));
    logged::assert_logged(Level::Warn, "from its backup: ");

    let main = dir.0.join(format!("players/data/{PLAYER}.dat"));
    fs::write(main, b"x").unwrap();
    world.load_player(UUID).unwrap();
    let message = format!("Failed to load player data for {PLAYER}: ");
    logged::assert_logged(Level::Warn, &message);
}

#[test]
fn level_fields_are_checked_like_vanilla() {
    let base = level("a", 1).to_data();
    let with = |key: &str, tag: Tag| {
        let mut data = base.clone();
        data.insert(key, tag);
        LevelData::parse(data)
    };
    let series = compound(&[("Series", Tag::String("other".into()))]);
    for refused in [
        with("Version", Tag::Compound(series)),
        with("version", Tag::Int(19132)),
    ] {
        assert!(matches!(refused, Err(Error::Unsupported(_))));
    }
    // An incomplete or out-of-bounds group takes its default values as a whole.
    let partial = compound(&[("difficulty", Tag::String("hard".into()))]);
    let read = with("difficulty_settings", Tag::Compound(partial)).unwrap();
    assert_eq!(read.difficulty, Difficulty::Normal);
    let mut spawn = compound(&[("dimension", Tag::String("a:b".into()))]);
    spawn.insert("pos", Tag::IntArray(vec![1, 2, 3]));
    spawn.insert("yaw", Tag::Float(181.0));
    spawn.insert("pitch", Tag::Float(0.0));
    let read = with("spawn", Tag::Compound(spawn)).unwrap();
    assert_eq!(read.spawn, Spawn::default());

    let mut bare =
        compound(&["DataVersion", "version"].map(|key| (key, base.get(key).unwrap().clone())));
    bare.insert("GameType", Tag::Int(1));
    let read = LevelData::parse(bare).unwrap();
    assert!(read.allow_commands && read.initialized);
    // The current version is not repeated in the history.
    let again = LevelData::parse(base).unwrap().to_data();
    let history = Tag::List(vec![Tag::Int(DATA_VERSION)]);
    assert_eq!(again.get("version_history"), Some(&history));
}

#[test]
fn saved_data_paths_and_formats() {
    let dir = Dir::new("saved");
    let world = dir.world();
    assert!(world.load_saved_data(None, "raids").unwrap().is_none());
    let value = Tag::Compound(compound(&[("n", Tag::Int(1))]));
    world
        .save_saved_data(Some("minecraft:the_end"), "mod:maps/a", value.clone())
        .unwrap();
    let path = dir
        .0
        .join("dimensions/minecraft/the_end/data/mod/maps/a.dat");
    assert!(path.is_file());
    let read = world.load_saved_data(Some("the_end"), "mod:maps/a");
    assert_eq!(read.unwrap(), Some(value.clone()));

    // Raw NBT accepted, and a missing `DataVersion` considered to be 1343.
    let mut raw = Vec::new();
    let root = compound(&[("data", value), ("DataVersion", Tag::Int(DATA_VERSION))]);
    write_named(&root, &mut raw);
    fs::write(&path, raw).unwrap();
    assert!(world.load_saved_data(Some("the_end"), "mod:maps/a").is_ok());
    fs::write(&path, gzip(&compound(&[]))).unwrap();
    let error = world.load_saved_data(Some("the_end"), "mod:maps/a");
    assert!(matches!(error, Err(Error::Unsupported(_))));

    for id in ["../x", "a:..", "a/../../b:c", "a:/etc", "A:b", "a:b\\c", ""] {
        assert!(world.load_saved_data(None, id).is_err(), "{id}");
        assert!(world.dimension_dir(id).is_err(), "{id}");
    }
}

#[test]
fn session_lock() {
    let dir = Dir::new("lock");
    let world = dir.world();
    let again = WorldDir::open(&dir.0).unwrap_err();
    assert!(matches!(again, Error::Locked(_)));
    // The previous failure must not have released the lock.
    assert!(WorldDir::open(&dir.0).is_err());
    drop(world);
    drop(dir.world());
    assert_eq!(
        fs::read(dir.0.join("session.lock")).unwrap(),
        "☃".as_bytes()
    );
}

/// STO-0139: the order and messages of `Main`, manual conversion before the rest.
#[test]
fn unusable_worlds_are_refused_with_vanilla_messages() {
    let series = compound(&[("Series", Tag::String("other".into()))]);
    let message = |entries: &[(&str, Tag)]| match LevelData::parse(compound(entries)) {
        Err(Error::Unsupported(message)) => message,
        other => panic!("{other:?}"),
    };
    let other = ("Version", Tag::Compound(series));
    assert_eq!(
        message(&[("version", Tag::Int(19132)), other.clone()]),
        MANUAL_CONVERSION
    );
    assert!(message(&[("version", Tag::Int(19133)), other]).contains("incompatible"));
    for (version, hex) in [(None, "0"), (Some(19131), "4abb"), (Some(-1), "ffffffff")] {
        let entries: Vec<_> = version
            .map(|v| ("version", Tag::Int(v)))
            .into_iter()
            .collect();
        assert_eq!(message(&entries), format!("{UNKNOWN_VERSION}{hex}"));
    }
}

/// STO-0054, for the level, the player and the saved data (`NbtUtils.getDataVersion`).
#[test]
fn a_missing_data_version_takes_vanillas_default() {
    let dir = Dir::new("no-version");
    let world = dir.world();
    let refused = |error: Error, text: &str| {
        assert!(error.to_string().contains(text), "{error}");
    };
    let level = compound(&[("version", Tag::Int(19133))]);
    refused(
        LevelData::parse(level).unwrap_err(),
        "DataVersion -1 is older",
    );

    fs::create_dir_all(dir.0.join("players/data")).unwrap();
    let player = dir.0.join(format!("players/data/{PLAYER}.dat"));
    fs::write(player, gzip(&compound(&[]))).unwrap();
    refused(
        world.load_player(UUID).unwrap_err(),
        "DataVersion -1 is older",
    );

    fs::create_dir_all(dir.0.join("data/minecraft")).unwrap();
    fs::write(dir.0.join("data/minecraft/map.dat"), gzip(&compound(&[]))).unwrap();
    let error = world.load_saved_data(None, "map").unwrap_err();
    refused(error, "DataVersion 1343 is older");
}

/// STO-0037: a field of the wrong type takes its default value, the others remain.
#[test]
fn an_invalid_level_field_does_not_fail_the_others() {
    let mut good = level("world", 7);
    good.game_type = GameType::Adventure;
    good.difficulty = Difficulty::Hard;
    good.allow_commands = true;
    good.initialized = true;
    good.spawn.pos = [1, 2, 3];
    let base = good.to_data();
    let bad = Tag::String("wrong".into());
    for key in [
        "LevelName",
        "GameType",
        "difficulty_settings",
        "allowCommands",
        "initialized",
        "Time",
        "spawn",
    ] {
        let mut data = base.clone();
        let tag = if key == "LevelName" {
            Tag::Int(1)
        } else {
            bad.clone()
        };
        data.insert(key, tag);
        let read = LevelData::parse(data).unwrap();
        let expected = |changed, value| if key == changed { value } else { true };
        assert!(expected("LevelName", read.name.is_empty()) || read.name == "world");
        assert_eq!(read.time, if key == "Time" { 0 } else { 7 }, "{key}");
        let spawn = if key == "spawn" { [0; 3] } else { [1, 2, 3] };
        assert_eq!(read.spawn.pos, spawn, "{key}");
        let difficulty = match key {
            "difficulty_settings" => Difficulty::Normal,
            _ => Difficulty::Hard,
        };
        assert_eq!(read.difficulty, difficulty, "{key}");
        let game_type = match key {
            "GameType" => GameType::Survival,
            _ => GameType::Adventure,
        };
        assert_eq!(read.game_type, game_type, "{key}");
        // Without a value, `allowCommands` follows the game mode.
        assert_eq!(read.allow_commands, key != "allowCommands", "{key}");
        assert!(read.initialized, "{key}");
    }
}

/// Values observed on the vanilla 26.4.1 classes (`LevelSettings.parse`, `Dynamic.asBoolean`,
/// `LevelData.RespawnData.CODEC`).
#[test]
fn level_values_are_converted_like_vanilla() {
    let parse = |key: &str, tag: Tag| {
        let mut data = level("a", 1).to_data();
        data.insert(key, tag);
        LevelData::parse(data).unwrap()
    };
    for value in [Tag::Int(256), Tag::Double(0.5)] {
        assert!(parse("allowCommands", value).allow_commands);
    }
    assert!(!parse("initialized", Tag::Float(0.0)).initialized);
    let creative = parse("GameType", Tag::Long((1 << 32) + 1));
    assert_eq!(creative.game_type, GameType::Creative);
    let survival = parse("GameType", Tag::Double(4_294_967_297.0));
    assert_eq!(survival.game_type, GameType::Survival);
    let mut data = level("a", 1).to_data();
    data.insert("version", Tag::Double(4_294_986_429.0));
    assert!(LevelData::parse(data).is_err());

    let spawn = |dimension: &str, pos: Tag| {
        let tag = compound(&[
            ("dimension", Tag::String(dimension.into())),
            ("pos", pos),
            ("yaw", Tag::Int(1)),
            ("pitch", Tag::Byte(2)),
        ]);
        parse("spawn", Tag::Compound(tag)).spawn
    };
    let doubles = [1.9, 2.0, -3.9].map(Tag::Double).to_vec();
    for (pos, expected) in [
        (Tag::List(doubles), [1, 2, -3]),
        (Tag::LongArray(vec![1, 2, 3]), [1, 2, 3]),
        (Tag::ByteArray(vec![1, 2, 3]), [1, 2, 3]),
    ] {
        let read = spawn("the_end", pos);
        assert_eq!(read.pos, expected);
        assert_eq!(read.dimension, "minecraft:the_end");
        assert_eq!((read.yaw, read.pitch), (1.0, 2.0));
    }
    let mixed = Tag::List(vec![Tag::Int(1), Tag::String("a".into()), Tag::Int(3)]);
    for (dimension, pos) in [
        ("a:b", Tag::IntArray(vec![1, 2])),
        ("a:b", Tag::IntArray(vec![1, 2, 3, 4])),
        ("a:b", mixed),
        ("A b", Tag::IntArray(vec![1, 2, 3])),
        ("..:x", Tag::IntArray(vec![1, 2, 3])),
    ] {
        assert_eq!(spawn(dimension, pos), Spawn::default(), "{dimension}");
    }
}

/// STO-0017: what we do not manage of `level.dat` comes out as is.
#[test]
fn unmanaged_level_fields_come_back_intact() {
    let dir = Dir::new("unmanaged");
    let world = dir.world();
    let text = |value: &str| Tag::String(value.into());
    let list = |value: &str| Tag::List(vec![text(value)]);
    let packs = compound(&[("Enabled", list("vanilla")), ("Disabled", list("mod:pack"))]);
    let fields = [
        ("DataPacks", Tag::Compound(packs)),
        ("enabled_features", list("minecraft:trade_rebalance")),
        ("removed_features", list("mod:gone")),
        ("ServerBrands", list("vanilla")),
        ("WasModded", Tag::Byte(1)),
        ("singleplayer_uuid", Tag::IntArray(vec![1, 2, 3, 4])),
    ];
    let mut data = level("a", 1).to_data();
    for (key, tag) in &fields {
        data.insert(*key, tag.clone());
    }
    let root = compound(&[("Data", Tag::Compound(data))]);
    fs::write(dir.0.join("level.dat"), gzip(&root)).unwrap();
    let value = world.load_level().unwrap().unwrap().value;
    world.save_level(&value).unwrap();
    let saved = world.load_level().unwrap().unwrap().value.data;
    for (key, tag) in &fields {
        assert_eq!(saved.get(key), Some(tag), "{key}");
    }
}

/// A stack too deep to be read back is lost alone, and not all the player carries.
#[test]
fn what_of_a_player_would_not_be_read_back_is_left_out_alone() {
    // `levels` compounds, itself counted.
    let deep = |levels: usize| {
        let mut held = Compound::new();
        for _ in 1..levels {
            held = compound(&[("a", Tag::Compound(held))]);
        }
        Tag::Compound(held)
    };
    let dir = Dir::new("deep-player");
    let world = dir.world();
    let fit = deep(MAX_DEPTH - 2);
    let over = deep(MAX_DEPTH - 1);
    let equipment = compound(&[("head", over.clone()), ("feet", fit.clone())]);
    let data = compound(&[
        ("Inventory", Tag::List(vec![over, fit.clone()])),
        ("equipment", Tag::Compound(equipment)),
        ("Health", Tag::Float(7.5)),
    ]);
    world.save_player(UUID, data).unwrap();
    let read = world.load_player(UUID).unwrap().value.unwrap();
    assert_eq!(read.get("Inventory"), Some(&Tag::List(vec![fit.clone()])));
    let equipment = Tag::Compound(compound(&[("feet", fit)]));
    assert_eq!(read.get("equipment"), Some(&equipment));
    assert_eq!(read.get("Health"), Some(&Tag::Float(7.5)));
}

#[test]
fn the_namespaces_with_a_saved_data_are_found_by_its_name() {
    let dir = Dir::new("namespaces");
    let world = WorldDir::open(&dir.0).unwrap();
    assert!(world.saved_data_namespaces("kept").unwrap().is_empty());
    for id in ["zed:kept", "minecraft:kept", "other:not_it"] {
        world.save_saved_data(None, id, Tag::Int(1)).unwrap();
    }
    std::fs::write(dir.0.join("data/file"), b"").unwrap();
    assert_eq!(
        world.saved_data_namespaces("kept").unwrap(),
        ["minecraft", "zed"]
    );
}

#[test]
fn a_saved_data_of_the_namespace_of_a_dot_stands_in_the_data_folder() {
    let dir = Dir::new("namespace-dot");
    let world = WorldDir::open(&dir.0).unwrap();
    world.save_saved_data(None, ".:kept", Tag::Int(1)).unwrap();
    assert!(dir.0.join("data/kept.dat").is_file());
    assert_eq!(world.saved_data_namespaces("kept").unwrap(), ["."]);
    let read = world.load_saved_data(None, ".:kept").unwrap();
    assert_eq!(read, Some(Tag::Int(1)));
    for refused in ["..:kept", "a:.", "a:../kept"] {
        let written = world.save_saved_data(None, refused, Tag::Int(2));
        assert!(written.is_err(), "{refused}");
    }
    // On Windows `a.` is the folder `a`: refused there, kept apart elsewhere.
    world.save_saved_data(None, "a:kept", Tag::Int(3)).unwrap();
    let dotted = world.save_saved_data(None, "a.:kept", Tag::Int(4));
    assert_eq!(dotted.is_err(), cfg!(windows));
    let read = world.load_saved_data(None, "a:kept").unwrap();
    assert_eq!(read, Some(Tag::Int(3)));
}
