//! The world at startup, after `net.minecraft.server.Main`: `session.lock`, then `level.dat`
//! and `world_gen_settings.dat`, read or created before the network listens, then the spawn
//! of a new world, which reads its chunk. No chunk is written.

use std::collections::HashMap;
use std::error::Error;
use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_game::generation::{NoiseGenerator, Shape};
use blazerod_game::loaded_chunks::LoadedChunk;
use blazerod_game::spawn::{initial_spawn, noise_spawn};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::ChunkPos;
use blazerod_world::flat::{FlatGenerator, FlatSettings, Layer};
use blazerod_world::save::{
    Difficulty, GameType, LevelData, MANUAL_CONVERSION, UNKNOWN_VERSION, WorldDir,
};

use crate::chunks::Source;
use crate::config::{self, Config};
use crate::generator::{self, Terrain};

const GEN_SETTINGS: &str = "minecraft:world_gen_settings";
/// Where [`GEN_SETTINGS`] is stored in a world.
const GEN_FILE: &str = "data/minecraft/world_gen_settings.dat";
/// The bottom and the height of the overworld (`dimension_type/overworld`).
pub const MIN_Y: i32 = -64;
pub const HEIGHT: u16 = 384;

/// An open world. `session.lock` is held while it lives.
#[derive(Debug)]
pub struct World {
    pub dir: Arc<WorldDir>,
    pub terrain: Terrain,
    /// The generator of an overworld of type normal, with `experimental-noise-terrain`.
    pub noise: Option<Arc<NoiseGenerator>>,
    /// The generator of `minecraft:the_nether`, where the overworld has `noise`: what a
    /// server opens that dimension with.
    pub nether: Option<Arc<NoiseGenerator>>,
    /// The generator of `minecraft:the_end`, likewise.
    pub end: Option<Arc<NoiseGenerator>>,
    /// The seed of `world_gen_settings.dat`.
    pub seed: i64,
    /// `level.dat`, as written at this start, or as read when nothing is written.
    pub level: LevelData,
}

