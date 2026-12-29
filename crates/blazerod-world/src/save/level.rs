//! `level.dat` (`PrimaryLevelData.parse` and `setTagData`, `LevelSettings.parse`).

use std::path::Path;

use blazerod_nbt::{Compound, Tag, UNCOMPRESSED_QUOTA};

use super::{DATA_VERSION, Error, VERSION_NAME, check_version, file, number};

/// `PrimaryLevelData` always writes this version of the Anvil format.
const STORAGE_VERSION: i32 = 19133;
/// The McRegion version, which `Main` rejects with [`MANUAL_CONVERSION`].
const MCREGION_VERSION: i32 = 19132;

/// Message of `Main` for a world requiring manual conversion: the [`Error::Unsupported`] carries
/// it.
pub const MANUAL_CONVERSION: &str =
    "This world must be opened in an older version (like 1.6.4) to be safely converted";
/// Start of the message of `makeLevelSummary` for any other storage version, followed by its number
/// in hexadecimal. Vanilla then fails at startup.
pub const UNKNOWN_VERSION: &str = "Unknown data version: ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameType {
    Survival,
    Creative,
    Adventure,
    Spectator,
}

impl GameType {
    const ALL: [Self; 4] = [
        Self::Survival,
        Self::Creative,
        Self::Adventure,
        Self::Spectator,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difficulty {
    Peaceful,
    Easy,
    Normal,
    Hard,
}

impl Difficulty {
    const NAMES: [(Self, &'static str); 4] = [
        (Self::Peaceful, "peaceful"),
        (Self::Easy, "easy"),
        (Self::Normal, "normal"),
        (Self::Hard, "hard"),
    ];
}

/// World spawn point (`LevelData.RespawnData`).
#[derive(Debug, Clone, PartialEq)]
pub struct Spawn {
    pub dimension: String,
    pub pos: [i32; 3],
    pub yaw: f32,
    pub pitch: f32,
}

impl Default for Spawn {
    fn default() -> Self {
        Self {
            dimension: "minecraft:overworld".into(),
            pos: [0; 3],
            yaw: 0.0,
            pitch: 0.0,
        }
    }
}

/// Content of `level.dat`. Game rules, weather and generation are saved data kept separately. The
/// fields not listed here are rewritten as they were read.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelData {
    pub name: String,
    pub game_type: GameType,
    pub difficulty: Difficulty,
    pub hardcore: bool,
    pub difficulty_locked: bool,
    pub allow_commands: bool,
    pub initialized: bool,
    /// Game time in ticks (`Time`).
    pub time: i64,
    pub spawn: Spawn,
    /// The `Data` compound read.
    pub(super) data: Compound,
}

impl LevelData {
    /// New world, with the initial values of `PrimaryLevelData`.
    pub fn new(name: impl Into<String>) -> Self {
        let mut data = Compound::new();
        data.insert("ServerBrands", Tag::List(Vec::new()));
        data.insert("WasModded", Tag::Byte(0));
        data.insert("DataPacks", Tag::Compound(vanilla_packs()));
        Self {
            name: name.into(),
            game_type: GameType::Survival,
            difficulty: Difficulty::Normal,
            hardcore: false,
            difficulty_locked: false,
            allow_commands: false,
            initialized: false,
            time: 0,
            spawn: Spawn::default(),
            data,
        }
    }

    /// The `Data` compound of a file, empty if missing (`getCompoundOrEmpty`).
    pub(super) fn read_raw(path: &Path) -> Result<Compound, Error> {
        let root = file::read_gzip(path, UNCOMPRESSED_QUOTA)?;
        Ok(compound(&root, "Data"))
    }

    /// Rejects another version, in the order of `Main`; a missing or invalid field takes vanilla's
    /// value, without a message, like `Dynamic.asInt` and its neighbors.
    pub(super) fn parse(data: Compound) -> Result<Self, Error> {
        let storage = data.get("version").and_then(int).unwrap_or(0);
        if storage == MCREGION_VERSION {
            return Err(Error::Unsupported(MANUAL_CONVERSION.into()));
        }
        if storage != STORAGE_VERSION {
            let message = format!("{UNKNOWN_VERSION}{storage:x}");
            return Err(Error::Unsupported(message));
        }
        let series = string(&compound(&data, "Version"), "Series");
        if let Some(series) = series.filter(|series| series != "main") {
            return Err(Error::Unsupported(format!(
                "world of the {series} series, incompatible with main"
            )));
        }
        // Vanilla converts a world of another `DataVersion`; here it is rejected.
        check_version(number(&data, "DataVersion").unwrap_or(-1))?;
        // `NbtOps.getBooleanValue`: any non-zero number.
        let flag = |compound: &Compound, key| real(compound.get(key)?).map(|value| value != 0.0);
        // `GameType.byId` returns survival if out of bounds.
        let game_type = data.get("GameType").and_then(int).unwrap_or(0);
        let game_type = usize::try_from(game_type)
            .ok()
            .and_then(|id| GameType::ALL.get(id).copied())
            .unwrap_or(GameType::Survival);
        // All three fields are required, otherwise the whole group takes its default values.
        let settings = compound(&data, "difficulty_settings");
        let name = string(&settings, "difficulty");
        let difficulty = Difficulty::NAMES
            .iter()
            .find(|(_, known)| name.as_deref() == Some(*known));
        let (difficulty, hardcore, locked) = match (
            difficulty,
            flag(&settings, "hardcore"),
            flag(&settings, "locked"),
        ) {
            (Some(&(difficulty, _)), Some(hardcore), Some(locked)) => {
                (difficulty, hardcore, locked)
            }
            _ => (Difficulty::Normal, false, false),
        };
        Ok(Self {
            name: string(&data, "LevelName").unwrap_or_default(),
            game_type,
            difficulty,
            hardcore,
            difficulty_locked: locked,
            allow_commands: flag(&data, "allowCommands").unwrap_or(game_type == GameType::Creative),
            initialized: flag(&data, "initialized").unwrap_or(true),
            time: number(&data, "Time").unwrap_or(0),
            spawn: spawn(&compound(&data, "spawn")).unwrap_or_default(),
            data,
        })
    }

    /// The `Data` compound to write, with the current version and time.
    pub(super) fn to_data(&self) -> Compound {
        let mut data = self.data.clone();

        let mut version = compound(&data, "Version");
        version.insert("Name", Tag::String(VERSION_NAME.into()));
        version.insert("Id", Tag::Int(DATA_VERSION));
        version.insert("Snapshot", Tag::Byte(0));
        version.insert("Series", Tag::String("main".into()));
        data.insert("Version", Tag::Compound(version));

        let mut history = match data.get("version_history") {
            Some(Tag::List(history)) => history.clone(),
            _ => Vec::new(),
        };
        if history.last() != Some(&Tag::Int(DATA_VERSION)) {
            history.push(Tag::Int(DATA_VERSION));
        }
        data.insert("version_history", Tag::List(history));

        let mut settings = compound(&data, "difficulty_settings");
        let (_, difficulty) = Difficulty::NAMES[self.difficulty as usize];
        settings.insert("difficulty", Tag::String(difficulty.into()));
        settings.insert("hardcore", Tag::Byte(self.hardcore.into()));
        settings.insert("locked", Tag::Byte(self.difficulty_locked.into()));
        data.insert("difficulty_settings", Tag::Compound(settings));

        let mut spawn = compound(&data, "spawn");
        let dimension = self.spawn.dimension.as_str();
        spawn.insert("dimension", Tag::String(dimension.into()));
        spawn.insert("pos", Tag::IntArray(self.spawn.pos.to_vec()));
        spawn.insert("yaw", Tag::Float(self.spawn.yaw));
        spawn.insert("pitch", Tag::Float(self.spawn.pitch));
        data.insert("spawn", Tag::Compound(spawn));

        let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
        data.insert("LastPlayed", Tag::Long(now.as_millis() as i64));
        data.insert("LevelName", Tag::String(self.name.as_str().into()));
        data.insert("GameType", Tag::Int(self.game_type as i32));
        data.insert("allowCommands", Tag::Byte(self.allow_commands.into()));
        data.insert("initialized", Tag::Byte(self.initialized.into()));
        data.insert("Time", Tag::Long(self.time));
        data.insert("DataVersion", Tag::Int(DATA_VERSION));
        data.insert("version", Tag::Int(STORAGE_VERSION));
        data
    }
}

/// `DataPacks` of a world with only the vanilla pack, as `Main` writes it with default settings:
/// the built-in packs not enabled are listed as disabled.
fn vanilla_packs() -> Compound {
    let list = |names: &[&str]| Tag::List(names.iter().map(|&n| Tag::String(n.into())).collect());
    let mut packs = Compound::new();
    packs.insert("Enabled", list(&["vanilla"]));
    let disabled = [
        "minecart_improvements",
        "redstone_experiments",
        "trade_rebalance",
    ];
    packs.insert("Disabled", list(&disabled));
    packs
}

fn compound(parent: &Compound, key: &str) -> Compound {
    match parent.get(key) {
        Some(Tag::Compound(child)) => child.clone(),
        _ => Compound::new(),
    }
}

fn string(parent: &Compound, key: &str) -> Option<String> {
    match parent.get(key)? {
        Tag::String(value) => Some(value.to_string_lossy()),
        _ => None,
    }
}

/// An NBT number, integer or floating-point.
fn real(tag: &Tag) -> Option<f64> {
    Some(match tag {
        Tag::Byte(value) => (*value).into(),
        Tag::Short(value) => (*value).into(),
        Tag::Int(value) => (*value).into(),
        Tag::Long(value) => *value as f64,
        Tag::Float(value) => (*value).into(),
        Tag::Double(value) => *value,
        _ => return None,
    })
}

/// `Number.intValue`: a `long` is truncated, a float clamped.
fn int(tag: &Tag) -> Option<i32> {
    match tag {
        Tag::Long(value) => Some(*value as i32),
        _ => real(tag).map(|value| value as i32),
    }
}

/// `BlockPos.CODEC` (`Codec.INT_STREAM`): an array or a list of three numbers, each converted to an
/// `int`.
fn block_pos(tag: &Tag) -> Option<[i32; 3]> {
    let values: Vec<i32> = match tag {
        Tag::IntArray(values) => values.clone(),
        Tag::ByteArray(values) => values.iter().map(|&v| v.into()).collect(),
        Tag::LongArray(values) => values.iter().map(|&v| v as i32).collect(),
        Tag::List(values) => values.iter().map(int).collect::<Option<_>>()?,
        _ => return None,
    };
    values.try_into().ok()
}

/// `Identifier.tryParse`, in its full form `namespace:path`.
fn identifier(value: &str) -> Option<String> {
    let (namespace, path) = value.split_once(':').unwrap_or(("", value));
    let namespace = if namespace.is_empty() {
        "minecraft"
    } else {
        namespace
    };
    let valid = |b: u8| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'.' | b'-');
    (namespace != ".."
        && namespace.bytes().all(valid)
        && path.bytes().all(|b| valid(b) || b == b'/'))
    .then(|| format!("{namespace}:{path}"))
}

/// `LevelData.RespawnData.CODEC`: `None` if a field is missing or invalid.
fn spawn(data: &Compound) -> Option<Spawn> {
    let angle = |key, bound: f32| {
        let value = real(data.get(key)?)? as f32;
        (-bound..=bound).contains(&value).then_some(value)
    };
    Some(Spawn {
        dimension: identifier(&string(data, "dimension")?)?,
        pos: block_pos(data.get("pos")?)?,
        yaw: angle("yaw", 180.0)?,
        pitch: angle("pitch", 90.0)?,
    })
}
