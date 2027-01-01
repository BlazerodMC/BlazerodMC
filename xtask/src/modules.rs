//! A file which no `mod` declares is not compiled, and its tests never run: none may be.

use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// The files which may declare what is beside them.
const PARENTS: [&str; 4] = ["mod.rs", "lib.rs", "main.rs", "end_to_end.rs"];

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

/// Whether `text` has the line `mod name;`, with or without a visibility.
fn declares(text: &str, name: &str) -> bool {
    let declaration = format!("{name};");
    text.lines().any(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words.windows(2).any(|pair| pair == ["mod", &declaration])
    })
}

/// `path` with its `..` taken out.
fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                plain.pop();
            }
            other => plain.push(other),
        }
    }
    plain
}

/// The files which a `#[path]` names.
fn named(files: &[PathBuf]) -> HashSet<PathBuf> {
    let mut named = HashSet::new();
    for file in files {
        let text = fs::read_to_string(file).unwrap_or_default();
        for rest in text.split("#[path = \"").skip(1) {
            if let (Some((path, _)), Some(dir)) = (rest.split_once('"'), file.parent()) {
                named.insert(plain(&dir.join(path)));
            }
        }
    }
    named
}

/// Whether `file` is where a crate starts: nothing declares it.
fn root(file: &Path) -> bool {
    let dir = file.parent().and_then(Path::file_name);
    let name = file.file_name().and_then(|name| name.to_str());
    let is_in = |wanted: &str| dir.is_some_and(|dir| dir == wanted);
    is_in("tests")
        && file
            .ancestors()
            .nth(2)
            .is_some_and(|c| c.join("Cargo.toml").exists())
        || is_in("bin")
        || is_in("src") && matches!(name, Some("lib.rs" | "main.rs"))
}

/// Those of `files` which nothing declares.
fn orphans(files: &[PathBuf]) -> Vec<&PathBuf> {
    let named = named(files);
    let declared = |file: &PathBuf| {
        // A `mod.rs` is the module of its directory, which is declared one further up.
        let module = match file.file_name().is_some_and(|name| name == "mod.rs") {
            true => file.parent().unwrap_or(file),
            false => file,
        };
        let name = module.file_stem().and_then(|name| name.to_str());
        let (Some(name), Some(dir)) = (name, module.parent()) else {
            return false;
        };
        let beside = PARENTS.iter().map(|parent| dir.join(parent));
        beside
            .chain([dir.with_extension("rs")])
            .filter(|parent| parent != file)
            .any(|parent| fs::read_to_string(parent).is_ok_and(|text| declares(&text, name)))
    };
    files
        .iter()
        .filter(|file| !root(file) && !named.contains(*file) && !declared(file))
        .collect()
}

#[test]
fn every_source_file_is_declared_by_a_module() {
    let crates = plain(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates"));
    let mut files = Vec::new();
    for member in fs::read_dir(&crates).unwrap().flatten() {
        sources(&member.path().join("src"), &mut files);
    }
    sources(&crates.join("blazerod/tests"), &mut files);
    assert!(files.len() > 500, "{}", files.len());
    let orphans = orphans(&files);
    assert!(orphans.is_empty(), "no `mod` declares {orphans:?}");
}

#[test]
fn a_declaration_is_a_line_which_names_the_module() {
    for line in [
        "mod tests;",
        "pub mod tests;",
        "    pub(in crate::game) mod tests;",
        "#[cfg(test)] mod tests;",
    ] {
        assert!(declares(line, "tests"), "{line}");
    }
    for line in [
        "// mod tests",
        "mod strider_tests;",
        "use tests;",
        "mod tests {",
    ] {
        assert!(!declares(line, "tests"), "{line}");
    }
}
