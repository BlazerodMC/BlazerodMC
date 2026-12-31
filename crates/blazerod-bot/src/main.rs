//! The bot command line. `cargo xtask compare` and `cargo xtask load` fill it in.

use std::path::{Path, PathBuf};
use std::time::Duration;

use blazerod_bot::server::{Scratch, Server, copy_eula};
use blazerod_bot::{
    Local, Result, SCENARIOS, Servers, compare, compare_world, diff, diff_worlds, load, run,
};

const USAGE: &str = "usage:
  blazerod-bot compare <scenario|all> --server <binary> --out <folder> [--vanilla <folder> --jar <jar>]
  blazerod-bot load [bots] [seconds] --server <binary> | --address <127.0.0.1:port>
      | --vanilla <folder> --jar <jar>
  blazerod-bot world --server <binary> --vanilla <folder> --jar <jar> --out <folder>
      (--out: empty, or of an earlier run; what a run writes there is removed)
  blazerod-bot world-diff <world> <world>
  blazerod-bot twin <act,act,...> --server <binary> --vanilla <folder> --jar <jar> --out <folder>
  blazerod-bot run <scenario> <127.0.0.1:port>
  blazerod-bot diff <trace> <trace>";

/// The maximum number of bots a scenario connects.
const BOTS: usize = 2;

fn main() -> Result {
    let mut words = Vec::new();
    let mut options = std::collections::HashMap::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.strip_prefix("--") {
            Some(name) => {
                // Empty, as from an unset variable, it would stand for the current folder.
                let value = args.next().filter(|v| !v.is_empty()).ok_or(USAGE)?;
                options.insert(name.to_owned(), value);
            }
            None => words.push(arg),
        }
    }
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let option = |name: &str| options.get(name).map(Path::new);
    match words.as_slice() {
        ["compare", scenario] => {
            let server = option("server").ok_or(USAGE)?;
            let out = option("out").ok_or(USAGE)?;
            let vanilla = option("vanilla").zip(option("jar"));
            let scenarios = match *scenario {
                "all" => SCENARIOS.to_vec(),
                one => vec![one],
            };
            // A failed scenario does not stop the following ones.
            let failed: Vec<&str> = scenarios
                .into_iter()
                .filter(|s| {
                    let result = play_both(s, server, out, vanilla);
                    result.map_err(|e| eprintln!("{s}: {e}")).is_err()
                })
                .collect();
            if failed.is_empty() {
                Ok(())
            } else {
                Err(format!("failed scenarios: {}", failed.join(", ")))
            }
        }
        ["load", rest @ ..] if rest.len() <= 2 => {
            let number = |i: usize, default: u64| {
                rest.get(i).map_or(Ok(default), |word| {
                    word.parse()
                        .map_err(|_| format!("unreadable number: {word}"))
                })
            };
            let (count, seconds) = (number(0, 100)? as usize, number(1, 30)?);
            let duration = Duration::from_secs(seconds);
            // The report is printed before the server is stopped, which may fail.
            let failures = match (option("server"), options.get("address")) {
                (Some(binary), None) => {
                    let dir = Scratch::new("load")?;
                    let mut server = Server::ours(binary, &dir.0, "survival", count)?;
                    let summary = load(server.address, count, duration);
                    println!("{summary}");
                    let mut failures = summary.failures();
                    if let Err(e) = server.stop() {
                        eprintln!("End of the server log:\n{}", server.last_lines());
                        failures.insert(0, e);
                    }
                    failures
                }
                (None, None) => {
                    let (folder, jar) = (option("vanilla").zip(option("jar"))).ok_or(USAGE)?;
                    let dir = Scratch::new("load-vanilla")?;
                    if !copy_eula(folder, &dir.0)? {
                        return Err("the EULA is not accepted".into());
                    }
                    let mut server = Server::vanilla(jar, &dir.0, "survival", count)?;
                    println!("vanilla server, process {}", server.id());
                    let summary = load(server.address, count, duration);
                    println!("{summary}");
                    let log = server.output();
                    for line in log
                        .lines()
                        .filter(|l| l.contains("WARN]") || l.contains("lost connection"))
                    {
                        println!("{line}");
                    }
                    let mut failures = summary.failures();
                    if let Err(e) = server.stop() {
                        failures.insert(0, e);
                    }
                    failures
                }
                (None, Some(address)) => {
                    let summary = load(Local::parse(address)?, count, duration);
                    println!("{summary}");
                    summary.failures()
                }
                _ => return Err(USAGE.into()),
            };
            if failures.is_empty() {
                Ok(())
            } else {
                Err(format!("load failed: {}", failures.join(", ")))
            }
        }
        // The same acts on each server in turn: their traces are left to be read side by side.
        ["twin", acts] => {
            let out = option("out").ok_or(USAGE)?;
            std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
            let binary = option("server").ok_or(USAGE)?;
            let (folder, jar) = (option("vanilla").zip(option("jar"))).ok_or(USAGE)?;
            for name in ["blazerod", "vanilla"] {
                let dir = Scratch::new(&format!("twin-{name}"))?;
                let server = if name == "blazerod" {
                    Server::ours(binary, &dir.0, "survival", BOTS)?
                } else {
                    if !copy_eula(folder, &dir.0)? {
                        return Err("the EULA is not accepted".into());
                    }
                    Server::vanilla(jar, &dir.0, "survival", BOTS)?
                };
                println!("{name} server, process {}", server.id());
                let (trace, result) = blazerod_bot::twin(server, acts);
                std::fs::write(out.join(format!("{name}.txt")), &trace.0)
                    .map_err(|e| e.to_string())?;
                std::fs::write(out.join(format!("{name}.log")), &trace.1)
                    .map_err(|e| e.to_string())?;
                if let Err(e) = result {
                    println!("{name}: {e}");
                }
            }
            Ok(())
        }
        ["world"] => {
            let servers = Servers {
                ours: option("server").ok_or(USAGE)?,
                vanilla: option("vanilla").ok_or(USAGE)?,
                jar: option("jar").ok_or(USAGE)?,
            };
            if compare_world(servers, option("out").ok_or(USAGE)?)? {
                Ok(())
            } else {
                Err("vanilla complains of our world".into())
            }
        }
        ["world-diff", first, second] => {
            let lines = diff_worlds(Path::new(first), Path::new(second))?;
            lines.iter().for_each(|line| println!("{line}"));
            Ok(())
        }
        ["run", scenario, address] => {
            print!("{}", run(scenario, Local::parse(address)?)?);
            Ok(())
        }
        ["diff", first, second] => {
            let read =
                |path: &str| std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
            report(&diff(&read(first)?, &read(second)?))
        }
        _ => Err(format!("{USAGE}\nscenarios: {}", SCENARIOS.join(", "))),
    }
}

