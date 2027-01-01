use std::{
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use sha1::{Digest, Sha1};

use extract::{EXTRACTED, REPORTS};

mod book;
mod brewing;
mod codegen;
mod cooking;
mod extract;
#[cfg(test)]
mod modules;
mod notices;
mod recipes;
mod unlocks;

type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("vanilla") => vanilla(),
        Some("notices") => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
            fs::write(root.join(notices::FILE), notices::render(&root)?)?;
            Ok(())
        }
        Some("compare" | "load" | "world") => bot(&args),
        _ => Err(
            "usage: cargo xtask vanilla | notices | compare <scenario|all> | load [bots] [seconds] | world"
                .into(),
        ),
    }
}

/// Builds the server and the bot, then launches the latter. Vanilla is only played if the user has
/// accepted the EULA in `.ref/vanilla`, where nothing else is read or written.
fn bot(args: &[String]) -> Result {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let reference = main_worktree(&root)?.join(".ref");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    run(Command::new(cargo).current_dir(&root).args([
        "build",
        "--release",
        "-p",
        "blazerod",
        "-p",
        "blazerod-bot",
    ]))?;
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from);
    let binary = |name: &str| {
        target
            .join("release")
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
    };
    let mut command = Command::new(binary("blazerod-bot"));
    command.args(args).arg("--server").arg(binary("blazerod"));
    if args[0] == "compare" || args[0] == "world" {
        let vanilla = reference.join("vanilla");
        fs::create_dir_all(&vanilla)?;
        let out = if args[0] == "world" {
            "world"
        } else {
            "traces"
        };
        command.arg("--out").arg(target.join(out));
        command.arg("--vanilla").arg(vanilla);
        command.arg("--jar").arg(reference.join("server.jar"));
    }
    run(&mut command)
}

/// Prepares `.ref/` (shared between worktrees) then `data/generated/` (specific to each).
fn vanilla() -> Result {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let reference = main_worktree(&root)?.join(".ref");
    let extracted = reference.join("extracted");
    let sources = concat!(
        include_str!("extract.rs"),
        include_str!("../java/Extract.java")
    );
    let stamp = sha1_hex(format!("{sources}{}", java_identity("java")?).as_bytes());

    fs::create_dir_all(&reference)?;
    let lock = fs::File::create(reference.join("lock"))?;
    lock.lock()?;
    let data: Vec<&str> = REPORTS.iter().chain(&EXTRACTED).copied().collect();
    refresh(&extracted, &stamp, &data, || {
        extract::extract(&reference, &extracted)
    })?;
    let generated = root.join("data/generated");
    let generator = sha1_hex(format!("{stamp}{}", include_str!("codegen.rs")).as_bytes());
    let generator = sha1_hex(format!("{generator}{}", include_str!("recipes.rs")).as_bytes());
    let generator = sha1_hex(format!("{generator}{}", include_str!("cooking.rs")).as_bytes());
    let generator = sha1_hex(format!("{generator}{}", include_str!("brewing.rs")).as_bytes());
    let generator = sha1_hex(format!("{generator}{}", include_str!("book.rs")).as_bytes());
    let generator = sha1_hex(format!("{generator}{}", include_str!("unlocks.rs")).as_bytes());
    let output = codegen::FILES.map(|file| format!("{}/{file}", codegen::OUTPUT));
    let expected: Vec<&str> = data
        .iter()
        .copied()
        .chain(output.iter().map(String::as_str))
        .collect();
    refresh(&generated, &generator, &expected, || {
        copy_files(&extracted, &generated, &data)?;
        codegen::generate(&generated)
    })
}

/// The version of the installed Java and the hash of its `tzdata`, which a distribution can change
/// on its own: the extracted time zone names depend on it. Without Java freshness cannot be
/// checked, so the command fails even if everything is already extracted.
fn java_identity(java: &str) -> Result<String> {
    let output = Command::new(java)
        .args(["-XshowSettings:properties", "-version"])
        .output()
        .map_err(|e| format!("Java 25 required, `{java}` does not run: {e}"))?;
    let settings = String::from_utf8_lossy(&output.stderr);
    let property = |name: &str| {
        settings
            .lines()
            .find_map(|line| line.trim().strip_prefix(name)?.strip_prefix(" = "))
            .ok_or_else(|| format!("`{java}` does not give {name}: {settings}"))
    };
    let tzdata = Path::new(property("java.home")?).join("lib/tzdb.dat");
    let tzdata = fs::read(&tzdata).map_err(|e| format!("{}: {e}", tzdata.display()))?;
    let version = property("java.runtime.version")?;
    Ok(format!("{version} {}", sha1_hex(&tzdata)))
}

/// Fills `dir` if it is not up to date. The marker file is removed before and written after: a
/// failure or an interruption forces a full redo.
fn refresh(dir: &Path, stamp: &str, files: &[&str], fill: impl FnOnce() -> Result) -> Result {
    if is_current(dir, stamp, files) {
        return Ok(());
    }
    fs::create_dir_all(dir)?;
    remove_if_exists(&dir.join("stamp"), fs::remove_file)?;
    fill()?;
    fs::write(dir.join("stamp"), stamp)?;
    Ok(())
}

