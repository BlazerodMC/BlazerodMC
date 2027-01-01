use blazerod_data::Block;
use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::save::WorldDir;

use super::*;
use crate::properties::Properties;
use crate::test_dir;
use blazerod_game::generation::{Generator, Shape};

fn config(properties: &str) -> Config {
    Config::load(&mut Properties::parse(properties).unwrap()).unwrap()
}

fn open_flat(dir: &Path, properties: &str) -> Option<World> {
    open(&config(&format!("level-type=flat\n{properties}")), dir).unwrap()
}

fn plains() -> u16 {
    WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap()
}

fn files(dir: &Path) -> Vec<(Vec<u8>, &'static str)> {
    ["level.dat", "data/minecraft/world_gen_settings.dat"]
        .into_iter()
        .filter_map(|name| Some((std::fs::read(dir.join(name)).ok()?, name)))
        .collect()
}

fn gen_settings(dir: &Path) -> Compound {
    let world = WorldDir::open(dir).unwrap();
    match world.load_saved_data(None, GEN_SETTINGS).unwrap() {
        Some(Tag::Compound(data)) => data,
        other => panic!("{other:?}"),
    }
}

#[test]
fn creates_then_reopens_a_world_under_its_lock() {
    let dir = test_dir("world");
    let settings = "level-seed=-7\ngenerate-structures=false\ngamemode=creative\nhardcore=true";
    let world = open_flat(&dir, settings).unwrap();
    assert_eq!(
        world.terrain,
        Terrain::Flat(FlatSettings::default_with(plains()))
    );
    let busy = open(&config(""), &dir).unwrap_err().to_string();
    assert!(busy.contains("already locked"), "{busy}");
    drop(world);
    assert!(dir.join("datapacks").is_dir());

    let data = gen_settings(&dir);
    assert_eq!(data.get("seed"), Some(&Tag::Long(-7)));
    assert_eq!(data.get("generate_structures"), Some(&Tag::Byte(0)));

    // The settings of the file count, not those of `server.properties`.
    let world = open(&config("level-seed=1"), &dir).unwrap().unwrap();
    assert_eq!(
        world.terrain,
        Terrain::Flat(FlatSettings::default_with(plains()))
    );
    drop(world);
    assert_eq!(gen_settings(&dir), data);
    assert!(dir.join("level.dat_old").exists());
    let level = WorldDir::open(&dir)
        .unwrap()
        .load_level()
        .unwrap()
        .unwrap()
        .value;
    // The game type follows `server.properties` at every start.
    assert_eq!(level.game_type, GameType::Survival);
    assert!(level.hardcore && level.initialized);
    // On top of the four layers of the default flat world.
    assert_eq!(level.spawn.pos[1], -60);
    assert_eq!(level.name, "world");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn generator_settings_shape_the_flat_world() {
    let dir = test_dir("world-flat");
    let settings = r#"generator-settings={"biome"\:"desert","layers"\:[{"block"\:"stone","height"\:2.9},{"block"\:"nope","height"\:1},{"block"\:"dirt","height"\:-1}]}"#;
    let world = open_flat(&dir, settings).unwrap();
    let layer = Layer {
        height: 2,
        block: Block::STONE,
    };
    let desert = WORLDGEN_BIOME.registry.id("minecraft:desert").unwrap();
    let expected = FlatSettings {
        layers: vec![layer],
        biome: desert,
    };
    assert_eq!(world.terrain, Terrain::Flat(expected));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn other_presets_are_stored_but_never_flattened() {
    for (level_type, generator) in [
        ("normal", "minecraft:noise"),
        ("largebiomes", "minecraft:noise"),
        ("minecraft\\:debug_all_block_states", "minecraft:debug"),
    ] {
        let dir = test_dir("world-other");
        let properties = format!("level-type={level_type}");
        let world = open(&config(&properties), &dir).unwrap().unwrap();
        assert_eq!(world.terrain, Terrain::Unavailable(generator.into()));
        // No terrain to find a spawn on: it waits for a server that has one.
        assert!(!world.level.initialized);
        drop(world);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_world_that_cannot_be_opened_is_left_alone() {
    let dir = test_dir("world-refused");
    let gen_file = dir.join(GEN_FILE);
    drop(open_flat(&dir, "").unwrap());
    let good = std::fs::read(&gen_file).unwrap();
    let refused = |dir: &Path| {
        let before = files(dir);
        assert!(open_flat(dir, "").is_none());
        assert_eq!(files(dir), before);
    };

    std::fs::remove_file(&gen_file).unwrap();
    refused(&dir);
    assert!(!gen_file.exists());
    std::fs::write(&gen_file, b"garbage").unwrap();
    refused(&dir);
    // Unreadable by the system, not proven corrupt: an error, not a fallback.
    std::fs::remove_file(&gen_file).unwrap();
    std::fs::create_dir(&gen_file).unwrap();
    assert!(open(&config(""), &dir).is_err());
    std::fs::remove_dir(&gen_file).unwrap();
    std::fs::write(&gen_file, good).unwrap();

    // A newer version.
    let world = WorldDir::open(&dir).unwrap();
    let level = std::fs::read(dir.join("level.dat")).unwrap();
    let mut root = Compound::new();
    let mut data = Compound::new();
    data.insert(
        "DataVersion",
        Tag::Int(blazerod_world::save::DATA_VERSION + 1),
    );
    data.insert("version", Tag::Int(19133));
    root.insert("Data", Tag::Compound(data));
    drop(world);
    write_gzip(&dir.join("level.dat"), &root);
    refused(&dir);

    // Damaged, without a backup.
    std::fs::write(dir.join("level.dat"), b"garbage").unwrap();
    let _ = std::fs::remove_file(dir.join("level.dat_old"));
    refused(&dir);
    std::fs::write(dir.join("level.dat"), level).unwrap();
    assert!(open_flat(&dir, "").is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Every file of the folder and its content, but `session.lock`.
fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.push((path.clone(), Vec::new()));
                folders.push(path);
            } else if !path.ends_with("session.lock") {
                found.push((path.clone(), std::fs::read(path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

/// STO-0139: the three refusals of `Main`, and nothing written in the refused world.
#[test]
fn an_unusable_world_is_refused_and_nothing_is_written() {
    let dir = test_dir("world-unusable");
    let level = |entries: &[(&str, Tag)]| {
        let mut data = Compound::new();
        for (key, tag) in entries {
            data.insert(*key, tag.clone());
        }
        let mut root = Compound::new();
        root.insert("Data", Tag::Compound(data));
        write_gzip(&dir.join("level.dat"), &root);
    };
    let mut series = Compound::new();
    series.insert("Series", Tag::String("other".into()));

    level(&[("version", Tag::Int(19132))]);
    let before = tree(&dir);
    assert!(open_flat_result(&dir).unwrap().is_none());
    assert_eq!(tree(&dir), before);

    level(&[
        ("version", Tag::Int(19133)),
        ("Version", Tag::Compound(series)),
    ]);
    let before = tree(&dir);
    assert!(open_flat_result(&dir).unwrap().is_none());
    assert_eq!(tree(&dir), before);

    level(&[("version", Tag::Int(19134))]);
    let before = tree(&dir);
    let error = open_flat_result(&dir).unwrap_err().to_string();
    assert!(error.ends_with("Unknown data version: 4abe"), "{error}");
    assert_eq!(tree(&dir), before);
    std::fs::remove_dir_all(dir).unwrap();
}

/// STO-0138: the server opens with `level.dat_old` when `level.dat` cannot be read, and
/// keeps the damaged file aside (`getUnfixedDataTagWithFallback`).
#[test]
fn a_world_opens_from_level_dat_old() {
    for damaged in [Some(&b"garbage"[..]), None] {
        let dir = test_dir("world-fallback");
        drop(open_flat(&dir, "").unwrap());
        drop(open_flat(&dir, "").unwrap());
        let main = dir.join("level.dat");
        match damaged {
            Some(content) => std::fs::write(&main, content).unwrap(),
            None => std::fs::remove_file(&main).unwrap(),
        }
        let world = open_flat(&dir, "").unwrap();
        assert!(world.level.initialized);
        assert_eq!(world.level.spawn.pos[1], -60);
        drop(world);
        let aside = std::fs::read_dir(&dir).unwrap().filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().starts_with("level.dat_corrupted_")
        });
        assert_eq!(aside.count(), usize::from(damaged.is_some()));
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_layer_height_java_cannot_convert_creates_nothing() {
    let dir = test_dir("world-number");
    let settings = r#"generator-settings={"layers"\:[{"block"\:"stone","height"\:1e10000}]}"#;
    assert!(open_flat(&dir, settings).is_none());
    assert!(files(&dir).is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Leaves a stored world without its `level.dat`, as a copy that lost it.
fn without_level(name: &str) -> (crate::scratch::Scratch, std::path::PathBuf) {
    let dir = test_dir(name);
    drop(open_flat(&dir, "level-seed=123456").unwrap());
    std::fs::remove_file(dir.join("level.dat")).unwrap();
    let _ = std::fs::remove_file(dir.join("level.dat_old"));
    let gen_file = dir.join(GEN_FILE);
    (dir, gen_file)
}

#[test]
fn settings_without_level_dat_are_reused() {
    let (dir, gen_file) = without_level("world-reuse");
    let before = std::fs::read(&gen_file).unwrap();
    // The defaults would make a normal world with a random seed.
    let world = open(&config(""), &dir).unwrap().unwrap();
    assert!(matches!(world.terrain, Terrain::Flat(_)));
    drop(world);
    assert_eq!(std::fs::read(&gen_file).unwrap(), before);
    assert!(dir.join("level.dat").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn corrupt_settings_without_level_dat_are_copied_before_being_replaced() {
    let (dir, gen_file) = without_level("world-aside");
    std::fs::write(&gen_file, b"garbage").unwrap();
    assert!(open_flat(&dir, "level-seed=1").is_some());
    assert_eq!(gen_settings(&dir).get("seed"), Some(&Tag::Long(1)));
    let copies: Vec<_> = std::fs::read_dir(gen_file.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().contains(".dat_corrupted_"))
        .collect();
    assert_eq!(copies.len(), 1);
    assert_eq!(std::fs::read(&copies[0]).unwrap(), b"garbage");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn corrupt_settings_that_cannot_be_replaced_are_not_copied() {
    let (dir, gen_file) = without_level("world-no-copy");
    std::fs::write(&gen_file, b"garbage").unwrap();
    let properties = r#"generator-settings={"layers"\:[{"block"\:"stone","height"\:1e10000}]}"#;
    assert!(open_flat(&dir, properties).is_none());
    assert_eq!(std::fs::read(&gen_file).unwrap(), b"garbage");
    let entries = std::fs::read_dir(gen_file.parent().unwrap()).unwrap();
    assert_eq!(entries.count(), 1);
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(windows)]
#[test]
fn a_copy_is_dropped_when_the_new_settings_cannot_be_written() {
    use std::os::windows::fs::OpenOptionsExt;

    let (dir, gen_file) = without_level("world-held");
    std::fs::write(&gen_file, b"garbage").unwrap();
    // `FILE_SHARE_READ` only: it can be read and copied, not replaced.
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&gen_file)
        .unwrap();
    assert!(open_flat_result(&dir).is_err());
    let entries = std::fs::read_dir(gen_file.parent().unwrap()).unwrap();
    assert_eq!(entries.count(), 1);
    drop(held);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn settings_that_are_not_proven_corrupt_are_never_replaced() {
    let (dir, gen_file) = without_level("world-keep");
    let good = std::fs::read(&gen_file).unwrap();
    let refused = |expected: &str| {
        let before = std::fs::read(&gen_file).ok();
        let error = open_flat_result(&dir).unwrap_err().to_string();
        assert!(error.contains("world_gen_settings.dat"), "{error}");
        assert!(error.contains(expected), "{error}");
        assert_eq!(std::fs::read(&gen_file).ok(), before);
        assert!(!dir.join("level.dat").exists());
    };

    // Readable, without the seed.
    let mut data = gen_settings(&dir);
    let mut partial = Compound::new();
    partial.insert("dimensions", data.get("dimensions").unwrap().clone());
    data = partial;
    save_settings(&dir, data);
    refused("cannot be used");

    let mut root = Compound::new();
    root.insert("DataVersion", Tag::Int(9999));
    write_gzip(&gen_file, &root);
    refused("newer");

    // The system refuses to read it.
    std::fs::remove_file(&gen_file).unwrap();
    std::fs::create_dir(&gen_file).unwrap();
    refused("I/O error");
    std::fs::remove_dir(&gen_file).unwrap();
    std::fs::write(&gen_file, good).unwrap();
    assert!(open_flat_result(&dir).unwrap().is_some());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn settings_are_written_before_level_dat() {
    let dir = test_dir("world-order");
    // Nothing can be written under `data`, although nothing is there to read.
    #[cfg(unix)]
    std::os::unix::fs::symlink("nowhere/at-all", dir.join("data")).unwrap();
    #[cfg(not(unix))]
    std::fs::write(dir.join("data"), b"").unwrap();
    let error = open_flat_result(&dir).unwrap_err().to_string();
    assert!(error.contains("world_gen_settings.dat"), "{error}");
    assert!(!dir.join("level.dat").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stored_settings_must_be_complete_and_fit() {
    let dir = test_dir("world-stored");
    drop(open_flat(&dir, "").unwrap());
    let data = gen_settings(&dir);
    assert!(stored_terrain(&Tag::Compound(data.clone())).is_some());
    let without_seed = {
        let mut copy = Compound::new();
        copy.insert("dimensions", data.get("dimensions").unwrap().clone());
        Tag::Compound(copy)
    };
    assert_eq!(stored_terrain(&without_seed), None);
    let tall = r#"generator-settings={"layers"\:[{"block"\:"stone","height"\:4064},{"block"\:"dirt","height"\:1}]}"#;
    std::fs::remove_dir_all(&dir).unwrap();
    // Vanilla creates such a world, then cannot read it back.
    assert!(open_flat(&dir, tall).is_some());
    assert!(open_flat(&dir, "").is_none());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn layer_sum_wraps_as_java_does() {
    let layer = Layer {
        height: 4064,
        block: Block::STONE,
    };
    assert_eq!(total_height(&[layer; 2]), 8128);
    assert_eq!(total_height(&vec![layer; 529_000]), -2_145_111_296);
}

#[test]
fn game_mode_difficulty_and_packs_reach_level_dat() {
    use blazerod_world::save::{Difficulty, GameType};

    for (mode, game_type, name, difficulty) in [
        (
            "survival",
            GameType::Survival,
            "peaceful",
            Difficulty::Peaceful,
        ),
        ("creative", GameType::Creative, "easy", Difficulty::Easy),
        (
            "adventure",
            GameType::Adventure,
            "normal",
            Difficulty::Normal,
        ),
        ("spectator", GameType::Spectator, "hard", Difficulty::Hard),
    ] {
        let dir = test_dir("world-level");
        let settings = format!("gamemode={mode}\ndifficulty={name}");
        // A new world, then one created with other settings.
        for before in [
            None,
            Some("gamemode=creative\ndifficulty=hard\nhardcore=false"),
        ] {
            let _ = std::fs::remove_dir_all(&dir);
            if let Some(before) = before {
                drop(open_flat(&dir, before).unwrap());
            }
            drop(open_flat(&dir, &settings).unwrap());
            let level = WorldDir::open(&dir)
                .unwrap()
                .load_level()
                .unwrap()
                .unwrap()
                .value;
            assert_eq!((level.game_type, level.difficulty), (game_type, difficulty));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn a_hardcore_world_stays_hard() {
    use blazerod_world::save::Difficulty;

    let dir = test_dir("world-hardcore");
    drop(open_flat(&dir, "hardcore=true\ndifficulty=peaceful").unwrap());
    let world = open_flat(&dir, "difficulty=easy").unwrap();
    assert_eq!(world.level.difficulty, Difficulty::Hard);
    std::fs::remove_dir_all(dir).unwrap();
}

/// `createLevels`: the spawn of a world is found once.
#[test]
fn the_spawn_of_a_world_is_not_searched_again() {
    let dir = test_dir("world-spawn-kept");
    drop(open_flat(&dir, "").unwrap());
    let world = WorldDir::open(&dir).unwrap();
    let mut level = world.load_level().unwrap().unwrap().value;
    level.spawn.pos = [100, 7, -100];
    world.save_level(&level).unwrap();
    drop(world);
    assert_eq!(open_flat(&dir, "").unwrap().level.spawn.pos, [100, 7, -100]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_flat_world_with_stored_chunks_opens_and_keeps_them() {
    let dir = test_dir("world-chunks");
    let region = dir.join("dimensions/minecraft/overworld/region");
    std::fs::create_dir_all(&region).unwrap();
    // A file cut short: its chunk (0, 0), asked for the spawn, is taken as absent.
    let damaged = [0, 0, 9, 1];
    std::fs::write(region.join("r.0.0.mca"), damaged).unwrap();
    // Without `level.dat`, a new world is made over the chunks, as in vanilla.
    let world = open_flat(&dir, "").unwrap();
    assert!(matches!(world.terrain, Terrain::Flat(_)));
    assert!(world.level.initialized);
    drop(world);
    assert!(open_flat(&dir, "").is_some());
    assert_eq!(std::fs::read(region.join("r.0.0.mca")).unwrap(), damaged);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stored_options_follow_the_properties() {
    let dir = test_dir("world-options");
    let settings = r#"generator-settings={"layers"\:[],"lakes"\:true,"features"\:true}"#;
    drop(open_flat(&dir, settings).unwrap());
    let overworld = |dir: &Path| {
        let data = gen_settings(dir);
        let mut tag = data.get("dimensions").unwrap().clone();
        for key in ["minecraft:overworld", "generator"] {
            let Tag::Compound(compound) = tag else {
                panic!("{tag:?}");
            };
            tag = compound.get(key).unwrap().clone();
        }
        match tag {
            Tag::Compound(generator) => generator,
            other => panic!("{other:?}"),
        }
    };
    let Some(Tag::Compound(flat)) = overworld(&dir).get("settings").cloned() else {
        panic!("not flat");
    };
    assert_eq!(flat.get("lakes"), Some(&Tag::Byte(1)));
    assert_eq!(flat.get("features"), Some(&Tag::Byte(1)));
    std::fs::remove_dir_all(&dir).unwrap();

    // `LEGACY_PRESET_NAMES` is never reached: `largebiomes` is a normal world.
    std::fs::create_dir_all(&dir).unwrap();
    drop(open(&config("level-type=largebiomes"), &dir).unwrap());
    let noise = overworld(&dir);
    assert_eq!(
        noise.get("settings"),
        Some(&Tag::String("minecraft:overworld".into()))
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn level_dat_lists_the_packs_as_vanilla_does() {
    let dir = test_dir("world-packs");
    drop(open_flat(&dir, "").unwrap());
    let mut bytes = Vec::new();
    let file = std::fs::File::open(dir.join("level.dat")).unwrap();
    std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(file), &mut bytes).unwrap();
    let (root, _) = blazerod_nbt::read_named(&bytes, u64::MAX).unwrap();
    let Some(Tag::Compound(data)) = root.get("Data") else {
        panic!("no data");
    };
    let list = |names: &[&str]| Tag::List(names.iter().map(|&n| Tag::String(n.into())).collect());
    let mut packs = Compound::new();
    packs.insert("Enabled", list(&["vanilla"]));
    let disabled = [
        "minecart_improvements",
        "redstone_experiments",
        "trade_rebalance",
    ];
    packs.insert("Disabled", list(&disabled));
    assert_eq!(data.get("DataPacks"), Some(&Tag::Compound(packs)));
    std::fs::remove_dir_all(dir).unwrap();
}

fn open_flat_result(dir: &Path) -> Result<Option<World>, Box<dyn Error>> {
    open(&config("level-type=flat"), dir)
}

fn save_settings(dir: &Path, data: Compound) {
    let world = WorldDir::open(dir).unwrap();
    world
        .save_saved_data(None, GEN_SETTINGS, Tag::Compound(data))
        .unwrap();
}

fn write_gzip(path: &Path, root: &Compound) {
    use std::io::Write;
    let mut nbt = Vec::new();
    blazerod_nbt::write_named(root, &mut nbt);
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
    encoder.write_all(&nbt).unwrap();
    encoder.finish().unwrap();
}

/// Off by default, the setting opens a world of type normal to players; a datapack in the
/// world, which would not be read, refuses it.
#[test]
fn noise_terrain_needs_its_setting_and_a_world_without_datapack() {
    let dir = crate::test_dir("world-noise");
    let off = open(&config("level-seed=1"), &dir).unwrap().unwrap();
    assert!(off.noise.is_none());
    drop(off);
    let on = config("experimental-noise-terrain=true");
    let world = open(&on, &dir).unwrap().unwrap();
    assert!(world.noise.is_some());
    // With it the generator of the Nether, of that dimension's shape.
    let nether = world.nether.as_ref().map(|nether| nether.shape());
    assert_eq!(nether, Some(Shape::NETHER));
    // The world, not initialized yet, gets its spawn: on the ground of seed 1, whose search
    // starts at the chunk vanilla gives ([163, 170] in blocks).
    assert!(world.level.initialized);
    let [x, y, z] = world.level.spawn.pos;
    assert!((x >> 4, z >> 4) == (10, 10) && y > 40, "{x} {y} {z}");
    drop(world);
    std::fs::create_dir(dir.join("datapacks").join("mine")).unwrap();
    let error = open(&on, &dir).err().unwrap().to_string();
    assert!(
        error.contains("the datapacks of a world are not read"),
        "{error}"
    );
    let _ = std::fs::remove_dir_all(dir);
}
