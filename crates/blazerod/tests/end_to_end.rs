//! The end-to-end tests of the binary, in one program: one link, and their waits run side by
//! side. Each file is a module; `cargo test -p blazerod --test end_to_end play::` runs one.

mod common;

mod admin;
mod bot;
mod breaking;
mod chunks;
mod configuration;
mod crafting;
mod death;
mod inventory;
mod items;
mod limits;
mod log;
mod login;
mod nether;
mod no_outside_request;
mod online;
mod place;
mod play;
mod query;
mod rcon;
mod resource_pack;
mod settings;
mod sleep;
mod status;
mod stop;
mod world;
mod world_border;

/// Cargo no longer finds the files of `tests/` by itself: one which is not declared above
/// would be neither compiled nor run.
#[test]
fn every_file_of_tests_is_a_module_of_this_program() {
    let tests = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let root = include_str!("end_to_end.rs");
    for entry in std::fs::read_dir(tests).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("end_to_end.rs") {
            let module = format!("mod {};", path.file_stem().unwrap().to_str().unwrap());
            assert!(
                root.lines().any(|line| line == module),
                "{}",
                path.display()
            );
        }
    }
}
