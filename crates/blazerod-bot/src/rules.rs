//! What depends on the time of sending is checked on each trace through its invariants: time,
//! keep-alives and chunk batches. The tolerances are written here.

use std::collections::{BTreeMap, BTreeSet};

use blazerod_data::EntityType;
use blazerod_protocol::play::entity::EntityKind;

use crate::diff::Line;

/// `MinecraftServer.tickServer` sends the time every 20 ticks, and the world time advances by one
/// per tick: 20 from one send to the next, whatever the machine load.
const TIME_EVERY: i64 = 20;
/// Allowed lead of the time over the clock: the lag that a server catches up. A slow server stays
/// behind it and triggers nothing.
const CLOCK_SLACK: i64 = 60;
/// With no time received for this long at the end of the trace, the tick is stopped. Ten periods: a
/// saturated machine has shown close to five.
const TIME_SILENCE: i64 = 10_000;
/// `keepConnectionAlive`: one every 15 s, within 2 s.
const KEEP_ALIVE_EVERY: i64 = 15_000;
const KEEP_ALIVE_SLACK: i64 = 2000;
/// Allowed difference between the entry times of the two servers: each has just created its world,
/// and the bot joins as soon as it is ready (10 s).
const ENTRY_SLACK: i64 = 200;

/// The `game_time` of a `set_time` line not yet masked.
pub(crate) fn game_time(text: &str) -> Option<i64> {
    let (_, rest) = text.split_once("game_time: ")?;
    rest.split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

pub(crate) fn batch_size(text: &str) -> Option<i64> {
    let (_, rest) = text.split_once("batch_size: VarInt(")?;
    rest.split(')').next()?.parse().ok()
}

/// What a trace keeps for the time: (`game_time`, arrival).
fn clock<'a>(lines: impl Iterator<Item = &'a Line>) -> Vec<(i64, i64)> {
    lines
        .filter(|line| line.name == "set_time")
        .filter_map(|line| Some((line.time?, line.at?)))
        .collect()
}

fn by_bot(lines: &[Line]) -> BTreeMap<&str, Vec<&Line>> {
    let mut bots = BTreeMap::<&str, Vec<&Line>>::new();
    for line in lines {
        bots.entry(&line.bot).or_default().push(line);
    }
    bots
}

/// Every chunk is in a batch, and `batch_size` is their count.
fn batches(lines: &[&Line]) -> Option<String> {
    let mut open = None;
    for line in lines {
        match line.name.as_str() {
            "chunk_batch_start" => {
                if open.replace(0).is_some() {
                    return Some("batch opened twice".into());
                }
            }
            "level_chunk_with_light" => match &mut open {
                Some(count) => *count += 1,
                None => return Some("chunk outside a batch".into()),
            },
            "chunk_batch_finished" => {
                let Some(count) = open.take() else {
                    return Some("end of a batch never started".into());
                };
                if line.size != Some(count) {
                    return Some(format!(
                        "batch of {count} chunks announced as {:?}",
                        line.size
                    ));
                }
            }
            _ => {}
        }
    }
    open.map(|_| "last batch never finished".into())
}

/// The time arrives, advances by 20 ticks at each send, and no faster than the clock.
fn time(lines: &[&Line], end: Option<i64>) -> Option<String> {
    let clock = clock(lines.iter().copied());
    let Some(&(first_time, _)) = clock.first() else {
        return end.map(|_| "no time received".into());
    };
    for (i, pair) in clock.windows(2).enumerate() {
        let ticks = pair[1].0 - pair[0].0;
        // The first send is the one on entry, at any point of the period.
        let expected = if i == 0 { 0 } else { TIME_EVERY };
        if !(expected..=TIME_EVERY).contains(&ticks) {
            return Some(format!(
                "time advanced by {ticks} ticks from one send to the next"
            ));
        }
        let (passed, elapsed) = (pair[1].0 - first_time, pair[1].1 / 50);
        if passed > elapsed + CLOCK_SLACK {
            return Some(format!(
                "{passed} ticks of time for {elapsed} ticks elapsed"
            ));
        }
    }
    let silence = end? - clock.last()?.1;
    (silence > TIME_SILENCE).then(|| format!("no time for the last {silence} ms"))
}

/// The values following `field`, including `VarInt(` or `Uuid(`.
fn values<'a>(text: &'a str, field: &'a str) -> impl Iterator<Item = &'a str> {
    text.split(field).skip(1).filter_map(|rest| {
        let rest = rest
            .trim_start_matches("VarInt(")
            .trim_start_matches("Uuid(");
        rest.split([',', ')', ' ']).next()
    })
}

