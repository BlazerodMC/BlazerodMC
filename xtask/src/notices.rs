//! `cargo xtask notices`: the licence files of the packages the server is built from, which go
//! with a binary, and those of what its code takes from projects which are no such packages. The
//! files of the packages are those of the local cargo registry, the others are in
//! `xtask/licenses`.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt::Write as _,
    fs,
    path::Path,
    process::Command,
};

use serde_json::Value;

use crate::Result;

pub const FILE: &str = "THIRD-PARTY.md";

/// The systems the server is built for.
const TARGETS: [&str; 2] = ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"];

/// What a licence, copyright or notice file is named.
const NAMES: [&str; 6] = [
    "LICENSE",
    "LICENCE",
    "COPYING",
    "COPYRIGHT",
    "NOTICE",
    "UNLICENSE",
];

const HEAD: &str = "\
# Third-party notices

The notices owed besides BlazerodMC's own licence, which is in [`LICENSE`](LICENSE): first for what
its code takes from other projects, then the licence files of the packages which the `blazerod`
server is built from on Windows and Linux, development dependencies left out.

The server also holds the Rust standard library (MIT or Apache-2.0). Its notices, and those of
what it holds, are in `share/doc/rust/COPYRIGHT-library.html` of the toolchain which builds it.

This file is written by `cargo xtask notices`: do not edit it.
";

/// What is no package of Cargo and owes a notice: its name, what of it is where in our code, where
/// the text comes from, and the text. Kept by hand.
const CREDITS: [[&str; 4]; 3] = [
    [
        "Brigadier",
        "`crates/blazerod-game/src/command.rs` and `command/`: the types, errors and behaviour of \
         Brigadier 1.3.11, written again in Rust.",
        "the `LICENSE` file of <https://github.com/Mojang/brigadier>",
        include_str!("../licenses/brigadier.txt"),
    ],
    [
        "DataFixerUpper",
        "`value.rs`, `strict.rs` and `stack_nbt.rs` of `crates/blazerod-protocol/src/play/item/`: \
         the partial results and the wording of the errors of DataFixerUpper, written again in Rust.",
        "the `LICENSE` file of <https://github.com/Mojang/DataFixerUpper>",
        include_str!("../licenses/datafixerupper.txt"),
    ],
    [
        "Unicode data",
        "Data of the Unicode Character Database typed into the code: names of control characters \
         and ranges of blocks in `crates/blazerod-nbt/src/snbt/names.rs`, the zeros of the decimal \
         digits in `crates/blazerod-text/src/java.rs`.",
        "the `LICENSE-UNICODE` file of the package `unicode-ident`",
        include_str!("../licenses/unicode.txt"),
    ],
];

/// Name and version of a package.
type Id = (String, String);

struct Package {
    license: String,
    /// Path in the package and content, by path.
    files: Vec<(String, String)>,
}

fn text(value: &Value) -> Result<&str> {
    Ok(value.as_str().ok_or("string expected")?)
}

fn list(value: &Value) -> Result<&Vec<Value>> {
    Ok(value.as_array().ok_or("array expected")?)
}

/// What Cargo prints for `args`, run at `root`.
fn cargo(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo).current_dir(root).args(args).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    Ok(output.stdout)
}

/// Adds the packages which `blazerod` depends on, directly or not, when built for `target`.
fn built_for(root: &Path, target: &str, found: &mut BTreeMap<Id, Package>) -> Result {
    // Only `cargo tree` leaves out what development dependencies alone turn on.
    let tree = cargo(
        root,
        &[
            "tree",
            "--locked",
            "--package",
            "blazerod",
            "--edges",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{p}",
            "--target",
            target,
        ],
    )?;
    // A line: the name, `v` and the version, then what else there is to say.
    let tree = String::from_utf8(tree)?;
    let built: HashSet<(&str, &str)> = tree
        .lines()
        .filter_map(|line| {
            let mut words = line.split(' ');
            Some((words.next()?, words.next()?.strip_prefix('v')?))
        })
        .collect();
    let metadata = cargo(
        root,
        &[
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--filter-platform",
            target,
        ],
    )?;
    let metadata: Value = serde_json::from_slice(&metadata)?;
    for package in list(&metadata["packages"])? {
        let name = text(&package["name"])?;
        let version = text(&package["version"])?;
        // Ours have no source.
        if package["source"].is_null() || !built.contains(&(name, version)) {
            continue;
        }
        let manifest = Path::new(text(&package["manifest_path"])?);
        let folder = manifest.parent().ok_or("manifest without folder")?;
        let mut files = Vec::new();
        licence_files(folder, "", &mut files)?;
        if files.is_empty() {
            return Err(format!("{name} {version}: no licence file").into());
        }
        files.sort();
        let license = text(&package["license"])?.to_owned();
        let id = (name.to_owned(), version.to_owned());
        found.insert(id, Package { license, files });
    }
    Ok(())
}

fn licence_files(folder: &Path, under: &str, found: &mut Vec<(String, String)>) -> Result {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = format!("{under}{name}");
        if entry.file_type()?.is_dir() {
            licence_files(&entry.path(), &format!("{path}/"), found)?;
            continue;
        }
        let upper = name.to_ascii_uppercase();
        if NAMES.iter().any(|start| upper.starts_with(start)) && !upper.ends_with(".RS") {
            let content = String::from_utf8_lossy(&fs::read(entry.path())?).replace('\r', "");
            found.push((path, content.trim_end().to_owned()));
        }
    }
    Ok(())
}

/// The content of [`FILE`] for the workspace at `root`.
pub fn render(root: &Path) -> Result<String> {
    let mut packages = BTreeMap::new();
    for target in TARGETS {
        built_for(root, target, &mut packages)?;
    }
    let mut out = format!("{HEAD}\n## Code and data taken from other projects\n");
    for [name, what, source, licence] in CREDITS {
        let licence = licence.replace('\r', "");
        let licence = licence.trim_end();
        write!(
            out,
            "\n### {name}\n\n{what}\n\nLicence, the text of {source}:\n\n````text\n{licence}\n````\n"
        )?;
    }
    out.push_str("\n## Packages\n\n| Package | Version | Licence |\n|---|---|---|\n");
    // Texts which differ by their spacing alone are written once.
    let mut texts: Vec<(&str, Vec<String>)> = Vec::new();
    let mut places = HashMap::new();
    for ((name, version), package) in &packages {
        writeln!(out, "| {name} | {version} | {} |", package.license)?;
        for (path, content) in &package.files {
            let words: Vec<&str> = content.split_whitespace().collect();
            let at = *places.entry(words.join(" ")).or_insert_with(|| {
                texts.push((content, Vec::new()));
                texts.len() - 1
            });
            texts[at].1.push(format!("{name} {version} (`{path}`)"));
        }
    }
    out.push_str("\n## Texts\n");
    for (number, (content, owners)) in (1..).zip(&texts) {
        let owners = owners.join(", ");
        // Four backticks: some texts hold three.
        write!(
            out,
            "\n### {number}\n\n{owners}\n\n````text\n{content}\n````\n"
        )?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_third_party_notices_are_up_to_date() -> Result {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let kept = fs::read_to_string(root.join(FILE))?.replace('\r', "");
        let now = render(&root)?;
        let first = kept.lines().zip(now.lines()).position(|(a, b)| a != b);
        assert!(
            kept == now,
            "{FILE} differs from `Cargo.lock` (first line: {first:?}): run `cargo xtask notices`"
        );
        Ok(())
    }
}
