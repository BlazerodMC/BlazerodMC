//! The log of the binary, end to end: its format, its files, and outputs that fail.

use crate::common;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use flate2::read::GzDecoder;

fn server_dir(name: &str, settings: &str) -> PathBuf {
    let dir = common::temp_dir(&format!("log-{name}"));
    fs::write(dir.join("eula.txt"), "eula=true").unwrap();
    let settings = format!("server-ip=127.0.0.1\nserver-port=0\n{settings}");
    fs::write(dir.join("server.properties"), settings).unwrap();
    dir
}

fn spawn(dir: &Path) -> Child {
    common::blazerod()
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn wait(child: &mut Child) -> Option<i32> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status.code();
        }
        if Instant::now() > deadline {
            child.kill().unwrap();
            panic!("server did not stop");
        }
        sleep(Duration::from_millis(10));
    }
}

/// Types `input`, which ends the server, and returns stdout.
fn serve(dir: &Path, input: &str) -> String {
    let _place = common::place();
    let mut child = spawn(dir);
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let mut output = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut output)
        .unwrap();
    assert_eq!(wait(&mut child), Some(0), "{output}");
    output
}

/// The thread, level and message of a line `[HH:mm:ss] [thread/LEVEL]: message`.
fn parse(line: &str) -> (&str, &str, &str) {
    let time = line.as_bytes();
    let digits = [1, 2, 4, 5, 7, 8];
    assert!(
        time.len() > 12
            && digits.iter().all(|&i| time[i].is_ascii_digit())
            && &line[9..12] == "] [",
        "{line}"
    );
    let (source, message) = line[12..].split_once("]: ").unwrap();
    let (thread, level) = source.split_once('/').unwrap();
    (thread, level, message)
}

fn latest(dir: &Path) -> String {
    fs::read_to_string(dir.join("logs/latest.log")).unwrap()
}

#[test]
fn console_and_file_hold_the_same_lines_and_each_start_archives_the_last_one() {
    let secret = "n0t-t0-be-l0gged";
    let settings =
        format!("rcon.password={secret}\nmanagement-server-secret={secret}\nlog-ips=false");
    let dir = server_dir("format", &settings);
    let first = serve(&dir, "stop\n");
    assert_eq!(latest(&dir), first);
    assert!(!first.contains(secret), "{first}");
    let lines: Vec<_> = first.lines().map(parse).collect();
    assert!(
        lines.iter().any(|&(thread, level, message)| {
            (thread, level) == ("Server thread", "INFO")
                && message.starts_with("Starting Minecraft server on 127.0.0.1:")
        }),
        "{first}"
    );
    assert_eq!(
        lines.last(),
        Some(&("Server thread", "INFO", "Stopping server"))
    );

    let second = serve(&dir, "stop\n");
    assert_eq!(latest(&dir), second);
    let archive = fs::read_dir(dir.join("logs"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|path| path.to_string_lossy().ends_with("-1.log.gz"))
        .unwrap();
    let mut archived = String::new();
    GzDecoder::new(File::open(archive).unwrap())
        .read_to_string(&mut archived)
        .unwrap();
    assert_eq!(archived, first);
    fs::remove_dir_all(dir).unwrap();
}

/// Far more than a pipe and the queue hold, to a console nobody reads.
#[test]
fn a_console_nobody_reads_stops_neither_the_tick_nor_the_stop() {
    let dir = server_dir("blocked", "pause-when-empty-seconds=1");
    let _place = common::place();
    let mut child = spawn(&dir);
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all("x\n".repeat(100_000).as_bytes()).unwrap();
    // The pause message comes from the tick, after the flood.
    let deadline = Instant::now() + Duration::from_secs(20);
    while !fs::read_to_string(dir.join("logs/latest.log")).is_ok_and(|log| log.contains("pausing"))
    {
        assert!(Instant::now() < deadline, "the tick is stuck");
        sleep(Duration::from_millis(50));
    }
    stdin.write_all(b"stop\n").unwrap();
    assert_eq!(wait(&mut child), Some(0));
    let log = latest(&dir);
    let last = log.lines().last().map(parse).unwrap();
    assert_eq!(last, ("Server thread", "INFO", "Stopping server"));
    fs::remove_dir_all(dir).unwrap();
}

/// The console is frozen until after the stop: only the flush of the end gets the lines out.
#[test]
fn a_stop_waits_for_a_console_that_is_read_late() {
    let dir = server_dir("late", "");
    let _place = common::place();
    let mut child = spawn(&dir);
    // More than a pipe holds, less than the queue does.
    let input = "x\n".repeat(5000) + "stop\n";
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !fs::read_to_string(dir.join("logs/latest.log"))
        .is_ok_and(|log| log.contains("]: Stopping server"))
    {
        assert!(Instant::now() < deadline, "no stop");
        sleep(Duration::from_millis(10));
    }
    sleep(Duration::from_millis(500));
    let mut output = String::new();
    let mut stdout = child.stdout.take().unwrap();
    stdout.read_to_string(&mut output).unwrap();
    assert_eq!(wait(&mut child), Some(0));
    let last = output.lines().last().map(parse).unwrap();
    assert_eq!(last, ("Server thread", "INFO", "Stopping server"));
    fs::remove_dir_all(dir).unwrap();
}

/// A folder in place of the file makes every write fail.
#[test]
fn a_log_file_that_cannot_be_written_is_reported_once_on_the_console() {
    let dir = server_dir("unwritable", "");
    fs::create_dir_all(dir.join("logs/latest.log")).unwrap();
    let output = serve(&dir, "x\nstop\n");
    assert_eq!(
        output.matches("Unable to write to the log file").count(),
        1,
        "{output}"
    );
    assert!(output.contains("]: Stopping server"), "{output}");
    fs::remove_dir_all(dir).unwrap();
}

/// `/dev/full` fails every write as a full disk does.
#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_stops_neither_the_tick_nor_the_stop() {
    let dir = server_dir("full", "");
    fs::create_dir_all(dir.join("logs")).unwrap();
    std::os::unix::fs::symlink("/dev/full", dir.join("logs/latest.log")).unwrap();
    let output = serve(&dir, "x\nstop\n");
    assert!(
        output.contains("Unable to write to the log file"),
        "{output}"
    );
    assert!(output.contains("]: Stopping server"), "{output}");
    fs::remove_dir_all(dir).unwrap();
}