/// Opens the world in `root`, or creates it. `None` when vanilla logs why and returns; an
/// error when it fails to start. An existing world is left as it was in both cases, except
/// that a damaged `level.dat` is replaced by `level.dat_old`, as in vanilla.
pub fn open(config: &Config, root: &Path) -> Result<Option<World>, Box<dyn Error>> {
    // One kind of separator in messages: Windows accepts `/` but writes `\`.
    let root = &root.components().collect::<PathBuf>();
    let dir = WorldDir::open(root).map_err(|error| match error {
        blazerod_world::Error::Locked(path) => {
            let path = std::path::absolute(&path).unwrap_or(path);
            let reason = "already locked (possibly by other Minecraft instance?)";
            Box::<dyn Error>::from(format!("{}: {reason}", path.display()))
        }
        error => named(root)(error),
    })?;
    let level_file = root.join("level.dat");
    let gen_file = gen_file(root);
    let level = match dir.load_level() {
        Ok(level) => level,
        Err(error @ blazerod_world::Error::Corrupt(_)) => {
            log::error!("Failed to load world data. World files may be corrupted. Shutting down.");
            log::error!("{}: {error}", level_file.display());
            return Ok(None);
        }
        Err(blazerod_world::Error::Unsupported(message)) if message == MANUAL_CONVERSION => {
            log::info!("{message}");
            return Ok(None);
        }
        // Vanilla throws there, and `Main` logs a failed start.
        Err(error @ blazerod_world::Error::Unsupported(_))
            if error.to_string().starts_with(UNKNOWN_VERSION) =>
        {
            return Err(named(&level_file)(error));
        }
        Err(error @ blazerod_world::Error::Unsupported(_)) => {
            log::info!("This world was created by an incompatible version.");
            log::info!("{}: {error}", level_file.display());
            return Ok(None);
        }
        Err(error) => return Err(named(&level_file)(error)),
    };
    let opened = match level {
        Some(level) => existing(&dir, root, level.value)?,
        None => create(&dir, root, config)?,
    };
    let Some((terrain, mut level)) = opened else {
        log::warn!("Failed to load datapacks, can't proceed with server load.");
        return Ok(None);
    };
    // Vanilla's `PackRepository` makes this folder.
    let datapacks = root.join("datapacks");
    std::fs::create_dir_all(&datapacks).map_err(named(&datapacks))?;
    let noise = match &terrain {
        Terrain::Unavailable(generator)
            if generator == "minecraft:noise" && config.experimental_noise_terrain =>
        {
            let overworld = (generator::OVERWORLD, Shape::OVERWORLD);
            let noise = noise_generator(&dir, &datapacks, overworld).map_err(|reason| {
                format!(
                    "{}: experimental-noise-terrain cannot be used: {reason}",
                    gen_file.display()
                )
            })?;
            log::warn!(
                "experimental-noise-terrain is on: the terrain has no structures and only some \
                 of its trees. Chunks are saved as their features are run. Those which this \
                 server saved before stay as they are, without ores or plants."
            );
            Some(Arc::new(noise))
        }
        Terrain::Unavailable(generator) => {
            log::warn!(
                "{}: the overworld uses the {generator} generator, which BlazerodMC does not \
             implement yet, so no terrain is generated. For a flat world, set level-type=flat \
             and a new level-name in server.properties: level-type does not change an existing \
             world.",
                gen_file.display()
            );
            None
        }
        Terrain::Flat(_) => None,
    };
    // `DedicatedServer.initServer` and `forceDifficulty`: the settings win over the
    // world at every start. Vanilla writes them with its first save.
    level.game_type = game_type(config.gamemode);
    level.difficulty = match config.difficulty {
        _ if level.hardcore => Difficulty::Hard,
        config::Difficulty::Peaceful => Difficulty::Peaceful,
        config::Difficulty::Easy => Difficulty::Easy,
        config::Difficulty::Normal => Difficulty::Normal,
        config::Difficulty::Hard => Difficulty::Hard,
    };
    // `createLevels`: a world whose spawn was never set gets one. Without terrain it
    // waits.
    if !level.initialized {
        if let Terrain::Flat(flat) = &terrain {
            let source = Source::new(&dir, flat_generator(flat))?;
            let origin = ChunkPos { x: 0, z: 0 };
            let chunk = load_or_generate(&source, origin);
            level.spawn = initial_spawn(flat, &chunk.chunk);
            level.initialized = true;
        } else if let Some(noise) = &noise {
            let source = Arc::new(Source::new(&dir, noise.clone())?);
            // As vanilla, the spawn is looked for on decorated chunks. None is saved.
            source.start_generation(noise.clone(), None)?;
            let mut read = HashMap::new();
            level.spawn = noise_spawn(noise.spawn_origin(), |pos| {
                let chunk = read
                    .entry(pos)
                    .or_insert_with(|| load_or_generate(&source, pos));
                chunk.chunk.clone()
            });
            source.stop_generation();
            level.initialized = true;
        }
    }
    dir.save_level(&level)
        .map_err(named(&root.join("level.dat")))?;
    let seed = match dir.load_saved_data(None, GEN_SETTINGS) {
        Ok(Some(Tag::Compound(data))) => generator::number(&data, "seed"),
        _ => None,
    };
    // A world whose Nether cannot be made opens all the same: nothing goes there yet.
    let beside = |name: &str, dimension: (&str, Shape)| {
        noise.as_ref().and_then(|_| {
            let made = noise_generator(&dir, &datapacks, dimension);
            made.map_err(|reason| log::warn!("{name} cannot be made: {reason}"))
                .ok()
                .map(Arc::new)
        })
    };
    let nether = beside("The Nether", ("minecraft:the_nether", Shape::NETHER));
    let end = beside("The End", ("minecraft:the_end", Shape::END));
    Ok(Some(World {
        dir: Arc::new(dir),
        terrain,
        noise,
        nether,
        end,
        // Both ways of opening a world have checked or written it.
        seed: seed.unwrap_or_default(),
        level,
    }))
}

