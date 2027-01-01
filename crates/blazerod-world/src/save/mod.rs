//! Files of a world outside regions: `level.dat`, players and saved data (`LevelStorageSource`,
//! `PlayerDataStorage`, `SavedDataStorage`).
//!
//! Synchronous interface. Files of another `DataVersion` are rejected with [`Error::Unsupported`]
//! and left intact: conversion of old worlds does not exist yet. The fallback to the backup copy
//! follows the rule of [`Error`], a deliberate deviation from vanilla.

mod file;
mod level;
mod lock;
#[cfg(test)]
mod tests;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use blazerod_nbt::{Compound, MAX_DEPTH, Tag};

use crate::Error;

pub use level::{Difficulty, GameType, LevelData, MANUAL_CONVERSION, Spawn, UNKNOWN_VERSION};
use lock::DirectoryLock;

/// `SharedConstants.WORLD_VERSION` and `world_version` of the `version.json` of the 26.4.1 jar.
pub const DATA_VERSION: i32 = 5141;
pub const VERSION_NAME: &str = "26.4.1";

/// Result of a read with fallback to the backup.
#[derive(Debug)]
pub struct Loaded<T> {
    pub value: T,
    /// Why the main file, although expected, was not used: to be logged.
    pub recovered: Option<Error>,
}

/// Directory of a world, locked as long as the value lives.
#[derive(Debug)]
pub struct WorldDir {
    root: PathBuf,
    _lock: DirectoryLock,
}

