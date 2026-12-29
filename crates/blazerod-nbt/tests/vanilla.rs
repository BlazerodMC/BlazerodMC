use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use blazerod_nbt::{UNCOMPRESSED_QUOTA, read_named, write_named};

#[test]
#[ignore = "reads .ref/ (Mojang files, not committed): run `cargo xtask vanilla` then `--ignored`"]
fn vanilla_structures_round_trip() {
    // `.ref/` only exists in the main repository, where the common git directory lives.
    let git = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("git not found");
    let common = PathBuf::from(String::from_utf8(git.stdout).unwrap().trim());
    let jar = common.join("../.ref/versions/26.4.1/server-26.4.1.jar");
    // Its data, taken out with the JDK which `cargo xtask vanilla` needs.
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("vanilla-jar");
    if out.exists() {
        fs::remove_dir_all(&out).expect("the last extraction");
    }
    fs::create_dir_all(&out).expect("a folder to extract into");
    let status = Command::new("jar")
        .current_dir(&out)
        .arg("xf")
        .arg(&jar)
        .arg("data")
        .status()
        .expect("`jar` of the JDK not found");
    assert!(status.success(), "`jar xf {}`", jar.display());
    let (mut files, mut bytes) = (0, 0);
    let mut folders = vec![out.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "nbt") {
                continue;
            }
            let name = path.display();
            let mut raw = Vec::new();
            flate2::read::GzDecoder::new(fs::File::open(&path).expect("a file"))
                .read_to_end(&mut raw)
                .unwrap();
            let (root, used) = read_named(&raw, UNCOMPRESSED_QUOTA)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(used, raw.len(), "{name}");
            let mut written = Vec::new();
            write_named(&root, &mut written);
            assert!(written == raw, "{name}: rewrite differs");
            files += 1;
            bytes += raw.len();
        }
    }
    fs::remove_dir_all(&out).expect("the extraction");
    assert!(files > 0, "no .nbt file");
    println!("{files} .nbt files, {bytes} bytes: identical round trip");
}
