//! End to end: the server runs in a child process, this test binary started again,
//! so that the tick can be made to hang or panic.

use crate::scratch::Scratch;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::*;
use crate::properties::Properties;

const MODE: &str = "BLAZEROD_TEST_TICK";
const SETTINGS: &str = "BLAZEROD_TEST_SETTINGS";
/// Printed by a child which reaches its end: the watchdog did not force its exit.
const ENDED: &str = "the child ended by itself";

/// The child's side. Does nothing in a normal test run.
#[test]
#[allow(clippy::print_stdout, reason = "read by the parent")]
fn child() {
    let (Ok(mode), Ok(settings)) = (std::env::var(MODE), std::env::var(SETTINGS)) else {
        return;
    };
    // Any free port, so that tests can run at the same time.
    let settings = format!("server-ip=127.0.0.1\nserver-port=0\n{settings}");
    let mut properties = Properties::parse_utf8_or_latin1(settings.as_bytes()).unwrap();
    let config = Config::load(&mut properties).unwrap();
    let journal = journal::init(Path::new("logs")).unwrap();
    // The end of the watchdog, with more to say than the pipe to the console holds.
    if mode == "halt" {
        for i in 0..5000 {
            log::info!("line {i}");
        }
        log::info!("last");
        crate::watchdog::force_exit(Duration::ZERO);
    }
    let mut ticks = 0;
    let world = crate::world::open(&config, Path::new("world"))
        .unwrap()
        .unwrap();
    let lists = crate::lists::Lists::load(Path::new(""), &config).unwrap();
    let status = run(&config, Path::new(""), None, &world, "world", lists, || {
        ticks += 1;
        match mode.as_str() {
            "slow" => sleep(Duration::from_secs(1)),
            "lagging" => sleep(Duration::from_millis(200)),
            "hang" => sleep(Duration::from_secs(3600)),
            "slower" => sleep(Duration::from_secs(3)),
            "panic" if ticks == 3 => panic!("boom"),
            "thread-panic" if ticks == 1 => {
                let other = std::thread::Builder::new().name("Worker".to_owned());
                let _ = other.spawn(|| panic!("elsewhere")).unwrap().join();
            }
            _ => {}
        }
    });
    drop(journal);
    println!("{ENDED}");
    std::process::exit(status.unwrap().into());
}

struct Outcome {
    status: Option<i32>,
    output: String,
    /// `logs/latest.log`.
    log: String,
    /// The text of the crash report, if one was written.
    report: Option<String>,
    elapsed: Duration,
}

/// The child, a server of `mode` in `dir`.
fn spawn(dir: &Path, mode: &str, settings: &str) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["server::tests::child", "--exact", "--nocapture"])
        .env(MODE, mode)
        .env(SETTINGS, settings)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Waits for the child to end, and fails instead of hanging.
fn wait_for(child: &mut Child, mode: &str, started: Instant) {
    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > Duration::from_secs(40) {
            child.kill().unwrap();
            panic!("{mode}: server did not stop");
        }
        sleep(Duration::from_millis(10));
    }
}

/// A child with RCON on a port which was free, and a client of it which has logged in.
fn serve_rcon(mode: &str, name: &str) -> (Scratch, Child, TcpStream) {
    serve_rcon_on(mode, name, free_port)
}

fn free_port() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.local_addr().unwrap().port()
}

/// [`serve_rcon`] on the ports which `port` names: another one if the server could not have it.
fn serve_rcon_on(
    mode: &str,
    name: &str,
    mut port: impl FnMut() -> u16,
) -> (Scratch, Child, TcpStream) {
    let dir = crate::test_dir(name);
    let mut start = || {
        let port = port();
        let settings = format!(
            "level-type=flat\nmax-tick-time=0\nenable-rcon=true\nrcon.password={name}\nrcon.port={port}"
        );
        (spawn(&dir, mode, &settings), port)
    };
    let log = dir.join("logs/latest.log");
    let (mut child, mut at) = start();
    let started = Instant::now();
    // Another test may hold the port for a moment, before this server has it: what answers there
    // hangs up, knows no RCON or has another password. Only the child lets this one in.
    let stream = loop {
        // The port was taken by then: the server goes on without RCON.
        if std::fs::read_to_string(&log).is_ok_and(|log| log.contains("Unable to initialise RCON"))
        {
            child.kill().unwrap();
            child.wait().unwrap();
            std::fs::remove_file(&log).unwrap();
            (child, at) = start();
        } else if let Ok(stream) = log_in(at, name) {
            break stream;
        }
        assert!(started.elapsed() < Duration::from_secs(30), "no RCON");
        sleep(Duration::from_millis(50));
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    (dir, child, stream)
}

/// A port which somebody else holds when the server comes to it is left for another.
#[test]
fn rcon_takes_another_port_when_the_first_is_held() {
    let held = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let taken = held.local_addr().unwrap().port();
    let mut ports = [taken].into_iter();
    let port = || ports.next().unwrap_or_else(free_port);
    let (dir, mut child, _stream) = serve_rcon_on("idle", "server-rcon-held", port);
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"stop\n").unwrap();
    wait_for(&mut child, "idle", Instant::now());
    std::fs::remove_dir_all(dir).unwrap();
}