impl WorldDir {
    /// Creates the directory if needed and takes `session.lock`.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, Error> {
        let root = root.into();
        let _lock = DirectoryLock::acquire(&root)?;
        Ok(Self { root, _lock })
    }

    /// The folder of the world.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `icon.png` of this world (`LevelStorageAccess.getIconFile`).
    #[must_use]
    pub fn icon_file(&self) -> PathBuf {
        self.root.join("icon.png")
    }

    /// Directory of a dimension (`DimensionType.getStorageFolder`), where `region`, `entities`,
    /// `poi` and `data` are.
    pub fn dimension_dir(&self, dimension: &str) -> Result<PathBuf, Error> {
        resolve(&self.root.join("dimensions"), dimension)
    }

    /// `None` for a new world. An unreadable `level.dat` is replaced by `level.dat_old` and set
    /// aside (`getUnfixedDataTagWithFallback`, `restoreLevelDataFromOld`). This read can therefore
    /// rename: never during a [`Self::save_level`].
    pub fn load_level(&self) -> Result<Option<Loaded<LevelData>>, Error> {
        let main = self.root.join("level.dat");
        let old = self.root.join("level.dat_old");
        if !main.try_exists()? && !old.try_exists()? {
            return Ok(None);
        }
        let (data, recovered) = match LevelData::read_raw(&main) {
            Ok(data) => (data, None),
            Err(error) => {
                let error = error.recoverable()?;
                log::warn!("Failed to load world data from {}: {error}", main.display());
                log::info!("Attempting to use fallback {}", old.display());
                match LevelData::read_raw(&old) {
                    Ok(data) => (data, Some(error)),
                    // Without a backup, it is the main file's failure that counts.
                    Err(old_error) if old_error.is_absent() => return Err(error),
                    Err(old_error) => {
                        let old = old.display();
                        log::warn!("Failed to load world data from {old}: {old_error}");
                        return Err(old_error);
                    }
                }
            }
        };
        // Before any modification: a rejected world stays as is.
        let value = LevelData::parse(data)?;
        if recovered.is_some() {
            let name = format!("level.dat_corrupted_{}", timestamp());
            // As in vanilla, a failure does not prevent using the data read.
            if let Err(error) = file::replace(&main, &old, Some(&self.root.join(name)), false) {
                log::warn!(
                    "Failed to restore {} from level.dat_old: {error}",
                    main.display()
                );
            }
        }
        Ok(Some(Loaded { value, recovered }))
    }

    /// Writes a temporary file, then keeps the old `level.dat` as `level.dat_old`.
    pub fn save_level(&self, level: &LevelData) -> Result<(), Error> {
        let mut root = Compound::new();
        root.insert("Data", Tag::Compound(level.to_data()));
        let main = self.root.join("level.dat");
        let old = self.root.join("level.dat_old");
        let backup = readable(&main)?.then_some(old.as_path());
        file::save(&self.root, "level", &root, &main, backup)
    }

    fn player_dir(&self) -> PathBuf {
        self.root.join("players").join("data")
    }

    /// `PlayerDataStorage.load`: a corrupted `.dat` is copied aside, then `.dat_old` is used. A
    /// `None` value designates a new player, and also, as in vanilla, a player whose two files are
    /// corrupted: see `recovered`. On error, refuse the connection and save nothing for this
    /// player.
    pub fn load_player(&self, uuid: u128) -> Result<Loaded<Option<Compound>>, Error> {
        let directory = self.player_dir();
        let name = hyphenated(uuid);
        let main = directory.join(format!("{name}.dat"));
        let mut recovered = None;
        match file::read_gzip(&main, u64::MAX) {
            Ok(data) => return player(data, None),
            Err(error) if error.is_absent() => {}
            Err(error) => recovered = Some(error.recoverable()?),
        }
        let corrupted = recovered.is_some();
        if let Some(error) = &recovered {
            log::warn!("Failed to load player data for {name}: {error}");
        }
        let data = match file::read_gzip(&directory.join(format!("{name}.dat_old")), u64::MAX) {
            Ok(data) => Some(data),
            Err(error) if error.is_absent() => None,
            Err(error) => {
                let error = error.recoverable()?;
                log::warn!("Failed to load player data for {name} from its backup: {error}");
                recovered.get_or_insert(error);
                None
            }
        };
        let loaded = match data {
            Some(data) => player(data, recovered)?,
            None => Loaded {
                value: None,
                recovered,
            },
        };
        // Last: a rejection higher up leaves nothing behind.
        if corrupted {
            let aside = format!("{name}_corrupted_{}.dat", timestamp());
            fs::copy(&main, directory.join(aside))?;
        }
        Ok(loaded)
    }

    /// `PlayerDataStorage.save`. `DataVersion` is added here.
    pub fn save_player(&self, uuid: u128, mut data: Compound) -> Result<(), Error> {
        data.insert("DataVersion", Tag::Int(DATA_VERSION));
        leave_out_too_deep(&mut data, uuid);
        let directory = self.player_dir();
        fs::create_dir_all(&directory)?;
        let name = hyphenated(uuid);
        let main = directory.join(format!("{name}.dat"));
        let old = directory.join(format!("{name}.dat_old"));
        let backup = readable(&main)?.then_some(old.as_path());
        file::save(&directory, &format!("{name}-"), &data, &main, backup)
    }

    fn player_json(&self, folder: &str, uuid: u128) -> PathBuf {
        let directory = self.root.join("players").join(folder);
        directory.join(format!("{}.json", hyphenated(uuid)))
    }

    /// The file of the advancements of a player as written, `None` if there is none.
    pub fn load_advancements(&self, uuid: u128) -> Result<Option<String>, Error> {
        self.load_player_json("advancements", uuid)
    }

    /// Vanilla rewrites the file in place; here a temporary file replaces it with one rename.
    pub fn save_advancements(&self, uuid: u128, text: &str) -> Result<(), Error> {
        self.save_player_json("advancements", uuid, text)
    }

    /// The file of the statistics of a player as written, `None` if there is none.
    pub fn load_statistics(&self, uuid: u128) -> Result<Option<String>, Error> {
        self.load_player_json("stats", uuid)
    }

    /// As [`Self::save_advancements`].
    pub fn save_statistics(&self, uuid: u128, text: &str) -> Result<(), Error> {
        self.save_player_json("stats", uuid, text)
    }

    fn load_player_json(&self, folder: &str, uuid: u128) -> Result<Option<String>, Error> {
        match fs::read_to_string(self.player_json(folder, uuid)) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn save_player_json(&self, folder: &str, uuid: u128, text: &str) -> Result<(), Error> {
        let path = self.player_json(folder, uuid);
        let directory = path.parent().unwrap_or(&self.root);
        fs::create_dir_all(directory)?;
        let prefix = format!("{}-", hyphenated(uuid));
        // No copy of the old one is kept: nothing would read it, and the one rename leaves the
        // old file until the new one is in its place.
        file::save_with(directory, &prefix, ".json", &path, None, |mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
    }

    /// `<world>/data` for the server, `<dimension>/data` otherwise.
    fn saved_data_path(&self, dimension: Option<&str>, id: &str) -> Result<PathBuf, Error> {
        let base = match dimension {
            Some(dimension) => self.dimension_dir(dimension)?,
            None => self.root.clone(),
        };
        let mut path = resolve(&base.join("data"), id)?.into_os_string();
        path.push(".dat");
        Ok(path.into())
    }

    /// The `data` tag of saved data, `None` if the file does not exist. Vanilla logs any read error
    /// then starts again from empty data; here it propagates, and only [`Error::Corrupt`] allows
    /// doing the same without risk.
    pub fn load_saved_data(&self, dimension: Option<&str>, id: &str) -> Result<Option<Tag>, Error> {
        let path = self.saved_data_path(dimension, id)?;
        let root = match file::read_maybe_gzip(&path) {
            Err(error) if error.is_absent() => return Ok(None),
            root => root?,
        };
        // `SavedDataStorage.LEGACY_DATA_VERSION` when the field is missing.
        check_version(number(&root, "DataVersion").unwrap_or(1343))?;
        match root.get("data") {
            Some(data) => Ok(Some(data.clone())),
            None => Err(Error::Corrupt("saved data without a `data` tag".into())),
        }
    }

    /// The namespaces under `data` of the world which have saved data of the path `name`.
    pub fn saved_data_namespaces(&self, name: &str) -> Result<Vec<String>, Error> {
        let entries = match fs::read_dir(self.root.join("data")) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let mut found = Vec::new();
        for entry in entries {
            let entry = entry?;
            let Ok(namespace) = entry.file_name().into_string() else {
                continue;
            };
            let id = format!("{namespace}:{name}");
            // A name which is no namespace has nothing of ours in it.
            if self
                .saved_data_path(None, &id)
                .is_ok_and(|path| path.is_file())
            {
                found.push(namespace);
            }
        }
        // The namespace `.`, which no folder is listed as.
        let here = format!(".:{name}");
        if self
            .saved_data_path(None, &here)
            .is_ok_and(|path| path.is_file())
        {
            found.push(".".to_owned());
        }
        found.sort_unstable();
        Ok(found)
    }

    /// Copies corrupted saved data as `<file>_corrupted_<date>` before it is replaced,
    /// overwriting nothing, and returns the path of the copy.
    pub fn set_aside_saved_data(
        &self,
        dimension: Option<&str>,
        id: &str,
    ) -> Result<PathBuf, Error> {
        let path = self.saved_data_path(dimension, id)?;
        let mut aside = path.clone().into_os_string();
        aside.push(format!("_corrupted_{}", timestamp()));
        let aside = PathBuf::from(aside);
        let mut source = fs::File::open(&path)?;
        let mut copy = fs::File::create_new(&aside)?;
        std::io::copy(&mut source, &mut copy)?;
        copy.sync_all()?;
        Ok(aside)
    }

    /// Vanilla rewrites the file in place; here a temporary file replaces it with a single rename,
    /// so that an interruption leaves a complete version.
    pub fn save_saved_data(
        &self,
        dimension: Option<&str>,
        id: &str,
        data: Tag,
    ) -> Result<(), Error> {
        let path = self.saved_data_path(dimension, id)?;
        let directory = path.parent().unwrap_or(&self.root);
        fs::create_dir_all(directory)?;
        let mut root = Compound::new();
        root.insert("data", data);
        root.insert("DataVersion", Tag::Int(DATA_VERSION));
        file::save(directory, "saved-", &root, &path, None)
    }
}

fn player(data: Compound, recovered: Option<Error>) -> Result<Loaded<Option<Compound>>, Error> {
    check_version(number(&data, "DataVersion").unwrap_or(-1))?;
    Ok(Loaded {
        value: Some(data),
        recovered,
    })
}

/// Does the file in place deserve to become the backup copy? A corrupted file would overwrite the
/// good one; it is replaced without rotation.
fn readable(path: &Path) -> Result<bool, Error> {
    match file::read_gzip(path, u64::MAX) {
        Ok(_) => Ok(true),
        Err(error) => error.recoverable().map(|_| false),
    }
}

/// Resolves an identifier `namespace:path` under `base` without being able to leave it.
fn resolve(base: &Path, id: &str) -> Result<PathBuf, Error> {
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let valid = |part: &str| {
        // Windows drops a dot at the end of a name: `a.` would be the folder `a`.
        !matches!(part, "" | "." | "..")
            && !(cfg!(windows) && part.ends_with('.'))
            && part
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-'))
    };
    // `.` is a namespace like another for vanilla: its files stand in the folder itself.
    if !(namespace == "." || valid(namespace)) || !path.split('/').all(valid) {
        return Err(Error::InvalidId(id.into()));
    }
    Ok(path
        .split('/')
        .fold(base.join(namespace), |path, part| path.join(part)))
}

/// Any numeric value, like the codecs' `asInt` and `asLong`.
fn number(compound: &Compound, key: &str) -> Option<i64> {
    match compound.get(key)? {
        Tag::Byte(value) => Some((*value).into()),
        Tag::Short(value) => Some((*value).into()),
        Tag::Int(value) => Some((*value).into()),
        Tag::Long(value) => Some(*value),
        Tag::Float(value) => Some(*value as i64),
        Tag::Double(value) => Some(*value as i64),
        _ => None,
    }
}

pub(crate) fn check_version(found: i64) -> Result<(), Error> {
    let expected = i64::from(DATA_VERSION);
    if found == expected {
        return Ok(());
    }
    let gap = if found < expected {
        "older (conversion is not supported)"
    } else {
        "newer"
    };
    Err(Error::Unsupported(format!(
        "DataVersion {found} is {gap} than {expected} ({VERSION_NAME}), file left untouched"
    )))
}

/// `FileNameDateFormatter.FORMATTER`, in local time.
fn timestamp() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
}

