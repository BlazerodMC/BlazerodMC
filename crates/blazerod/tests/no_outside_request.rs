//! A test which starts the program by itself could, in a release run, reach Mojang.

#[test]
fn only_the_helper_of_the_tests_creates_a_command() {
    let tests = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    for entry in std::fs::read_dir(tests).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("no_outside_request.rs") {
            let source = std::fs::read_to_string(&path).unwrap();
            for direct in ["Command::new(", "CARGO_BIN_EXE_blazerod"] {
                assert!(!source.contains(direct), "{}: {direct}", path.display());
            }
        }
    }
}
