#![deny(clippy::print_stdout, clippy::print_stderr)]

mod args;
mod bridge;
mod chunks;
mod config;
mod disk;
mod entities;
mod eula;
mod generator;
mod journal;
mod light;
mod limits;
mod lists;
mod locate;
mod network;
mod players;
mod properties;
mod report;
mod resource_pack;
mod server;
mod signals;
mod storage;
mod tick;
mod unsupported;
mod watchdog;
mod world;

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use args::Args;
use config::Config;
use properties::Properties;

fn main() -> ExitCode {
    // Vanilla's `logs/`, in the working directory. It is flushed when this returns.
    let _journal = journal::init(Path::new("logs")).inspect_err(|error| {
        let _ = writeln!(std::io::stderr(), "Unable to start the log: {error}");
    });
    limits::raise_open_files();
    // Arguments that are not Unicode are converted lossily rather than rejected.
    let args = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned());
    match run(args, Path::new("")) {
        Ok(code) => code,
        Err(error) => {
            log::error!("Failed to start the minecraft server: {error}");
            // Vanilla's `Main` logs every failure and returns normally, so supervisors see 0.
            ExitCode::SUCCESS
        }
    }
}

/// Vanilla's startup order; `dir` is the working directory.
fn run(args: impl Iterator<Item = String>, dir: &Path) -> Result<ExitCode, Box<dyn Error>> {
    let args = Args::parse(args)?;
    if args.has("help") {
        // As vanilla, to `System.err` and not to the log.
        let _ = writeln!(std::io::stderr(), "{}", args::HELP);
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(path) = args.value("pidFile")? {
        std::fs::write(path, std::process::id().to_string())?;
    }
    for name in args.unsupported() {
        log::warn!("Option --{name} is not supported yet and has no effect");
    }

    let settings_file = dir.join("server.properties");
    let eula_file = dir.join("eula.txt");
    // Both are read before either is written: an unreadable one stops the start untouched.
    let settings = properties::read(&settings_file)?;
    let eula = properties::read(&eula_file)?;
    let config = load_settings(&settings_file, settings)?;
    let agreed = eula::agreed(&eula_file, eula);
    if args.has("initSettings") {
        log::info!(
            "Initialized '{}' and '{}'",
            std::path::absolute(&settings_file)?.display(),
            std::path::absolute(&eula_file)?.display()
        );
        return Ok(ExitCode::SUCCESS);
    }
    if !agreed {
        log::info!(
            "You need to agree to the EULA in order to run the server. Go to eula.txt for more info."
        );
        return Ok(ExitCode::SUCCESS);
    }
    args.check_values()?;
    if let Some(id) = args.value("serverId")? {
        let _ = report::SERVER_ID.set(id.to_owned());
    }
    for warning in unsupported::settings(&config) {
        log::warn!("{warning}");
    }
    // Before the world, as `DedicatedServer.initServer`.
    let mut lists = lists::Lists::load(dir, &config)?;
    let universe = dir.join(args.value("universe")?.unwrap_or("."));
    lists.cache_in(&universe);
    let name = args.value("world")?.unwrap_or(&config.level_name);
    // Held until the server stops.
    let Some(world) = world::open(&config, &universe.join(name))? else {
        return Ok(ExitCode::SUCCESS);
    };
    // Only players to simulate yet.
    let status = server::run(&config, dir, args.port()?, &world, name, lists, || {})?;
    Ok(ExitCode::from(status))
}

/// Loads the settings and saves them right away, before the EULA is looked at.
fn load_settings(path: &Path, content: Option<Vec<u8>>) -> Result<Config, Box<dyn Error>> {
    // As in vanilla, a missing file counts as empty, and a bad escape is fatal.
    let mut properties = Properties::parse_utf8_or_latin1(&content.unwrap_or_default())
        .map_err(|_| "malformed \\uxxxx encoding in server.properties")?;
    let read = properties.clone();
    let config = Config::load(&mut properties)?;
    // Vanilla replaces invalid values and drops legacy keys: a copy keeps what was written.
    let lossy = read.0.iter().any(|(key, value)| {
        !value.is_empty()
            && !(properties.0.get(key)).is_some_and(|new| config::keeps_value(key, value, new))
    });
    let comment = "Minecraft server properties";
    let stored = if lossy {
        properties.store_keeping_copy(path, comment).map(|copy| {
            log::warn!(
                "Some values of {} are replaced or removed, a copy is kept in {}",
                path.display(),
                copy.display()
            );
        })
    } else {
        properties.store(path, comment)
    };
    if let Err(error) = stored {
        log::error!(
            "Failed to store properties to file: {}: {error}",
            path.display()
        );
    }
    Ok(config)
}

/// A new empty directory for one test.
#[cfg(test)]
fn test_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("blazerod-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(dir: &Path, args: &[&str]) -> Result<ExitCode, Box<dyn Error>> {
        run(args.iter().map(|&a| a.to_owned()), dir)
    }

    #[test]
    fn creates_files_keeps_unknown_keys_and_requires_the_eula() {
        let dir = test_dir("main");
        let settings = dir.join("server.properties");
        let eula = dir.join("eula.txt");
        assert_eq!(start(&dir, &["--initSettings"]).unwrap(), ExitCode::SUCCESS);
        assert!(eula.exists() && settings.exists());

        std::fs::write(&settings, "custom=1").unwrap();
        // Refused before the port value is read, as in vanilla.
        let refused = start(&dir, &["--port", "x"]).unwrap();
        assert_eq!(refused, ExitCode::SUCCESS);
        let saved = std::fs::read_to_string(&settings).unwrap();
        assert!(saved.contains("custom=1") && saved.contains("server-port=25565"));

        std::fs::write(&eula, "eula=true").unwrap();
        assert!(start(&dir, &["--port", "x"]).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn replaced_values_are_copied_once() {
        let dir = test_dir("copied");
        let copies = || {
            std::fs::read_dir(&dir)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| path.to_string_lossy().contains("_corrupted_"))
                .collect::<Vec<_>>()
        };
        let settings = dir.join("server.properties");
        let init = || {
            let code = start(&dir, &["--initSettings"]).unwrap();
            assert_eq!(code, ExitCode::SUCCESS);
        };
        // Missing, empty and unknown values lose nothing.
        init();
        let harmless = "custom=1\nmax-players=\nonline-mode=FALSE\ndifficulty=5";
        std::fs::write(&settings, harmless).unwrap();
        for _ in 0..2 {
            init();
        }
        assert!(copies().is_empty());

        std::fs::write(&settings, "max-players=many").unwrap();
        for _ in 0..2 {
            init();
        }
        let copies = copies();
        assert_eq!(copies.len(), 1);
        let copy = std::fs::read_to_string(&copies[0]).unwrap();
        assert_eq!(copy, "max-players=many");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn server_id_names_the_server_in_its_crash_reports() {
        let dir = test_dir("server-id");
        std::fs::write(dir.join("eula.txt"), "eula=true").unwrap();
        // Stops at the world, which it cannot read.
        std::fs::create_dir(dir.join("world")).unwrap();
        std::fs::write(dir.join("world/level.dat"), "not a level").unwrap();
        let code = start(&dir, &["--serverId", "lobby-1"]).unwrap();
        assert_eq!(code, ExitCode::SUCCESS);
        let ticks = tick::TickLoop::new(tick::System::new(), 0);
        let path = report::save(&dir, "Test", "details", &ticks.heartbeat().times).unwrap();
        let report = std::fs::read_to_string(path).unwrap();
        assert!(report.ends_with("\nServer Id: lobby-1\n"), "{report}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_fatal_value_leaves_the_file_untouched() {
        let dir = test_dir("fatal");
        let settings = dir.join("server.properties");
        for content in [r"motd=\u", "entity-broadcast-range-percentage=x"] {
            std::fs::write(&settings, content).unwrap();
            assert!(start(&dir, &["--initSettings"]).is_err());
            assert_eq!(std::fs::read_to_string(&settings).unwrap(), content);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