/// `UUID.toString`.
pub fn hyphenated(uuid: u128) -> String {
    let hex = format!("{uuid:032x}");
    [
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..],
    ]
    .join("-")
}

/// Takes out of the file of a player what would not be read back, an entry of a list (a stack of
/// the inventory) or of a compound (a slot of the equipment) alone and never the whole file.
fn leave_out_too_deep(data: &mut Compound, uuid: u128) {
    // The root is one level, the list or the compound under it another.
    let fits = |tag: &Tag| !tag.nests_more_than(MAX_DEPTH - 2);
    let mut pruned = Vec::new();
    for (key, value) in data.iter() {
        if !value.nests_more_than(MAX_DEPTH - 1) {
            continue;
        }
        let value = match value {
            Tag::List(list) => Tag::List(list.iter().filter(|tag| fits(tag)).cloned().collect()),
            Tag::Compound(compound) => {
                let mut left = Compound::new();
                for (key, value) in compound.iter().filter(|(_, tag)| fits(tag)) {
                    left.insert(key.clone(), value.clone());
                }
                Tag::Compound(left)
            }
            other => other.clone(),
        };
        pruned.push((key.clone(), value));
    }
    for (key, value) in pruned {
        log::warn!(
            "Player {}: a part of {} nests too deep to be read back and is not saved",
            hyphenated(uuid),
            key.to_string_lossy()
        );
        data.insert(key, value);
    }
}
