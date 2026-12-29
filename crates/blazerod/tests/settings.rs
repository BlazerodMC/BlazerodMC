//! The binary with settings files the system refuses to read.

use crate::common;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// Runs the binary to its end and returns its status and output.
fn run(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let mut child = common::blazerod()
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // A server that starts after all runs forever: it is killed, and the test fails.
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("server did not stop");
        }
        sleep(Duration::from_millis(10));
    }
    // A few lines only, which the pipe holds.
    let output = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.code(), text)
}

fn test_dir(name: &str) -> PathBuf {
    common::temp_dir(name)
}

/// The files of `dir`, without the log, with their content.
fn files(dir: &Path) -> Vec<(String, Option<Vec<u8>>)> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_name() != "logs")
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, std::fs::read(entry.path()).ok())
        })
        .collect();
    files.sort();
    files
}

/// A directory in place of a file is refused by every system, whoever asks.
#[test]
fn an_unreadable_settings_file_stops_the_start_and_changes_nothing() {
    for (unreadable, other, content) in [
        ("server.properties", "eula.txt", Some("eula=true")),
        ("server.properties", "eula.txt", None),
        ("eula.txt", "server.properties", Some("motd=kept")),
        ("eula.txt", "server.properties", None),
    ] {
        let dir = test_dir("unreadable");
        std::fs::create_dir(dir.join(unreadable)).unwrap();
        if let Some(content) = content {
            std::fs::write(dir.join(other), content).unwrap();
        }
        let before = files(&dir);
        for args in [&["--port", "0"][..], &["--initSettings"]] {
            let (status, output) = run(&dir, args);
            // Vanilla's `Main` returns normally whatever failed.
            assert_eq!(status, Some(0), "{output}");
            let expected = format!("{}: ", dir.join(unreadable).display());
            assert!(output.contains("Failed to start the minecraft server: cannot read"));
            assert!(output.contains(&expected), "{output}");
            assert!(output.contains("os error"), "{output}");
            assert!(!output.contains("Initialized"), "{output}");
            assert_eq!(files(&dir), before, "{unreadable} {content:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

/// Another program that holds a file and shares nothing, as an editor or a scanner may.
#[cfg(windows)]
#[test]
fn a_locked_settings_file_stops_the_start_and_stays() {
    use std::os::windows::fs::OpenOptionsExt;

    for (locked, content) in [
        ("server.properties", "motd=kept"),
        ("eula.txt", "eula=true"),
    ] {
        let dir = test_dir("locked");
        std::fs::write(dir.join(locked), content).unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(dir.join(locked))
            .unwrap();
        let (status, output) = run(&dir, &["--port", "0"]);
        assert_eq!(status, Some(0), "{output}");
        assert!(output.contains("cannot read"), "{output}");
        assert!(output.contains(&format!("{locked}: ")), "{output}");
        drop(held);
        let left = vec![(locked.to_owned(), Some(content.into()))];
        assert_eq!(files(&dir), left);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(windows)]
#[test]
fn warnings_name_paths_with_one_separator() {
    let dir = test_dir("separators");
    std::fs::write(dir.join("eula.txt"), "eula=true").unwrap();
    // Not a usable address: the server stops by itself once the world is open.
    std::fs::write(dir.join("server.properties"), "server-ip=203.0.113.1").unwrap();
    let (_, output) = run(&dir, &["--universe", "some/where"]);
    let warning = output.lines().find(|l| l.contains("generator, which"));
    let warning = warning.unwrap_or_else(|| panic!("{output}"));
    let (_, warning) = warning.split_once("]: ").unwrap();
    assert!(
        warning.contains(r"some\where\world\data\minecraft\"),
        "{warning}"
    );
    assert!(!warning.contains('/'), "{warning}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn init_settings_writes_the_files_and_stops_even_with_the_eula_agreed() {
    let dir = test_dir("init-settings");
    std::fs::write(dir.join("eula.txt"), "eula=true").unwrap();
    let settings = "server-ip=127.0.0.1\nserver-port=0";
    std::fs::write(dir.join("server.properties"), settings).unwrap();
    let (status, output) = run(&dir, &["--initSettings"]);
    assert_eq!(status, Some(0), "{output}");
    assert!(output.contains("]: Initialized '"), "{output}");
    assert!(!dir.join("world").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

/// `Settings.loadFromFile`: not UTF-8, so ISO-8859-1. The file is written back in UTF-8.
#[test]
fn a_latin_1_settings_file_is_read_and_written_back_in_full() {
    let dir = test_dir("latin-1");
    let settings = dir.join("server.properties");
    std::fs::write(&settings, b"motd=caf\xe9\nmax-players=many").unwrap();
    let (status, output) = run(&dir, &["--initSettings"]);
    assert_eq!(status, Some(0), "{output}");
    let written = std::fs::read_to_string(&settings).unwrap();
    let lines: Vec<_> = written.lines().collect();
    // The invalid value is replaced by the default, and what was absent is there.
    for line in ["motd=caf\u{e9}", "max-players=20", "view-distance=10"] {
        assert!(lines.contains(&line), "{line}: {written}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// `server-ip`: an address this machine does not have cannot be listened on.
#[test]
fn the_server_listens_on_the_configured_address_only() {
    let dir = test_dir("server-ip");
    std::fs::write(dir.join("eula.txt"), "eula=true").unwrap();
    // A documentation address (RFC 5737). Port 0: whatever is listened on is free.
    let settings = "server-ip=203.0.113.1\nserver-port=0";
    std::fs::write(dir.join("server.properties"), settings).unwrap();
    let (status, output) = run(&dir, &[]);
    assert_eq!(status, Some(0), "{output}");
    assert!(output.contains("**** FAILED TO BIND TO PORT!"), "{output}");
    std::fs::remove_dir_all(dir).unwrap();
}
