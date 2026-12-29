use std::io::Read;
use std::path::PathBuf;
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
    let mut archive =
        zip::ZipArchive::new(std::fs::File::open(jar).expect("vanilla jar not found")).unwrap();
    let (mut files, mut bytes) = (0, 0);
    for index in 0..archive.len() {
        let entry = archive.by_index(index).unwrap();
        let name = entry.name().unwrap().into_owned();
        if !name.ends_with(".nbt") {
            continue;
        }
        let mut raw = Vec::new();
        flate2::read::GzDecoder::new(entry)
            .read_to_end(&mut raw)
            .unwrap();
        let (root, used) =
            read_named(&raw, UNCOMPRESSED_QUOTA).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(used, raw.len(), "{name}");
        let mut written = Vec::new();
        write_named(&root, &mut written);
        assert!(written == raw, "{name}: rewrite differs");
        files += 1;
        bytes += raw.len();
    }
    assert!(files > 0, "no .nbt file");
    println!("{files} .nbt files, {bytes} bytes: identical round trip");
}
