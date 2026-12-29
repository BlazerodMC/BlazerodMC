//! Many bots at once, to load a server. Without a trace, a bot only decodes the packets it responds
//! to.

use std::collections::BTreeMap;
use std::fmt;
use std::thread;
use std::time::{Duration, Instant};

use blazerod_protocol::play::serverbound::{
    ClientTickEnd, Input, MovePlayerPos, MovementFlags, PlayerInput,
};
use blazerod_protocol::play::{Serverbound, Vec3};

use crate::client::{Stats, TICK};
use crate::{Bot, Local, Result};

/// A one-way walk of 16 blocks at 0.2 block per tick.
const LEG: u32 = 80;

#[derive(Debug, Default)]
pub struct Summary {
    /// The bots that made it into the world.
    pub connected: usize,
    /// The reason for each bot that did not stay to the end.
    pub lost: Vec<String>,
    pub chunks: usize,
    pub keep_alives: usize,
    pub pings: Vec<Duration>,
    pub unanswered: usize,
    pub corrections: usize,
    /// The longest gap between two `set_time` received by a bot (one per second expected).
    pub time_gap: Duration,
}

/// Beyond this, the tick is considered stalled.
const STALL: Duration = Duration::from_secs(3);

impl Summary {
    /// What failed: lost bots, unanswered pings, time no longer arriving.
    pub fn failures(&self) -> Vec<String> {
        let mut failures = Vec::new();
        if !self.lost.is_empty() {
            failures.push(format!("bots lost: {}", self.lost.len()));
        }
        if self.unanswered > 0 {
            failures.push(format!("unanswered pings: {}", self.unanswered));
        }
        if self.time_gap >= STALL {
            let gap = self.time_gap.as_secs_f64();
            failures.push(format!("world time missing for {gap:.1} s"));
        }
        failures
    }

    /// Adds what a bot experienced.
    fn add(&mut self, outcome: Result<Outcome>) {
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(reason) => return self.lost.push(reason),
        };
        let stats = outcome.stats;
        self.connected += usize::from(outcome.loaded);
        self.chunks += stats.chunks;
        self.keep_alives += stats.keep_alives;
        self.corrections += stats.corrections;
        self.time_gap = self.time_gap.max(stats.silence);
        self.unanswered += outcome.pinged.saturating_sub(stats.pings.len());
        self.pings.extend(stats.pings);
        self.lost.extend(outcome.end.err());
    }
}

struct Outcome {
    stats: Stats,
    loaded: bool,
    pinged: usize,
    end: Result,
}

impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let mut pings = self.pings.clone();
        pings.sort();
        let at = |percent: usize| {
            let index = (pings.len().saturating_sub(1)) * percent / 100;
            pings.get(index).map_or(0.0, |p| p.as_secs_f64() * 1000.0)
        };
        writeln!(f, "bots joined: {}", self.connected)?;
        writeln!(f, "disconnects: {}", self.lost.len())?;
        let mut reasons = BTreeMap::new();
        for reason in &self.lost {
            *reasons.entry(reason).or_insert(0) += 1;
        }
        for (reason, count) in reasons {
            let bots = if count > 1 { "bots" } else { "bot" };
            writeln!(f, "  {count} {bots}: {reason}")?;
        }
        writeln!(f, "chunks received: {}", self.chunks)?;
        writeln!(f, "keep-alives answered: {}", self.keep_alives)?;
        writeln!(f, "unanswered ping: {}", self.unanswered)?;
        writeln!(f, "positions imposed by the server: {}", self.corrections)?;
        writeln!(
            f,
            "longest gap between two time sends (1 s expected): {:.1} s",
            self.time_gap.as_secs_f64()
        )?;
        write!(
            f,
            "ping latency, without waiting for the tick ({} measurements): p50 {:.1} ms, p95 {:.1} ms, max {:.1} ms",
            pings.len(),
            at(50),
            at(95),
            at(100)
        )
    }
}

