//! A server started for the duration of one scenario, ours or vanilla's.

use std::fs::{self, File};
use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::client::status;
use crate::{Local, Result};

/// The same settings on both sides, on a flat offline world, with nothing random.
const SETTINGS: &str = "\
online-mode=false
enforce-secure-profile=false
server-ip=127.0.0.1
level-type=minecraft\\:flat
level-seed=16
generate-structures=false
difficulty=peaceful
white-list=false
view-distance=5
simulation-distance=5
pause-when-empty-seconds=-1
";

/// Slots for all bots, with some margin.
fn settings_for(gamemode: &str, bots: usize) -> String {
    let places = bots + 10;
    format!("{SETTINGS}gamemode={gamemode}\nmax-players={places}\n")
}

/// Where vanilla is told to find Mojang's services: a local port that nothing listens on. authlib
/// reads it (`EnvironmentParser`), and every other address comes from the answer it never gets.
const NO_SERVICES: &str = "-Dminecraft.api.discovery.host=http://127.0.0.1:1";
/// The only names the vanilla JVM can resolve: nothing outside this machine.
const HOSTS: &str = "127.0.0.1 localhost\n::1 localhost\n";

/// What vanilla needs before a player joins, with a line of its answer. Without the loaded chunk,
/// vanilla computes the height of an adventure spawn on nothing and buries the player at y=-63.
/// BlazerodMC keeps the player on the ground, a deliberate deviation (`docs/ARCHITECTURE.md`): the
/// chunk is loaded so that both spawn there.
/// Mobs spawn at random, and BlazerodMC has none yet (issues #170 to #174).
const PREPARE: [(&str, &str); 2] = [
    ("gamerule spawn_mobs false", "spawn_mobs is now set to"),
    ("forceload add 0 0", "to be force loaded"),
];

/// The time given to startup (vanilla prepares its world) and then to shutdown.
const START: Duration = Duration::from_secs(180);
const STOP: Duration = Duration::from_secs(60);

/// True if the user has accepted the Mojang EULA in this `eula.txt` text. The last value of a key
/// wins, as in Java `Properties`.
pub fn accepted(eula: &str) -> bool {
    eula.lines()
        .filter_map(|line| line.trim_start().split_once('='))
        .rfind(|(key, _)| key.trim_end() == "eula")
        .is_some_and(|(_, value)| value.trim_start().eq_ignore_ascii_case("true"))
}

/// Copies into `dir` the `eula.txt` that the user accepted in `folder`. Without consent, nothing is
/// written and the result is false. No consent is ever written here.
pub fn copy_eula(folder: &Path, dir: &Path) -> Result<bool> {
    let source = folder.join("eula.txt");
    if !accepted(&fs::read_to_string(&source).unwrap_or_default()) {
        return Ok(false);
    }
    fs::copy(&source, dir.join("eula.txt")).map_err(|e| format!("{}: {e}", source.display()))?;
    Ok(true)
}

/// A throwaway, empty directory, removed along with its contents at the end.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("blazerod-bot-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub struct Server {
    child: Child,
    pub address: Local,
    log: PathBuf,
}

impl Server {
    /// The folder it runs in.
    pub fn dir(&self) -> &Path {
        self.log.parent().unwrap_or(&self.log)
    }

    /// Our binary, in the throwaway directory `dir`, with slots for `bots`.
    pub fn ours(binary: &Path, dir: &Path, gamemode: &str, bots: usize) -> Result<Self> {
        // Our own server, for a test run: this file does not commit vanilla.
        fs::write(dir.join("eula.txt"), "eula=true").map_err(|e| e.to_string())?;
        Self::start(
            Self::our_command(binary),
            dir,
            &settings_for(gamemode, bots),
            "Server started",
        )
    }

    /// Our binary on a world of its own, with these lines of `server.properties`.
    pub fn ours_with(binary: &Path, dir: &Path, settings: &str) -> Result<Self> {
        fs::write(dir.join("eula.txt"), "eula=true").map_err(|e| e.to_string())?;
        Self::start(Self::our_command(binary), dir, settings, "Server started")
    }

    fn our_command(binary: &Path) -> Command {
        let mut command = Command::new(binary);
        // A test run asks nothing of Mojang's services.
        command.env("BLAZEROD_TEST_DISCOVERY_URL", "");
        command
    }

    /// Vanilla, in the throwaway directory `dir`, where [`copy_eula`] put the user's consent.
    pub fn vanilla(jar: &Path, dir: &Path, gamemode: &str, bots: usize) -> Result<Self> {
        let mut server = Self::vanilla_with(jar, dir, &settings_for(gamemode, bots))?;
        server.prepare()?;
        Ok(server)
    }

    /// Vanilla with these lines of `server.properties`, nothing typed yet.
    pub fn vanilla_with(jar: &Path, dir: &Path, settings: &str) -> Result<Self> {
        fs::write(dir.join("hosts"), HOSTS).map_err(|e| e.to_string())?;
        // Java runs in `dir`, where a relative path would not be found.
        let jar = std::path::absolute(jar).map_err(|e| format!("{}: {e}", jar.display()))?;
        let mut command = Command::new("java");
        command.args(["-Xmx2G", NO_SERVICES, "-Djdk.net.hosts.file=hosts"]);
        command.arg("-jar").arg(jar).arg("nogui");
        Self::start(command, dir, settings, "Done (")
    }

