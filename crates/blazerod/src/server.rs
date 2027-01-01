//! The running server: console, signals, watchdog and the loop until it stops.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{self, BufRead};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, SyncSender};

use crate::config::Config;
use crate::lists::Lists;
use crate::network::rcon::Rcon;
use crate::players::{self, Players};
use crate::signals::{self, Shutdown};
use crate::tick::{Host, System, TickLoop};
use crate::world::World;
use crate::{journal, network, report, watchdog};

/// Lines read ahead of the tick. Beyond, standard input waits, where vanilla's queue grows.
const CONSOLE_BACKLOG: usize = 1024;

/// Runs until `stop` is typed, a signal arrives or the tick loop panics, and returns
/// the exit status. `tick_work` is called by every tick that is not paused.
pub fn run(
    config: &Config,
    dir: &Path,
    port: Option<i32>,
    world: &World,
    // Vanilla's level id: `--world` or `level-name` as given.
    level_id: &str,
    lists: Lists,
    mut tick_work: impl FnMut(),
) -> io::Result<u8> {
    // This thread runs the ticks: vanilla's `MinecraftServer.spin`.
    journal::name_thread("Server thread");
    let shutdown = Arc::new(Shutdown::default());
    signals::listen(shutdown.clone())?;
    let console = read_console()?;
    let host = System::new();
    let port = port.unwrap_or(config.server_port);
    let services = lists.services();
    let (gate, mut players) = players::open(config, world, lists)?;
    // Dropping it closes the listener and every connection.
    let Some(network) = network::start(&host, config, dir, &world.dir.icon_file(), port, gate)?
    else {
        host.info("Stopping server");
        return Ok(0);
    };
    let mut ticks = TickLoop::new(host, config.pause_when_empty_seconds);
    let heartbeat = ticks.heartbeat();
    watchdog::spawn(
        host,
        heartbeat.clone(),
        shutdown.clone(),
        config.max_tick_time,
        dir.to_owned(),
    )?;

    if let Some(players) = &mut players {
        players.report_failures_in(dir);
        players.game.rules.server_data = network.list().server_data();
        let keys = network.list().sessions.keys_read();
        players.game.follow_profile_keys(keys);
        let _ = services.set(network.list().sessions.clone());
    }
    let query = config.enable_query.then(|| {
        host.info("Starting GS4 status listener");
        network::query::start(config, level_id, port)
    });
    let query = query.flatten();
    let rcon = config.enable_rcon.then(|| {
        host.info("Starting remote control listener");
        network::rcon::start(config)
    });
    let rcon = rcon.flatten();
    host.info("Server started. Type \"stop\" to stop.");
    let players = RefCell::new(players);
    let mut locating = Locating::new();
    let outcome = journal::catch(|| {
        while !shutdown.requested() {
            let before = |paused| {
                network.tick();
                if !paused {
                    tick_work();
                }
            };
            let inform = config.broadcast_console_to_ops;
            let sprinting = set_pace(&mut ticks, &players, &host, inform);
            let started = host.now();
            turn(&mut ticks, &players, before, |mut players| {
                if let Some(players) = players.as_deref_mut()
                    && let Some((online, sample)) = players.status()
                {
                    let secure = players.game.enforces_secure_profile();
                    network.list().publish(online, sample, secure);
                    if let Some(query) = &query {
                        query.set_players(players.names());
                    }
                }
                let inform = config.broadcast_console_to_ops;
                run_console(&host, players.as_deref_mut(), inform, &console, &shutdown);
                if let Some(players) = players.as_deref_mut() {
                    answer_locates(&host, players, &mut locating);
                }
                // `/stop` typed by a player.
                if players
                    .as_deref_mut()
                    .is_some_and(|p| p.game.take_stop_request())
                {
                    shutdown.request();
                }
                if let Some(rcon) = &rcon {
                    let inform = config.broadcast_rcon_to_ops;
                    run_rcon(&host, players, inform, rcon, &shutdown, &mut locating);
                }
            });
            if sprinting && let Some(players) = players.borrow_mut().as_mut() {
                players.game.sprinted(host.now() - started);
            }
        }
    });
    if let Err(panic) = outcome {
        let (newline, trace) = (journal::END_OF_LINE, journal::lines(&panic));
        host.error(&format!(
            "Encountered an unexpected exception{newline}{trace}"
        ));
        let saved = report::save(
            dir,
            "Exception in server tick loop",
            &panic,
            &heartbeat.times,
        );
        report::announce(&host, saved);
    }
    host.info("Stopping server");
    if let Some(players) = players.into_inner() {
        host.info("Saving players");
        players.close();
    }
    drop(network);
    // Before RCON is joined: a client which waits for a search only stops once its way to
    // be answered is gone.
    drop(locating);
    drop(rcon);
    drop(query);
    Ok(shutdown.status())
}