/// A bot: it joins, then walks back and forth until `until`.
fn live(bot: &mut Bot, until: Instant, pinged: &mut usize) -> Result {
    // The last second lets the responses come back.
    let last_ping = until - Duration::from_secs(1).min(until - Instant::now());
    let mut ticks: u32 = 0;
    let mut start = None;
    let mut corrections = 0;
    let mut next = Instant::now();
    while next < until {
        next += TICK;
        // Packets are handled once per tick, as by a client. Answering a teleport at once can put
        // the answer before vanilla's first tick of the player, which refuses it and teleports
        // again, without end.
        thread::sleep(next.saturating_duration_since(Instant::now()));
        bot.pump(Instant::now())?;
        // Walks again from where the server puts it, as a client does.
        if bot.stats.corrections != corrections {
            corrections = bot.stats.corrections;
            (start, ticks) = (None, 0);
        }
        if let (true, Some(position)) = (bot.loaded, bot.position) {
            let from: Vec3 = *start.get_or_insert(position);
            ticks += 1;
            let step = ticks % (2 * LEG);
            let out = step.min(2 * LEG - step);
            // The key changes at both ends of the walk, as on a client.
            if ticks == 1 || step.is_multiple_of(LEG) {
                let input = Input {
                    left: step < LEG,
                    right: step >= LEG,
                    ..Input::default()
                };
                bot.play(Serverbound::PlayerInput(PlayerInput { input }))?;
            }
            bot.play(Serverbound::MovePlayerPos(MovePlayerPos {
                position: Vec3 {
                    x: from.x + f64::from(out) * 0.2,
                    ..from
                },
                flags: MovementFlags {
                    on_ground: true,
                    horizontal_collision: false,
                },
            }))?;
            bot.play(Serverbound::ClientTickEnd(ClientTickEnd {}))?;
            if ticks % 20 == 1 && next < last_ping {
                bot.ping()?;
                *pinged += 1;
            }
        }
    }
    if !bot.loaded {
        return Err("never joined the world".into());
    }
    if bot.played() > Duration::from_secs(17) && bot.stats.keep_alives == 0 {
        return Err("no keep-alive in 17 s".into());
    }
    bot.stats.silence = bot.silence();
    bot.leave()
}

/// `count` bots for `duration`, each on its own thread, which sleeps most of the time.
pub fn load(address: Local, count: usize, duration: Duration) -> Summary {
    let until = Instant::now() + duration;
    let bot = |index: usize| {
        let name = format!("Bot{index}");
        let mut bot = Bot::join(address, &name, false)?;
        let mut pinged = 0;
        let end = live(&mut bot, until, &mut pinged);
        Ok(Outcome {
            stats: std::mem::take(&mut bot.stats),
            loaded: bot.loaded,
            pinged,
            end,
        })
    };
    let mut summary = Summary::default();
    thread::scope(|scope| {
        let bots: Vec<_> = (0..count)
            .map(|index| {
                // Staggered, like real players.
                thread::sleep(Duration::from_millis(20));
                thread::Builder::new()
                    .stack_size(256 * 1024)
                    .spawn_scoped(scope, move || bot(index))
            })
            .collect();
        for handle in bots {
            summary.add(
                handle
                    .map_err(|e| e.to_string())
                    .and_then(|h| h.join().map_err(|_| "bot panicked".to_owned())?),
            );
        }
    });
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_ping_or_a_late_time_is_a_failure() {
        assert!(Summary::default().failures().is_empty());
        let unanswered = Summary {
            unanswered: 1,
            ..Summary::default()
        };
        let stalled = Summary {
            time_gap: STALL,
            ..Summary::default()
        };
        assert_eq!(unanswered.failures(), ["unanswered pings: 1"]);
        assert_eq!(stalled.failures(), ["world time missing for 3.0 s"]);
    }

    #[test]
    fn a_bot_turned_away_did_not_join_and_equal_reasons_are_grouped() {
        let mut summary = Summary::default();
        let full = "kicked: multiplayer.disconnect.server_full";
        summary.add(Err(full.into()));
        summary.add(Ok(Outcome {
            stats: Stats::default(),
            loaded: false,
            pinged: 0,
            end: Err(full.into()),
        }));
        assert_eq!(summary.connected, 0);
        assert!(
            summary
                .to_string()
                .contains(&format!("\n  2 bots: {full}\n"))
        );
        assert_eq!(summary.failures(), ["bots lost: 2"]);
    }
}