fn report(differences: &[String]) -> Result {
    if differences.is_empty() {
        println!("no difference");
        return Ok(());
    }
    differences.iter().for_each(|line| println!("{line}"));
    Err("the traces differ".into())
}

/// Plays a scenario on our server, then, if the EULA has been accepted there, on vanilla.
fn play_both(scenario: &str, binary: &Path, out: &Path, vanilla: Option<(&Path, &Path)>) -> Result {
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let play = |name: &str, mut server: Server| -> Result<String> {
        println!("{scenario}: {name} server, process {}", server.id());
        let trace = run(scenario, server.address);
        let stopped = server.stop();
        let log = out.join(format!("{scenario}-{name}.log"));
        std::fs::write(&log, server.output()).map_err(|e| format!("{}: {e}", log.display()))?;
        let trace = trace.map_err(|e| format!("{e}\n{}", server.last_lines()))?;
        stopped?;
        let path: PathBuf = out.join(format!("{scenario}-{name}.txt"));
        std::fs::write(&path, &trace).map_err(|e| format!("{}: {e}", path.display()))?;
        println!(
            "{scenario}: {} lines in {}",
            trace.lines().count(),
            path.display()
        );
        Ok(trace)
    };
    // Adventure mode places a new player right at the spawn point, with no random draw.
    let dir = Scratch::new(scenario)?;
    let ours = play("blazerod", Server::ours(binary, &dir.0, "adventure", BOTS)?)?;
    let Some((folder, jar)) = vanilla else {
        return Ok(());
    };
    let dir = Scratch::new(&format!("{scenario}-vanilla"))?;
    if !copy_eula(folder, &dir.0)? {
        println!(
            "vanilla not played: Mojang's EULA (https://aka.ms/MinecraftEULA) is not \
             accepted. If you accept it, write eula=true yourself in {}",
            folder.join("eula.txt").display()
        );
        return Ok(());
    }
    println!(
        "EULA accepted in {}: this file is copied into the throwaway vanilla directory",
        folder.join("eula.txt").display()
    );
    let theirs = play("vanilla", Server::vanilla(jar, &dir.0, "adventure", BOTS)?)?;
    println!("- vanilla, + blazerod");
    let (new, known) = compare(&theirs, &ours);
    if !known.is_empty() {
        println!("known gaps, by issue:");
        known.iter().for_each(|line| println!("{line}"));
    }
    println!("new differences:");
    report(&new)
}