fn log_in(port: u16, password: &str) -> io::Result<TcpStream> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    write_rcon(&mut stream, 3, password)?;
    let (id, _) = answer(&mut stream)?;
    // A password refused is answered with -1.
    if id != REQUEST {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(stream)
}

/// The id of each request, which its answer repeats.
const REQUEST: i32 = 1;

fn send_rcon(stream: &mut TcpStream, kind: i32, body: &str) {
    write_rcon(stream, kind, body).unwrap();
}

fn write_rcon(stream: &mut TcpStream, kind: i32, body: &str) -> io::Result<()> {
    let mut packet = Vec::new();
    for number in [body.len() as i32 + 10, REQUEST, kind] {
        packet.extend(number.to_le_bytes());
    }
    packet.extend(body.as_bytes());
    packet.extend([0, 0]);
    stream.write_all(&packet)
}

fn read_rcon(stream: &mut TcpStream) -> String {
    let (id, text) = answer(stream).unwrap();
    assert_eq!(id, REQUEST);
    text
}

/// The id and the text of an answer.
fn answer(stream: &mut TcpStream) -> io::Result<(i32, String)> {
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let length = i32::from_le_bytes(length);
    if !(10..=4096 + 10).contains(&length) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut rest = vec![0; length as usize];
    stream.read_exact(&mut rest)?;
    let id = i32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]);
    let text = String::from_utf8_lossy(&rest[8..rest.len() - 2]).into_owned();
    Ok((id, text))
}

/// The answer of `/locate` comes after the command: the client which asked waits for it.
#[test]
fn a_search_of_rcon_is_answered_once_it_is_over() {
    let (dir, mut child, mut stream) = serve_rcon("idle", "server-rcon-locate");
    send_rcon(&mut stream, 2, "locate biome plains");
    let answer = read_rcon(&mut stream);
    assert!(answer.contains("minecraft:plains"), "{answer:?}");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"stop\n").unwrap();
    wait_for(&mut child, "idle", Instant::now());
    std::fs::remove_dir_all(dir).unwrap();
}

/// The command and `stop` arrive within one tick: the search is still to be made when the
/// server stops, and must not hold it.
#[test]
fn a_stop_during_a_search_of_rcon_is_not_held_by_it() {
    let (dir, mut child, mut stream) = serve_rcon("slower", "server-rcon-stop");
    send_rcon(&mut stream, 2, "locate biome plains");
    sleep(Duration::from_millis(100));
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"stop\n").unwrap();
    wait_for(&mut child, "slower", Instant::now());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Runs the child, types `input` after `wait`, and fails instead of hanging.
fn serve(mode: &str, settings: &str, wait: Duration, input: &str) -> Outcome {
    let dir = crate::test_dir(&format!("server-{mode}-{}", settings.len()));
    let started = Instant::now();
    let mut child = spawn(&dir, mode, settings);
    let mut stdin = child.stdin.take().unwrap();
    sleep(wait);
    if !input.is_empty() {
        assert!(child.try_wait().unwrap().is_none(), "exited before input");
        stdin.write_all(input.as_bytes()).unwrap();
    }
    wait_for(&mut child, mode, started);
    let elapsed = started.elapsed();
    let output = child.wait_with_output().unwrap();
    let report = std::fs::read_dir(dir.join("crash-reports"))
        .ok()
        .map(|mut files| std::fs::read_to_string(files.next().unwrap().unwrap().path()).unwrap());
    let log = std::fs::read_to_string(dir.join("logs/latest.log")).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    Outcome {
        status: output.status.code(),
        output: String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned(),
        log,
        report,
        elapsed,
    }
}

#[test]
fn a_healthy_server_outlives_max_tick_time() {
    let wait = Duration::from_millis(1500);
    let run = serve("idle", "max-tick-time=500", wait, "stop\n");
    assert_eq!((run.status, run.report), (Some(0), None), "{}", run.output);
}