/// The stored chunk, or the generated one: one which cannot be read is left as it is.
fn load_or_generate(source: &Source, pos: ChunkPos) -> Arc<LoadedChunk> {
    let chunk = source.ready(&mut source.regions(), pos);
    chunk.unwrap_or_else(|_| Arc::new(source.generate(pos)))
}

/// The noise generator of a dimension, from `world_gen_settings.dat`.
fn noise_generator(
    dir: &WorldDir,
    datapacks: &Path,
    (dimension, shape): (&str, Shape),
) -> Result<NoiseGenerator, String> {
    // What a datapack would change of the generation is not read.
    let entries = std::fs::read_dir(datapacks).map_err(|error| error.to_string())?;
    if entries.count() > 0 {
        return Err("the datapacks of a world are not read".into());
    }
    let data = dir.load_saved_data(None, GEN_SETTINGS);
    let data = data.map_err(|error| error.to_string())?;
    let data = match &data {
        Some(Tag::Compound(data)) => data,
        _ => return Err("no settings".into()),
    };
    let stem = match data.get("dimensions") {
        Some(Tag::Compound(dimensions)) => dimensions.get(dimension),
        _ => None,
    };
    let Some(Tag::Compound(stem)) = stem else {
        return Err(format!("no {dimension}"));
    };
    let seed = generator::number(data, "seed").ok_or("no seed")?;
    let generator = NoiseGenerator::new(stem, seed, shape.min_y, shape.height)?;
    // As vanilla reads it, on if the file does not say.
    Ok(match data.get("generate_structures") {
        Some(Tag::Byte(0)) => generator.without_structures(),
        _ => generator,
    })
}

/// The generator of a flat overworld.
pub fn flat_generator(flat: &FlatSettings) -> FlatGenerator {
    let biomes = WORLDGEN_BIOME.registry.entries.len() as u16;
    flat.generator(MIN_Y, HEIGHT, biomes)
}

fn gen_file(root: &Path) -> PathBuf {
    root.join(GEN_FILE).components().collect()
}

/// Names the file in an error meant for the console.
fn named<E: Display>(path: &Path) -> impl FnOnce(E) -> Box<dyn Error> {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
    move |error| format!("{}: {error}", path.display()).into()
}

/// Checks the stored generation settings.
fn existing(
    dir: &WorldDir,
    root: &Path,
    level: LevelData,
) -> Result<Option<(Terrain, LevelData)>, Box<dyn Error>> {
    let gen_file = gen_file(root);
    let data = match dir.load_saved_data(None, GEN_SETTINGS) {
        Ok(data) => data,
        // As an absent file: vanilla falls back to the dimensions of the datapacks.
        Err(error @ blazerod_world::Error::Corrupt(_)) => {
            log::error!("{}: {error}", gen_file.display());
            None
        }
        Err(error) => return Err(named(&gen_file)(error)),
    };
    let terrain = data.as_ref().and_then(stored_terrain);
    let Some(terrain) = terrain else {
        log::error!(
            "Unable to read or access the world gen settings file! Falling back to the default \
             settings with a random world seed. {}",
            gen_file.display()
        );
        // The vanilla datapack declares no dimension, so the fallback has no overworld.
        log::error!("Overworld settings missing");
        return Ok(None);
    };
    Ok(Some((terrain, level)))
}

fn stored_terrain(data: &Tag) -> Option<Terrain> {
    let Tag::Compound(data) = data else {
        return None;
    };
    generator::number(data, "seed")?;
    for key in ["generate_structures", "bonus_chest"] {
        if data.get(key).is_some() {
            generator::number(data, key)?;
        }
    }
    let Some(Tag::Compound(dimensions)) = data.get("dimensions") else {
        return None;
    };
    let terrain = generator::terrain(dimensions)?;
    if let Terrain::Flat(flat) = &terrain
        && total_height(&flat.layers) > generator::MAX_HEIGHT
    {
        log::error!("Sum of layer heights is > {}", generator::MAX_HEIGHT);
        return None;
    }
    Some(terrain)
}