/// What the client expects: an entity is only referred to after it appears, and a player only
/// appears once announced in the list (`PlayerList.placeNewPlayer`, `ServerEntity
/// .sendPairingData`). Without `login`, the trace does not say who the bot is.
fn appearances(lines: &[&Line]) -> Option<String> {
    let login = lines.iter().find(|l| l.name == "login")?;
    let mut known: BTreeSet<&str> = values(&login.text, "entity_id: ").collect();
    let mut listed = BTreeSet::new();
    let player = EntityType::from_name("minecraft:player")?;
    let player = format!("kind: {:?},", EntityKind(player));
    for line in lines {
        match line.name.as_str() {
            "add_entity" => {
                let uuid = values(&line.text, "uuid: ").next()?;
                if line.text.contains(&player) && !listed.contains(uuid) {
                    return Some("player appeared before its list entry".into());
                }
                known.extend(values(&line.text, "entity_id: "));
            }
            "player_info_update" => {
                // The first bit of `actions` adds the player to the list.
                let adds = values(&line.text, "actions: ")
                    .next()
                    .and_then(|a| a.parse::<u8>().ok())
                    .is_some_and(|a| a & 1 != 0);
                if adds {
                    listed.extend(values(&line.text, "id: "));
                }
            }
            "remove_entities" => {
                for id in line.text.split("VarInt(").skip(1) {
                    known.remove(id.split(')').next().unwrap_or_default());
                }
            }
            name => {
                for id in values(&line.text, "entity_id: ") {
                    if !known.contains(id) {
                        return Some(format!(
                            "{name} of an entity that has not appeared yet: {id}"
                        ));
                    }
                }
            }
        }
    }
    None
}

/// A keep-alive every 15 s since entering the game.
fn keep_alives(lines: &[&Line], end: Option<i64>) -> Option<String> {
    let mut last = 0;
    for at in lines
        .iter()
        .filter(|l| l.name == "keep_alive")
        .filter_map(|l| l.at)
    {
        let gap = at - last;
        if (gap - KEEP_ALIVE_EVERY).abs() > KEEP_ALIVE_SLACK {
            return Some(format!("keep-alive after {gap} ms"));
        }
        last = at;
    }
    let silence = end? - last;
    (silence > KEEP_ALIVE_EVERY + KEEP_ALIVE_SLACK)
        .then(|| format!("no keep-alive for {silence} ms"))
}

/// The invariants that a trace does not satisfy.
pub(crate) fn violations(lines: &[Line]) -> Vec<String> {
    let mut violations = Vec::new();
    for (bot, lines) in by_bot(lines) {
        let end = lines.iter().find(|l| l.name == "end").and_then(|l| l.at);
        let broken = [
            batches(&lines),
            time(&lines, end),
            keep_alives(&lines, end),
            appearances(&lines),
        ];
        violations.extend(broken.into_iter().flatten().map(|b| format!("{bot}: {b}")));
    }
    violations
}

/// The entry time of each bot, to within [`ENTRY_SLACK`].
pub(crate) fn compare_clocks(first: &[Line], second: &[Line]) -> Vec<String> {
    let second = by_bot(second);
    by_bot(first)
        .into_iter()
        .filter_map(|(bot, lines)| {
            let a = clock(lines.into_iter()).first()?.0;
            let b = clock(second.get(bot)?.iter().copied()).first()?.0;
            ((a - b).abs() > ENTRY_SLACK).then(|| format!("{bot}: entry time {a} versus {b}"))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::diff;

    /// What the comparison of `trace` with itself says: the rules alone.
    fn broken(trace: &str) -> String {
        diff(trace, trace).join("\n")
    }

    fn timed(times: &[(i64, i64)], end: i64) -> String {
        let mut trace = String::new();
        for (game_time, at) in times {
            trace += &format!("A play set_time S {{ game_time: {game_time} }} @{at}\n");
        }
        trace + &format!("A play end - @{end}\n")
    }

    #[test]
    fn a_slow_server_keeps_the_time_but_a_wrong_or_missing_one_is_seen() {
        // Seven times too slow: nothing to report.
        let slow = timed(&[(5, 0), (12, 2400), (32, 9400), (52, 16_400)], 17_000);
        assert_eq!(broken(&slow), "");
        for (what, trace) in [
            ("no time received", timed(&[], 1000)),
            ("19 ticks", timed(&[(5, 0), (25, 1000), (44, 2000)], 3000)),
            ("40 ticks", timed(&[(5, 0), (25, 1000), (65, 2000)], 3000)),
            ("0 ticks", timed(&[(5, 0), (25, 1000), (25, 2000)], 3000)),
            ("last", timed(&[(5, 0), (25, 1000)], 12_000)),
            (
                "elapsed",
                timed(
                    &[
                        (0, 0),
                        (20, 200),
                        (40, 400),
                        (60, 600),
                        (80, 800),
                        (100, 1000),
                    ],
                    1000,
                ),
            ),
        ] {
            assert!(broken(&trace).contains(what), "{what}: {}", broken(&trace));
        }
    }

    #[test]
    fn an_entity_is_named_after_it_appears_and_a_player_after_it_is_listed() {
        let kind = blazerod_data::EntityType::from_name("minecraft:player").unwrap();
        let login = "A play login L { entity_id: VarInt(1) }\n";
        let own = "A play set_entity_data D { entity_id: VarInt(1) }\n";
        let info = "A play player_info_update P { actions: 255, players: [I { id: Uuid(7) }] }\n";
        let add = format!(
            "A play add_entity A {{ entity_id: VarInt(2), uuid: Uuid(7), kind: EntityKind({kind:?}), x }}\n"
        );
        let data = "A play update_attributes U { entity_id: VarInt(2) }\n";
        let good = [login, own, info, &add, data].concat();
        assert_eq!(broken(&good), "");
        let early = [login, own, info, data, &add].concat();
        assert!(broken(&early).contains("not appeared yet"), "{early}");
        let late = [login, own, &add, info, data].concat();
        assert!(broken(&late).contains("before its list entry"), "{late}");
    }
}