fn remove_if_exists(path: &Path, remove: fn(PathBuf) -> io::Result<()>) -> io::Result<()> {
    match remove(path.to_path_buf()) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn copy_files(from: &Path, to: &Path, names: &[&str]) -> Result {
    for name in names {
        let source = from.join(name);
        fs::copy(&source, to.join(name)).map_err(|e| format!("{}: {e}", source.display()))?;
    }
    Ok(())
}

fn is_current(dir: &Path, stamp: &str, files: &[&str]) -> bool {
    fs::read_to_string(dir.join("stamp")).is_ok_and(|s| s == stamp)
        && files.iter().all(|file| dir.join(file).is_file())
}

fn main_worktree(root: &Path) -> Result<PathBuf> {
    let output = Command::new("git")
        .current_dir(root)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .output()?;
    let git_dir = PathBuf::from(String::from_utf8(output.stdout)?.trim());
    Ok(git_dir
        .parent()
        .ok_or("git repository not found")?
        .to_path_buf())
}

fn sha1_hex(data: &[u8]) -> String {
    Sha1::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn run(command: &mut Command) -> Result {
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} failed: {status}", command.get_program().display()).into())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn load(name: &str) -> Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../data/generated")
            .join(name);
        let text = fs::read_to_string(&path).expect("run `cargo xtask vanilla`");
        serde_json::from_str(&text).unwrap()
    }

    #[test]
    fn sha1_matches_known_vector() {
        assert_eq!(sha1_hex(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
    }

    #[test]
    fn java_is_identified_and_required() {
        let identity = java_identity("java").unwrap();
        assert_eq!(identity, java_identity("java").unwrap());
        let (version, tzdata) = identity.split_once(' ').unwrap();
        assert!(
            version.starts_with("25") && tzdata.len() == 40,
            "{identity}"
        );
        let error = java_identity("no-such-java").unwrap_err().to_string();
        assert!(error.contains("Java 25 required"), "{error}");
    }

    #[test]
    fn refresh_runs_again_after_a_failure_or_a_missing_file() {
        let dir = std::env::temp_dir().join(format!("blazerod-refresh-{}", std::process::id()));
        let file = dir.join("output/data.rs");
        let files = ["output/data.rs"];
        let fill = || -> Result {
            fs::create_dir_all(dir.join("output"))?;
            Ok(fs::write(&file, "")?)
        };
        let skipped = || -> Result { Err("already up to date".into()) };
        refresh(&dir, "a", &files, fill).unwrap();
        refresh(&dir, "a", &files, skipped).unwrap();

        fs::remove_file(&file).unwrap();
        refresh(&dir, "a", &files, fill).unwrap();
        assert!(file.is_file());
        fs::remove_dir_all(dir.join("output")).unwrap();
        refresh(&dir, "a", &files, fill).unwrap();
        assert!(file.is_file());

        assert!(refresh(&dir, "b", &files, || Err("interrupted".into())).is_err());
        assert!(!is_current(&dir, "a", &files) && !is_current(&dir, "b", &files));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn block_states_match_official_report() {
        let report = load("blocks.json");
        let ours = load("block_properties.json");
        let ids = |block: &Value| -> Vec<u64> {
            let states = block["states"].as_array().unwrap();
            states.iter().map(|s| s["id"].as_u64().unwrap()).collect()
        };
        let report = report.as_object().unwrap();
        assert_eq!(report.len(), ours["blocks"].as_object().unwrap().len());
        for (name, block) in report {
            assert_eq!(ids(block), ids(&ours["blocks"][name]), "{name}");
        }
    }

    #[test]
    fn block_properties_match_vanilla_source() {
        let data = load("block_properties.json");
        let state = |name: &str| &data["blocks"][name]["states"][0];
        let shape = |name: &str, kind: &str| {
            let index = state(name)[kind].as_u64().unwrap() as usize;
            data["shapes"][index].clone()
        };
        assert_eq!(state("minecraft:stone")["destroy_speed"], 1.5);
        assert_eq!(state("minecraft:stone")["suffocating"], true);
        assert_eq!(state("minecraft:glass")["suffocating"], false);
        assert_eq!(state("minecraft:glowstone")["light_emission"], 15);
        let full = json!([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        assert_eq!(shape("minecraft:stone", "collision"), full);
        // FlowerBlock.SHAPE = Block.column(6, 0, 10), without the offset.
        assert_eq!(state("minecraft:poppy")["outline_offset"], true);
        let flower = json!([0.3125, 0.0, 0.3125, 0.6875, 0.625, 0.6875]);
        assert_eq!(shape("minecraft:poppy", "outline"), flower);
    }

    #[test]
    fn entities_and_items_cover_registries() {
        let registries = load("registries.json");
        for (file, registry) in [
            ("entity_properties.json", "minecraft:entity_type"),
            ("items.json", "minecraft:item"),
        ] {
            let data = load(file);
            let entries = registries[registry]["entries"].as_object().unwrap();
            assert_eq!(data.as_object().unwrap().len(), entries.len());
            assert!(entries.keys().all(|key| data.get(key).is_some()));
        }
        let pearl = &load("items.json")["minecraft:ender_pearl"];
        assert_eq!(pearl["minecraft:max_stack_size"], 16);
    }
}