    /// Sets on vanilla's console what our flat world has from the start, before any player joins:
    /// each command, then the words of its answer.
    fn prepare(&mut self) -> Result {
        for (command, answer) in PREPARE {
            self.command(command)?;
            self.wait_for(answer)?;
        }
        Ok(())
    }

    /// One line typed on the console.
    pub fn command(&mut self, line: &str) -> Result {
        let stdin = self.child.stdin.as_mut().ok_or("no console")?;
        writeln!(stdin, "{line}").map_err(|e| format!("console: {e}"))
    }

    /// Waits until the output says `answer`.
    pub fn wait_for(&mut self, answer: &str) -> Result {
        let deadline = Instant::now() + STOP;
        while !self.output().contains(answer) {
            if Instant::now() > deadline {
                return Err(format!("`{answer}` never said:\n{}", self.last_lines()));
            }
            sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    fn start(mut command: Command, dir: &Path, settings: &str, ready: &str) -> Result<Self> {
        // Released right away: the server takes it back.
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|listener| listener.local_addr())
            .map_err(|e| e.to_string())?
            .port();
        let settings = format!("{settings}server-port={port}\n");
        fs::write(dir.join("server.properties"), settings).map_err(|e| e.to_string())?;
        // To a file: a pipe that nobody reads would stall the server.
        let log = dir.join("output.txt");
        let out = File::create(&log).map_err(|e| e.to_string())?;
        let child = command
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(out.try_clone().map_err(|e| e.to_string())?)
            .stderr(out)
            .spawn()
            .map_err(|e| format!("{}: {e}", command.get_program().display()))?;
        let address = Local::new(SocketAddr::from((Ipv4Addr::LOCALHOST, port)))?;
        let mut server = Self {
            child,
            address,
            log,
        };
        let deadline = Instant::now() + START;
        while !server.output().contains(ready) {
            let exited = server.child.try_wait().map_err(|e| e.to_string())?;
            if exited.is_some() || Instant::now() > deadline {
                return Err(format!("the server does not start:\n{}", server.output()));
            }
            sleep(Duration::from_millis(50));
        }
        // Vanilla closes a status request until its first tick, after `Done (`.
        while let Err(e) = status(address) {
            let exited = server.child.try_wait().map_err(|e| e.to_string())?;
            if exited.is_some() || Instant::now() > deadline {
                return Err(format!(
                    "the server does not answer: {e}\n{}",
                    server.output()
                ));
            }
            sleep(Duration::from_millis(50));
        }
        Ok(server)
    }

    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn output(&self) -> String {
        String::from_utf8_lossy(&fs::read(&self.log).unwrap_or_default()).into_owned()
    }

    /// The last lines, before the throwaway directory disappears.
    pub fn last_lines(&self) -> String {
        let output = self.output();
        let lines: Vec<&str> = output.lines().collect();
        lines[lines.len().saturating_sub(30)..].join("\n")
    }

    /// `stop` on the console, like an administrator.
    pub fn stop(&mut self) -> Result {
        // A server that has already left, or is dying, does not always show in `try_wait`: the
        // write then fails, and its exit code follows.
        let stdin = self.child.stdin.as_mut();
        let sent = stdin.is_some_and(|stdin| stdin.write_all(b"stop\n").is_ok());
        let deadline = Instant::now() + STOP;
        loop {
            match self.child.try_wait().map_err(|e| e.to_string())? {
                Some(status) if sent && status.success() => return Ok(()),
                Some(status) if sent => {
                    return Err(format!("server shutdown failed: {status}"));
                }
                Some(status) => {
                    return Err(format!("the server stopped on its own: {status}"));
                }
                None if Instant::now() > deadline => {
                    return Err("the server does not stop".into());
                }
                None => sleep(Duration::from_millis(50)),
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // The process started here, and only that one.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_left_on_its_own_is_said_so() {
        // A process that exits immediately, without reading its console.
        let child = Command::new(std::env::current_exe().unwrap())
            .arg("--list")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut server = Server {
            child,
            address: Local::parse("127.0.0.1:1").unwrap(),
            log: PathBuf::new(),
        };
        while server.child.try_wait().unwrap().is_none() {
            sleep(Duration::from_millis(10));
        }
        let error = server.stop().unwrap_err();
        assert!(error.contains("on its own"), "{error}");
    }

    #[test]
    fn the_server_has_room_for_every_bot() {
        assert!(settings_for("survival", 500).contains("\nmax-players=510\n"));
    }

    #[test]
    fn a_refused_or_missing_eula_is_never_copied() {
        let user = Scratch::new("eula-user").unwrap();
        let run = Scratch::new("eula-run").unwrap();
        assert!(!copy_eula(&user.0, &run.0).unwrap());
        fs::write(user.0.join("eula.txt"), "eula=false").unwrap();
        assert!(!copy_eula(&user.0, &run.0).unwrap());
        assert!(fs::read_dir(&run.0).unwrap().next().is_none());
    }

    #[test]
    fn only_an_explicit_true_accepts_the_eula() {
        assert!(accepted("#comment\neula=true\n"));
        assert!(accepted(" eula = TRUE"));
        for no in [
            "",
            "eula=false",
            "#eula=true",
            "eula=true ",
            "noeula=true",
            "eula",
        ] {
            assert!(!accepted(no), "{no:?}");
        }
    }
}