/// The answer of `/locate`, which comes after the command, reaches the log of the console.
#[test]
fn the_answer_of_a_search_reaches_the_console() {
    let wait = Duration::from_millis(1500);
    let typed = "locate biome plains\n";
    let dir = crate::test_dir("server-locate");
    let mut child = spawn(&dir, "idle", "level-type=flat");
    let mut stdin = child.stdin.take().unwrap();
    sleep(wait);
    stdin.write_all(typed.as_bytes()).unwrap();
    sleep(wait);
    stdin.write_all(b"stop\n").unwrap();
    let output = child.wait_with_output().unwrap();
    let log = std::fs::read_to_string(dir.join("logs/latest.log")).unwrap();
    assert!(output.status.success());
    assert!(log.contains("minecraft:plains"), "{log}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_zero_max_tick_time_disables_the_watchdog() {
    let wait = Duration::from_millis(1500);
    let run = serve("lagging", "max-tick-time=0", wait, "stop\n");
    assert_eq!((run.status, run.report), (Some(0), None), "{}", run.output);
}

#[test]
fn the_watchdog_reports_and_lets_a_late_tick_stop_the_server() {
    let run = serve("slow", "max-tick-time=300", Duration::ZERO, "");
    assert_eq!(run.status, Some(1), "{}", run.output);
    let report = run.report.unwrap();
    assert!(report.contains("Description: Watching Server"), "{report}");
    assert!(report.contains("A single server tick took "), "{report}");
    assert!(report.contains("Last 100 ticks: P50: "), "{report}");
    assert!(run.output.contains("Stopping server"), "{}", run.output);
    for line in [
        "[Server Watchdog/ERROR]: A single server tick took ",
        "[Server Watchdog/ERROR]: This crash report has been saved to: ",
        "[Server thread/INFO]: Stopping server",
    ] {
        assert!(run.log.contains(line), "{}", run.log);
    }
    // Rather than a time limit, which would include the start of the server.
    assert!(run.output.contains(ENDED), "{}", run.output);
}

#[test]
fn the_watchdog_forces_the_exit_of_a_hung_tick_after_10_seconds() {
    let run = serve("hang", "max-tick-time=300", Duration::ZERO, "");
    assert_eq!(run.status, Some(1), "{}", run.output);
    assert!(run.report.is_some());
    assert!(!run.output.contains("Stopping server"), "{}", run.output);
    assert!(!run.output.contains(ENDED), "{}", run.output);
    let last = run.log.lines().last().unwrap();
    assert!(
        last.contains("[Server Watchdog/ERROR]: This crash report has been saved to: "),
        "{}",
        run.log
    );
    assert!(run.elapsed >= Duration::from_secs(10), "{:?}", run.elapsed);
}

#[test]
fn a_panic_writes_a_report_and_stops_the_server() {
    // Long enough for the watchdog not to fire while a loaded machine handles the panic.
    let run = serve("panic", "max-tick-time=60000", Duration::ZERO, "");
    assert_eq!(run.status, Some(0), "{}", run.output);
    let report = run.report.unwrap();
    assert!(
        report.contains("Description: Exception in server tick loop"),
        "{report}"
    );
    assert!(
        report.contains("boom") && report.contains("P99: "),
        "{report}"
    );
    assert!(
        run.output.contains("This crash report has been saved to"),
        "{}",
        run.output
    );
    assert!(run.output.contains("Stopping server"), "{}", run.output);
    assert_trace(
        &run.log,
        "[Server thread/ERROR]: Encountered an unexpected exception",
        "boom",
    );
    let last = run.log.lines().last().unwrap();
    assert!(
        last.ends_with("[Server thread/INFO]: Stopping server"),
        "{}",
        run.log
    );
}

/// Vanilla's `DefaultUncaughtExceptionHandler`.
#[test]
fn a_panic_of_another_thread_is_logged() {
    let wait = Duration::from_millis(1500);
    let run = serve("thread-panic", "", wait, "stop\n");
    assert_eq!((run.status, run.report), (Some(0), None), "{}", run.output);
    assert_trace(
        &run.log,
        "[Worker/ERROR]: Caught previously unhandled exception :",
        "elsewhere",
    );
}

/// A message, then a stack trace, every line ended as the platform does.
fn assert_trace(log: &str, message: &str, cause: &str) {
    let newline = if cfg!(windows) { "\r\n" } else { "\n" };
    let header = format!("{message}{newline}panicked at ");
    assert!(log.contains(&header) && log.contains(cause), "{log}");
    assert!(!log.contains(&newline.repeat(2)), "{log}");
    assert_eq!(log.matches('\n').count(), log.matches(newline).count());
}

#[test]
fn a_forced_exit_waits_for_a_console_that_is_read_late() {
    let dir = crate::test_dir("server-halt");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["server::tests::child", "--exact", "--nocapture"])
        .env(MODE, "halt")
        .env(SETTINGS, "")
        .current_dir(&dir)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    // Until the file has it all, or the child is gone without saying so.
    while !std::fs::read_to_string(dir.join("logs/latest.log"))
        .is_ok_and(|log| log.contains("]: last"))
        && child.try_wait().unwrap().is_none()
    {
        assert!(Instant::now() < deadline, "no last line");
        sleep(Duration::from_millis(10));
    }
    sleep(Duration::from_millis(200));
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let console = String::from_utf8(output.stdout).unwrap();
    let last = console.lines().last().unwrap();
    assert!(last.ends_with("]: last"), "{last}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn only_stop_stops_from_the_console() {
    let (sender, receiver) = mpsc::channel();
    let shutdown = Shutdown::default();
    let host = System::new();
    for line in ["", "/", "say stop", "stop now"] {
        sender.send(line.to_owned()).unwrap();
    }
    run_console(&host, None, true, &receiver, &shutdown);
    assert!(!shutdown.requested());
    sender.send("/stop".to_owned()).unwrap();
    run_console(&host, None, true, &receiver, &shutdown);
    assert!(shutdown.requested());
}
