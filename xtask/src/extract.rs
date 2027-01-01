//! Extraction to `.ref/extracted`, shared between worktrees. This file and `Extract.java` form its
//! freshness key: put only what affects the extracted data in them.

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use crate::{Result, copy_files, remove_if_exists, run, sha1_hex};

const VERSION: &str = "26.4.1";
const SERVER_URL: &str =
    "https://piston-data.mojang.com/v1/objects/20079a472e74225dc17f924ae69eb7710b372f58/server.jar";
const SERVER_SHA1: &str = "20079a472e74225dc17f924ae69eb7710b372f58";
pub const REPORTS: [&str; 3] = ["blocks.json", "packets.json", "registries.json"];
const DATAPACK: &str = "datapack_entries.json";
pub const EXTRACTED: [&str; 12] = [
    "block_properties.json",
    DATAPACK,
    "effects.json",
    "en_us.json",
    "entity_properties.json",
    "items.json",
    "points_of_interest.json",
    "potions.json",
    "remainders.json",
    "structure_templates.json",
    "synced.json",
    "zones.json",
];

/// Downloads the vanilla server then fills `extracted`.
pub fn extract(reference: &Path, extracted: &Path) -> Result {
    download(reference)?;
    generate_reports(reference)?;
    run_extractor(reference, extracted)?;
    datapack_entries(&reference.join("generated"), extracted)?;
    copy_files(&reference.join("generated/reports"), extracted, &REPORTS)
}

/// What `synced.json` does not provide: structure sets, world presets, recipes, loot tables,
/// predicates and what terrain generation needs, verbatim.
fn datapack_entries(generated: &Path, extracted: &Path) -> Result {
    let data = generated.join("data/minecraft");
    // A subfolder is part of the name: `minecraft:nether/temperature`.
    let names = |dir: &str| -> Result<Vec<(String, PathBuf)>> {
        let root = data.join(dir);
        let mut directories = vec![root.clone()];
        let mut found = Vec::new();
        while let Some(directory) = directories.pop() {
            for entry in fs::read_dir(directory)? {
                let path = entry?.path();
                if path.is_dir() {
                    directories.push(path);
                    continue;
                }
                let stem = path.strip_prefix(&root)?.with_extension("");
                let stem = stem.to_str().ok_or("unreadable file name")?;
                found.push((format!("minecraft:{}", stem.replace('\\', "/")), path));
            }
        }
        found.sort();
        Ok(found)
    };
    let mut registries = serde_json::Map::new();
    let verbatim = [
        "worldgen/world_preset",
        "worldgen/noise",
        "worldgen/density_function",
        "worldgen/noise_settings",
        "worldgen/material_rule",
        "worldgen/material_condition",
        "worldgen/biome",
        "worldgen/carver",
        "worldgen/feature",
        "worldgen/placed_feature",
        "worldgen/processor_list",
        "worldgen/block_state_provider",
        "worldgen/structure",
        "worldgen/structure_set",
        "worldgen/template_pool",
        "tags/worldgen/structure",
        "worldgen/multi_noise_biome_source_parameter_list",
        "recipe",
        "advancement/recipes",
        "advancement/story",
        "advancement/nether",
        "advancement/end",
        "advancement/adventure",
        "advancement/husbandry",
        "loot_table",
        "predicate",
        "trial_spawner",
        "context_int_provider",
        "context_float_provider",
        "block_transformer",
        "villager_trade",
        "trade_set",
        "tags/villager_trade",
    ];
    for registry in verbatim {
        let mut entries = serde_json::Map::new();
        for (name, path) in names(registry)? {
            entries.insert(name, fs::read_to_string(path)?.into());
        }
        registries.insert(registry.to_owned(), entries.into());
    }
    // The parameter lists of the biome presets are code in vanilla: its data generator
    // reports them.
    let mut presets = serde_json::Map::new();
    for name in ["overworld", "nether"] {
        let report = generated.join(format!("reports/biome_parameters/minecraft/{name}.json"));
        presets.insert(
            format!("minecraft:{name}"),
            fs::read_to_string(report)?.into(),
        );
    }
    registries.insert("biome_parameters".to_owned(), presets.into());
    let json = serde_json::to_vec(&serde_json::Value::Object(registries))?;
    fs::write(extracted.join(DATAPACK), json)?;
    Ok(())
}

fn download(reference: &Path) -> Result {
    let jar = reference.join("server.jar");
    if !jar.exists() {
        let partial = reference.join("server.jar.part");
        run(Command::new("curl")
            .args(["-sSf", "-o"])
            .arg(&partial)
            .arg(SERVER_URL))?;
        fs::rename(&partial, &jar)?;
    }
    if sha1_hex(&fs::read(&jar)?) != SERVER_SHA1 {
        return Err(format!("wrong SHA-1, delete {}", jar.display()).into());
    }
    Ok(())
}

/// The generator does not rewrite files that its cache says are up to date: without a cache, it
/// rewrites everything.
fn generate_reports(reference: &Path) -> Result {
    remove_if_exists(&reference.join("generated/.cache"), fs::remove_dir_all)?;
    run(Command::new("java").current_dir(reference).args([
        "-DbundlerMainClass=net.minecraft.data.Main",
        "-jar",
        "server.jar",
        "--reports",
        "--server",
        "--output",
        "generated",
    ]))
}

/// Runs our Java extractor with the classes unpacked by the report generator.
fn run_extractor(reference: &Path, extracted: &Path) -> Result {
    let mut classpath = vec![reference.join(format!("versions/{VERSION}/server-{VERSION}.jar"))];
    collect_jars(&reference.join("libraries"), &mut classpath)?;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("java/Extract.java");
    run(Command::new("java")
        .current_dir(reference)
        .arg("-cp")
        .arg(std::env::join_paths(classpath)?)
        .arg(source)
        .arg(extracted)
        .arg(reference.join("generated/reports/minecraft/components/item")))
}

fn collect_jars(dir: &Path, jars: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_jars(&path, jars)?;
        } else if path.extension().is_some_and(|e| e == "jar") {
            jars.push(path);
        }
    }
    Ok(())
}