/// The `int` sum of `FlatLevelGeneratorSettings.validateHeight`, which wraps.
fn total_height(layers: &[Layer]) -> i32 {
    layers
        .iter()
        .fold(0, |sum, l| sum.wrapping_add(l.height.into()))
}

/// Writes `world_gen_settings.dat`, before the caller writes `level.dat`: interrupted in
/// between, the world is still a new one. Settings already stored are used instead of new ones: vanilla overwrites
/// them without reading them.
fn create(
    dir: &WorldDir,
    root: &Path,
    config: &Config,
) -> Result<Option<(Terrain, LevelData)>, Box<dyn Error>> {
    let gen_file = gen_file(root);
    let mut corrupt = false;
    let stored = match dir.load_saved_data(None, GEN_SETTINGS) {
        Ok(data) => data,
        Err(error @ blazerod_world::Error::Corrupt(_)) => {
            log::warn!("{}: {error}", gen_file.display());
            corrupt = true;
            None
        }
        Err(error) => return Err(named(&gen_file)(error)),
    };

    log::info!("No existing world data, creating new world");
    let (terrain, settings) = match stored {
        // Readable but unusable is no proof of corruption: left for the owner to sort out.
        Some(data) => {
            let terrain = stored_terrain(&data).ok_or_else(|| {
                named(&gen_file)("these world generation settings cannot be used, move them away")
            })?;
            log::info!("Using the settings stored in {}", gen_file.display());
            (terrain, None)
        }
        None => {
            let Some((terrain, data)) = new_settings(config)? else {
                return Ok(None);
            };
            (terrain, Some(data))
        }
    };

    let mut level = LevelData::new(config.level_name.as_str());
    level.hardcore = config.hardcore;
    if config.initial_enabled_packs != ["vanilla"] || config.initial_disabled_packs != [""] {
        log::warn!("Datapack selection is not supported yet: only the vanilla pack is enabled");
    }

    if let Some(data) = settings {
        // Only once the new settings are ready, so that failed starts add no copy.
        let aside = corrupt
            .then(|| dir.set_aside_saved_data(None, GEN_SETTINGS))
            .transpose()
            .map_err(named(&gen_file))?;
        if let Err(error) = dir.save_saved_data(None, GEN_SETTINGS, data) {
            if let Some(aside) = aside {
                let _ = std::fs::remove_file(aside);
            }
            return Err(named(&gen_file)(error));
        }
        if let Some(aside) = aside {
            log::warn!(
                "{} is replaced, and a copy is kept in {}",
                gen_file.display(),
                aside.display()
            );
        }
    }
    Ok(Some((terrain, level)))
}

fn game_type(mode: config::GameMode) -> GameType {
    match mode {
        config::GameMode::Survival => GameType::Survival,
        config::GameMode::Creative => GameType::Creative,
        config::GameMode::Adventure => GameType::Adventure,
        config::GameMode::Spectator => GameType::Spectator,
    }
}

/// The generation settings `server.properties` asks of a new world. `None` when vanilla fails
/// to load them.
fn new_settings(config: &Config) -> Result<Option<(Terrain, Tag)>, Box<dyn Error>> {
    let seed = match config.level_seed {
        Some(seed) => seed,
        None => {
            let mut bytes = [0; 8];
            getrandom::fill(&mut bytes)?;
            i64::from_le_bytes(bytes)
        }
    };
    let dimensions = match generator::dimensions(&config.level_type, &config.generator_settings) {
        Ok(dimensions) => dimensions,
        Err(number) => {
            log::error!("Number has unsupported scale: {}", number.0);
            return Ok(None);
        }
    };
    let terrain = generator::terrain(&dimensions).ok_or("Overworld settings missing")?;
    let mut data = Compound::new();
    data.insert("seed", Tag::Long(seed));
    let structures = config.generate_structures.into();
    data.insert("generate_structures", Tag::Byte(structures));
    data.insert("bonus_chest", Tag::Byte(0));
    data.insert("dimensions", Tag::Compound(dimensions));
    Ok(Some((terrain, Tag::Compound(data))))
}

#[cfg(test)]
mod tests;