/// Gives the loop the pace which the game asks, and the game the times of the last ticks.
/// Whether the coming tick is one of a sprint.
fn set_pace<H: Host>(
    ticks: &mut TickLoop<H>,
    players: &RefCell<Option<Players>>,
    host: &impl Host,
    inform_ops: bool,
) -> bool {
    let mut players = players.borrow_mut();
    let Some(players) = players.as_mut() else {
        return false;
    };
    let (average, percentiles) = ticks.times();
    players.game.set_tick_times(average, percentiles);
    let (pace, report) = players.game.pace();
    if let Some(ran) = report {
        for line in players.game.report_sprint(ran, inform_ops).lines {
            host.info(&line);
        }
    }
    ticks.set_pace(pace.nanos_per_tick, pace.tick_rate);
    pace.sprinting
}

/// One turn of the loop. What arrived is taken first, so that the tick answers it; `before`
/// is told whether the server is paused, and `after` runs once the players have been sent to.
pub(crate) fn turn<H: Host>(
    ticks: &mut TickLoop<H>,
    players: &RefCell<Option<Players>>,
    before: impl FnOnce(bool),
    after: impl FnOnce(Option<&mut Players>),
) {
    let receive = || players.borrow_mut().as_mut().map_or(0, Players::receive);
    ticks.run_once(receive, |paused, autosave| {
        before(paused);
        if let Some(players) = players.borrow_mut().as_mut() {
            if !paused {
                players.tick();
            }
            players.flush();
            if autosave {
                log::debug!("Autosave started");
                players.save();
                log::debug!("Autosave finished");
            }
        }
        after(players.borrow_mut().as_mut());
    });
}

/// Reads stdin on a thread that is never joined, so a pending read cannot delay the exit.
fn read_console() -> io::Result<Receiver<String>> {
    let (sender, receiver) = mpsc::sync_channel(CONSOLE_BACKLOG);
    std::thread::Builder::new()
        .name("Server console handler".to_owned())
        .spawn(move || {
            let mut input = io::stdin().lock();
            let mut line = Vec::new();
            loop {
                line.clear();
                match input.read_until(b'\n', &mut line) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(error) => {
                        let newline = journal::END_OF_LINE;
                        log::error!("Exception handling console input{newline}{error}");
                        break;
                    }
                }
                // Invalid UTF-8 is replaced, as Java's reader does.
                let text = String::from_utf8_lossy(&line);
                if sender
                    .send(text.trim_end_matches(['\r', '\n']).to_owned())
                    .is_err()
                {
                    break;
                }
            }
        })?;
    Ok(receiver)
}

/// Lines typed since the last tick.
fn run_console(
    host: &impl Host,
    mut players: Option<&mut Players>,
    inform_ops: bool,
    console: &Receiver<String>,
    shutdown: &Shutdown,
) {
    // No more than a backlog, or a fast typist would keep the tick here.
    for line in console.try_iter().take(CONSOLE_BACKLOG) {
        match players.as_deref_mut() {
            Some(players) => {
                let output = players.run_console(&line, inform_ops);
                output.lines.iter().for_each(|line| host.info(line));
                if output.stop {
                    shutdown.request();
                }
            }
            // A world which cannot be entered has no players: only `stop` is of use.
            None if line.strip_prefix('/').unwrap_or(&line) == "stop" => {
                host.info("System chat: Stopping the server");
                shutdown.request();
            }
            None => host.info(NO_WORLD),
        }
    }
}

/// The RCON commands which wait for a search, by its number.
type Locating = HashMap<u64, SyncSender<String>>;

/// What the searches of `/locate` found: to the log, and to the RCON client which asked.
fn answer_locates(host: &impl Host, players: &mut Players, locating: &mut Locating) {
    for output in players.located() {
        output.lines.iter().for_each(|line| host.info(line));
        let waiting = output.later.and_then(|request| locating.remove(&request));
        if let (Some(sender), Some(reply)) = (waiting, output.reply) {
            let _ = sender.send(reply);
        }
    }
}

const NO_WORLD: &str = "Only \"stop\" is available without a world to enter.";

/// The commands RCON received since the last tick, run as the console's are.
fn run_rcon(
    host: &impl Host,
    mut players: Option<&mut Players>,
    inform_ops: bool,
    rcon: &Rcon,
    shutdown: &Shutdown,
    locating: &mut Locating,
) {
    for command in rcon.commands() {
        let mut later = None;
        let (reply, stop) = match players.as_deref_mut() {
            Some(players) => {
                let output = players.run_rcon(&command.line, inform_ops);
                output.lines.iter().for_each(|line| host.info(line));
                later = output.later;
                (output.reply.unwrap_or_default(), output.stop)
            }
            None if command.line.strip_prefix('/').unwrap_or(&command.line) == "stop" => {
                ("Stopping the server".to_owned(), true)
            }
            None => (NO_WORLD.to_owned(), false),
        };
        if stop {
            shutdown.request();
        }
        match later {
            Some(request) => {
                locating.insert(request, command.reply);
            }
            // A client which left no longer waits for it.
            None => {
                let _ = command.reply.send(reply);
            }
        }
    }
}

#[cfg(test)]
mod tests;
