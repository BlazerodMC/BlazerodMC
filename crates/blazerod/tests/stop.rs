//! Runs the binary in a throwaway directory and stops it.

use crate::common;
use blazerod_text::english_message;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    stdin: ChildStdin,
    stdout: Option<BufReader<ChildStdout>>,
    dir: PathBuf,
    _place: common::Slot,
}

/// Starts `command` in a new directory and waits until the server is ready.
fn start(name: &str, settings: &str, mut command: Command) -> Server {
    let place = common::place();
    let dir = common::temp_dir(name);
    std::fs::write(dir.join("eula.txt"), "eula=true").unwrap();
    // Any free port, so that tests can run at the same time.
    let settings = format!("server-ip=127.0.0.1\nserver-port=0\n{settings}");
    std::fs::write(dir.join("server.properties"), settings).unwrap();
    let mut child = command
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    // Read on a thread, so that a server that never gets ready fails the test.
    let (ready, wait) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        while !line.contains("Server started") {
            line.clear();
            if stdout.read_line(&mut line).unwrap() == 0 {
                return;
            }
        }
        let _ = ready.send(stdout);
    });
    let stdout = wait.recv_timeout(Duration::from_secs(10));
    if stdout.is_err() {
        let _ = child.kill();
    }
    Server {
        child,
        stdin,
        stdout: Some(stdout.expect("server did not get ready")),
        dir,
        _place: place,
    }
}

impl Server {
    /// Waits for the exit and returns the status and the rest of the output.
    fn finish(mut self) -> (Option<i32>, String) {
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() > deadline {
                self.child.kill().unwrap();
                panic!("server did not stop");
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let mut output = String::new();
        if let Some(mut stdout) = self.stdout.take() {
            stdout.read_to_string(&mut output).unwrap();
        }
        assert_no_crash(&self.dir);
        // The last lines reach the file too, whatever stopped the server.
        let log = std::fs::read_to_string(self.dir.join("logs/latest.log")).unwrap();
        assert!(log.contains("]: Stopping server"), "{log}");
        std::fs::remove_dir_all(&self.dir).unwrap();
        (status.code(), output)
    }
}

/// Java ends lines with `%n`, the separator of the platform.
fn last_line(output: &str, end: &str) -> bool {
    let newline = if cfg!(windows) { "\r\n" } else { "\n" };
    output.ends_with(&format!("{end}{newline}"))
}

fn assert_no_crash(dir: &Path) {
    assert!(!dir.join("crash-reports").exists(), "a crash was reported");
}

#[test]
fn a_console_command_runs_in_a_flat_world() {
    let mut server = start("say", "level-type=flat", common::blazerod());
    server.stdin.write_all(b"say hi\nstop\n").unwrap();
    let (status, output) = server.finish();
    assert_eq!(status, Some(0), "{output}");
    assert!(output.contains("[Not Secure] [Server] hi"), "{output}");
}

#[test]
fn stop_command_ends_the_process_while_stdin_stays_open() {
    let mut server = start("stop", "", common::blazerod());
    server.stdin.write_all(b"say hi\nstop\n").unwrap();
    let (status, output) = server.finish();
    assert_eq!(status, Some(0), "{output}");
    // Without a world to enter only `stop` runs.
    assert!(output.contains("Only \"stop\" is available"), "{output}");
    assert!(
        output.contains(&english_message("commands.stop.stopping", &[])),
        "{output}"
    );
    assert!(
        last_line(&output, "[Server thread/INFO]: Stopping server"),
        "{output}"
    );
}

#[test]
fn closed_output_streams_do_not_disturb_the_server() {
    let mut server = start("closed", "pause-when-empty-seconds=1", common::blazerod());
    drop(server.stdout.take());
    drop(server.child.stderr.take());
    // Long enough for the pause message to be written to the closed stream.
    std::thread::sleep(Duration::from_millis(1500));
    server.stdin.write_all(b"hello\nstop\n").unwrap();
    assert_eq!(server.finish().0, Some(0));
}

#[cfg(unix)]
fn kill(server: &Server, signal: &str) {
    // The shell's builtin: slim systems have no `kill` binary.
    common::command("sh")
        .args(["-c", &format!("kill -{signal} {}", server.child.id())])
        .status()
        .unwrap();
}

#[cfg(unix)]
#[test]
fn signals_stop_the_server_cleanly() {
    for (signal, status) in [("HUP", 129), ("INT", 130), ("TERM", 143)] {
        let server = start(signal, "", common::blazerod());
        // Twice: the second request must not disturb the stop.
        kill(&server, signal);
        kill(&server, signal);
        let (code, output) = server.finish();
        assert_eq!(code, Some(status), "{signal}: {output}");
        assert!(
            last_line(&output, "[Server thread/INFO]: Stopping server"),
            "{signal}: {output}"
        );
    }
}

/// `nohup`, and `&` in a script, start the server with signals ignored.
#[cfg(target_os = "linux")]
#[test]
fn signals_ignored_by_the_parent_stay_ignored() {
    let mut shell = common::command("sh");
    shell.args(["-c", r#"trap '' HUP INT; exec "$0""#, common::BINARY]);
    let mut server = start("ignored", "", shell);
    kill(&server, "HUP");
    kill(&server, "INT");
    std::thread::sleep(Duration::from_millis(500));
    assert!(server.child.try_wait().unwrap().is_none(), "server stopped");
    kill(&server, "TERM");
    assert_eq!(server.finish().0, Some(143));
}
