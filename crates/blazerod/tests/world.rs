//! The world of the running binary: where it is, and that it stays locked.

use crate::common;
use blazerod_world::Error;
use blazerod_world::save::WorldDir;

use crate::common::Server;

#[test]
fn universe_and_world_choose_the_folder_locked_while_the_server_runs() {
    let args = ["--universe", "worlds", "--world", "other"];
    let mut server = Server::start_with("world-args", "level-type=flat", &args, |_| {});
    assert!(server.port != 0);
    let world = server.dir.join("worlds").join("other");
    assert!(world.join("level.dat").exists());
    assert!(!server.dir.join("world").exists() && !server.dir.join("other").exists());
    assert!(matches!(WorldDir::open(&world), Err(Error::Locked(_))));
    server.stop();
    assert!(WorldDir::open(&world).is_ok());
}

/// CFG-0097: the server saves as it pauses. A new world has no `level.dat_old` until its
/// `level.dat` is written a second time.
#[test]
fn the_world_is_saved_when_the_empty_server_pauses() {
    let mut server = Server::start("pause-save", "pause-when-empty-seconds=1");
    let backup = server.dir.join("world/level.dat_old");
    assert!(!backup.exists());
    server.read_until(|line| line.contains("pausing"));
    let deadline = std::time::Instant::now() + common::PATIENCE;
    while !backup.exists() {
        assert!(std::time::Instant::now() < deadline, "not saved");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(server.child.try_wait().unwrap(), None);
}
