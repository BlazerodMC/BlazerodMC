//! The limit on open files of the running server, as the system reports it.
#![cfg(target_os = "linux")]

use crate::common;
use crate::common::Server;

/// The soft and hard limits of a process on open files.
fn open_files(process: u32) -> (String, String) {
    let limits = std::fs::read_to_string(format!("/proc/{process}/limits")).unwrap();
    let line = limits
        .lines()
        .find_map(|line| line.strip_prefix("Max open files"))
        .unwrap();
    let mut values = line.split_whitespace().map(str::to_owned);
    (values.next().unwrap(), values.next().unwrap())
}

#[test]
fn the_server_raises_its_soft_limit_on_open_files_to_the_hard_one() {
    let mut command = common::command("sh");
    // `exec` keeps the process: the server is the child, started with a low soft limit.
    command.args(["-c", "ulimit -S -n 256 && exec \"$0\""]);
    command.arg(common::BINARY);
    let server = Server::spawn(command, Server::directory("limits", ""));
    assert_ne!(server.port, 0, "{}", server.startup);
    let (soft, hard) = open_files(server.child.id());
    assert_ne!(hard, "256", "nothing to raise on this machine");
    assert_eq!(soft, hard);
}
