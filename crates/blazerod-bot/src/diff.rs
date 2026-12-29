//! Compares two traces of the same scenario: what a player observes in it.
//!
//! No packet is ignored. Packets are grouped by bot, state, name and designated entity; within each
//! group order matters, except for [`UNORDERED`]: the order between two entities within the same
//! tick is not fixed. Between names, only the order of **first** appearance is compared. What
//! depends on the time of sending is compared by a rule: movements by their trajectory
//! ([`crate::motion`]), time, keep-alives and chunk batches by their invariants ([`crate::rules`]).
//! Every masked or renumbered value is listed here with its reason.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::{gaps, motion, rules};

/// Packets whose relative order is not guaranteed.
const UNORDERED: [(&str, &str); 3] = [
    (
        "level_chunk_with_light",
        "chunks at equal distance, loaded in parallel",
    ),
    ("forget_level_chunk", "vanilla iterates over a hash table"),
    ("light_update", "vanilla iterates over a hash table"),
];

/// Packets whose count follows duration and throughput: only their distinct contents are compared
/// here, and [`crate::rules`] checks their rate.
const REPEATED: [(&str, &str); 4] = [
    ("set_time", "one every 20 ticks"),
    ("keep_alive", "one every 15 s"),
    (
        "chunk_batch_start",
        "batch splitting according to throughput",
    ),
    (
        "chunk_batch_finished",
        "batch splitting according to throughput",
    ),
];

/// Fields drawn at random or read from the clock, masked: (packet, field). An empty packet name
/// applies to all.
const MASKED: [(&str, &str, &str); 4] = [
    ("", "session_id: ", "UUID drawn at random by the server"),
    ("keep_alive", "id: ", "the server time"),
    ("set_time", "game_time: ", "world time, checked by its rate"),
    (
        "chunk_batch_finished",
        "batch_size: ",
        "checked against the chunks of the batch",
    ),
];

/// Fields assigned in arrival order: renumbered by order of appearance, one table per kind, which
/// keeps the link between packets that refer to the same thing.
const NUMBERED: [(&str, &str); 2] = [
    ("entity_id: ", "the server's entity counter"),
    ("teleport_id: ", "each player's teleport counter"),
];

/// Texts specific to each server.
const REPLACED: [(&str, &str, &str); 1] = [(
    "Brand(McString(\"BlazerodMC\"))",
    "Brand(McString(\"vanilla\"))",
    "a modified server does not announce `vanilla` (`docs/ARCHITECTURE.md`)",
)];

/// Lines shown per group, and bytes shown around the first difference.
const SHOWN: usize = 3;
const AROUND: usize = 100;

/// The position of the value following `field`, inside `VarInt(…)` or `Uuid(…)` where applicable.
fn value_after(line: &str, from: usize, field: &str) -> Option<(usize, usize)> {
    let mut start = from + line[from..].find(field)? + field.len();
    for wrapper in ["VarInt(", "VarLong(", "Uuid("] {
        if line[start..].starts_with(wrapper) {
            start += wrapper.len();
        }
    }
    let length = line[start..]
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .unwrap_or(line.len() - start);
    Some((start, start + length))
}

/// Replaces each value following `field` with what `rename` makes of it.
fn rewrite(line: &mut String, field: &str, mut rename: impl FnMut(&str) -> String) {
    let mut from = 0;
    while let Some((start, end)) = value_after(line, from, field) {
        let new = rename(&line[start..end]);
        line.replace_range(start..end, &new);
        from = start + new.len();
    }
}

/// One trace line: `bot state name content [@ms]`.
#[derive(Debug, Clone)]
pub(crate) struct Line {
    pub bot: String,
    pub name: String,
    pub text: String,
    /// Arrival, in milliseconds since entering the game, for time-driven packets.
    pub at: Option<i64>,
    /// `game_time` of `set_time` and `batch_size`, read before being masked.
    pub time: Option<i64>,
    pub size: Option<i64>,
}

fn parse(trace: &str) -> Vec<Line> {
    trace
        .lines()
        .map(|line| {
            let (text, at) = match line.rsplit_once(" @") {
                Some((text, at)) => at.parse().map_or((line, None), |at| (text, Some(at))),
                None => (line, None),
            };
            let mut words = text.split(' ');
            let (bot, _, name) = (words.next(), words.next(), words.next());
            Line {
                bot: bot.unwrap_or_default().to_owned(),
                name: name.unwrap_or_default().to_owned(),
                text: text.to_owned(),
                at,
                time: rules::game_time(text),
                size: rules::batch_size(text),
            }
        })
        .collect()
}

/// Masks and renumbers, over whole lines.
fn normalize(lines: &mut [Line]) {
    let mut tables = HashMap::<String, HashMap<String, usize>>::new();
    let mut number = |table: String, value: &str| {
        let table = tables.entry(table).or_default();
        let next = table.len() + 1;
        format!("#{}", table.entry(value.to_owned()).or_insert(next))
    };
    for line in lines {
        for (from, to, _) in REPLACED {
            line.text = line.text.replace(from, to);
        }
        // `total_ticks` follows the world time: only their difference is compared.
        if line.name == "set_time" {
            let game_time = line.time.unwrap_or_default();
            rewrite(&mut line.text, "total_ticks: ", |total| {
                let total = total.parse::<i64>().unwrap_or_default();
                format!("time{:+}", total - game_time)
            });
        }
        for (name, field, _) in MASKED {
            if name.is_empty() || name == line.name {
                rewrite(&mut line.text, field, |_| "*".into());
            }
        }
        for (field, _) in NUMBERED {
            // Teleports are counted per player, entities for all.
            let table = match field {
                "teleport_id: " => format!("{field}{}", line.bot),
                _ => field.to_owned(),
            };
            rewrite(&mut line.text, field, |id| number(table.clone(), id));
        }
        // The list of `remove_entities`.
        if line.name == "remove_entities" {
            rewrite(&mut line.text, "VarInt(", |id| {
                number(NUMBERED[0].0.into(), id)
            });
        }
    }
}

/// The groups compared line by line, and those of one bot in the order of their first line.
#[derive(Default)]
struct Groups {
    lines: BTreeMap<String, Vec<String>>,
    order: BTreeMap<String, Vec<String>>,
}

fn group(lines: &[Line]) -> Groups {
    let mut groups = Groups::default();
    for line in lines {
        // A bot's end of trace and movements are judged elsewhere.
        if line.name == "end" || motion::MOVEMENT.contains(&line.name.as_str()) {
            continue;
        }
        let words: Vec<&str> = line.text.split(' ').take(3).collect();
        let name = words.join(" ");
        let order = groups.order.entry(line.bot.clone()).or_default();
        if !order.contains(&name) && !UNORDERED.iter().any(|(free, _)| *free == line.name) {
            order.push(name.clone());
        }
        let key = match value_after(&line.text, 0, "entity_id: ") {
            // Renumbered: `#n`.
            Some((start, _)) => {
                let id = line.text[start..].split([',', ')', ' ']).next();
                format!("{name} {}", id.unwrap_or_default())
            }
            None => name,
        };
        groups.lines.entry(key).or_default().push(line.text.clone());
    }
    for (key, lines) in &mut groups.lines {
        let name = key.split(' ').nth(2).unwrap_or_default();
        if UNORDERED.iter().any(|(free, _)| *free == name) {
            lines.sort();
        } else if REPEATED.iter().any(|(repeated, _)| *repeated == name) {
            let distinct: BTreeSet<String> = lines.drain(..).collect();
            lines.extend(distinct);
        }
    }
    groups
}

/// Two lines, cut around their first difference.
fn around(a: Option<&String>, b: Option<&String>) -> Vec<String> {
    let same = a.zip(b).map_or(0, |(a, b)| {
        a.bytes().zip(b.bytes()).take_while(|(a, b)| a == b).count()
    });
    let show = |sign: &str, line: &String| {
        let start = line.floor_char_boundary(same.saturating_sub(AROUND));
        let end = line.floor_char_boundary(same + AROUND);
        let prefix = if start == 0 {
            String::new()
        } else {
            let head: Vec<&str> = line.split(' ').take(3).collect();
            format!("{} … ", head.join(" "))
        };
        format!("  {sign} {prefix}{}", &line[start..end])
    };
    [a.map(|a| show("-", a)), b.map(|b| show("+", b))]
        .into_iter()
        .flatten()
        .collect()
}

/// The differences, empty if the two traces agree. `-` for the first, `+` for the second.
pub fn diff(first: &str, second: &str) -> Vec<String> {
    let (new, known) = compare(first, second);
    [new, known].concat()
}

/// The differences, split between those nothing explains and the [`gaps`] that have an issue. The
/// first trace is the reference.
pub fn compare(first: &str, second: &str) -> (Vec<String>, Vec<String>) {
    let (mut first, mut second) = (parse(first), parse(second));
    normalize(&mut first);
    normalize(&mut second);
    let mut differences = Vec::new();
    let mut known = Vec::new();
    for (sign, lines) in [("-", &first), ("+", &second)] {
        let broken = rules::violations(lines);
        differences.extend(broken.into_iter().map(|broken| format!("{sign} {broken}")));
    }
    differences.extend(rules::compare_clocks(&first, &second));
    let mut held = Vec::new();
    for difference in motion::compare(&first, &second) {
        match gaps::movement(&difference) {
            Some(issue) => held.push((issue, difference)),
            None => differences.push(difference),
        }
    }
    let (first, second) = (group(&first), group(&second));
    let empty = Vec::new();
    let keys: BTreeSet<&String> = first.lines.keys().chain(second.lines.keys()).collect();
    for key in keys {
        let a = first.lines.get(key).unwrap_or(&empty);
        let b = second.lines.get(key).unwrap_or(&empty);
        if a == b {
            continue;
        }
        let name = key.split(' ').nth(2).unwrap_or_default();
        if let Some(issue) = gaps::packets(name, a, b) {
            known.push(format!(
                "#{issue} {key}: {} packets against {}",
                a.len(),
                b.len()
            ));
            continue;
        }
        differences.push(format!("{key}: {} packets against {}", a.len(), b.len()));
        let differing = (0..a.len().max(b.len())).filter(|&i| a.get(i) != b.get(i));
        for i in differing.take(SHOWN) {
            differences.extend(around(a.get(i), b.get(i)));
        }
    }
    // A movement gap needs the missing push of the same entity: without it, the fault is another.
    for (issue, difference) in held {
        let (bot, rest) = difference.split_once(" entity ").unwrap_or_default();
        let entity = rest.split(':').next().unwrap_or_default();
        let push = format!("#{issue} {bot} play set_entity_motion {entity}:");
        if known.iter().any(|line| line.starts_with(&push)) {
            known.push(format!("#{issue} {difference}"));
        } else {
            differences.push(difference);
        }
    }
    for (bot, a) in &first.order {
        let Some(b) = second.order.get(bot) else {
            continue;
        };
        let common = |order: &[String], other: &[String]| -> Vec<String> {
            (order.iter().filter(|g| other.contains(g)).cloned()).collect()
        };
        let (a, b) = (common(a, b), common(b, a));
        if let Some(i) = (0..a.len()).find(|&i| a[i] != b[i]) {
            differences.push(format!(
                "{bot}: different order, `{}` versus `{}` at group {i}",
                a[i], b[i]
            ));
        }
    }
    (differences, known)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: &str = "\
A play login Login(Login { entity_id: 7, max_players: VarInt(20) })
A play player_position PlayerPosition(PlayerPosition { teleport_id: VarInt(7), x: 0.5 })
A play add_entity AddEntity(AddEntity { entity_id: VarInt(8), position: Vec3 { x: 0.5, y: 0.0, z: 0.5 }, x_rot: Angle(0), y_rot: Angle(0), head_y_rot: Angle(0) })
A play remove_entities RemoveEntities(RemoveEntities { entity_ids: List([VarInt(8)]) })
A play level_chunk_with_light x: 1
A play level_chunk_with_light x: 2
A login login_finished LoginFinished { session_id: Uuid(123) }
A configuration custom_payload CustomPayload(Brand(McString(\"BlazerodMC\")))";

    fn chunks_batched(trace: &str) -> String {
        trace
            .replace(
                "A play level_chunk_with_light x: 1",
                "A play chunk_batch_start S\nA play level_chunk_with_light x: 1",
            )
            .replace(
                "A play level_chunk_with_light x: 2",
                "A play level_chunk_with_light x: 2\nA play chunk_batch_finished F { batch_size: VarInt(2) }",
            )
    }

    #[test]
    fn only_the_listed_differences_are_accepted() {
        let first = chunks_batched(FIRST);
        // Other entity numbers, which also holds when one reuses that of a teleport.
        let second = first
            .replace("entity_id: 7", "entity_id: 106")
            .replace("VarInt(8)", "VarInt(7)")
            .replace("teleport_id: VarInt(7)", "teleport_id: VarInt(1)")
            .replace("Uuid(123)", "Uuid(456)")
            .replace("BlazerodMC", "vanilla")
            .replace("x: 1\n", "x: 9\n")
            .replace("x: 2\n", "x: 1\n")
            .replace("x: 9\n", "x: 2\n");
        assert_eq!(diff(&first, &second), Vec::<String>::new());
    }

    #[test]
    fn a_real_difference_is_reported() {
        let first = chunks_batched(FIRST);
        for (from, to) in [
            ("max_players: VarInt(20)", "max_players: VarInt(8)"),
            ("x: 0.5 })", "x: 3.5 })"),
            // The removed entity is not the one that was added.
            ("List([VarInt(8)])", "List([VarInt(7)])"),
            ("level_chunk_with_light x: 2", "level_chunk_with_light x: 3"),
            ("A play add_entity", "A play other"),
        ] {
            let found = diff(&first, &first.replace(from, to));
            assert!(!found.is_empty(), "{to}");
        }
        let order = diff("A play a 1\nA play b 2", "A play b 2\nA play a 1");
        assert!(order[0].contains("different order"), "{order:?}");
    }

    #[test]
    fn two_entities_may_come_in_either_order_but_each_keeps_its_own() {
        let line = |id: u8, value: u8| format!("A play data {{ entity_id: {id}, v: {value} }}\n");
        // `login` sets the numbers.
        let trace = |lines: &[String]| line(1, 0) + &line(2, 0) + &lines.concat();
        let first = trace(&[line(1, 1), line(2, 2), line(1, 3)]);
        let swapped = trace(&[line(2, 2), line(1, 1), line(1, 3)]);
        assert_eq!(diff(&first, &swapped), Vec::<String>::new());
        let reordered = trace(&[line(1, 3), line(2, 2), line(1, 1)]);
        assert!(!diff(&first, &reordered).is_empty());
    }

    #[test]
    fn a_long_line_is_shown_around_the_difference() {
        let line = |end: &str| format!("A play login {}{end}", "x".repeat(1000));
        let shown = diff(&line("a"), &line("b"));
        assert!(
            shown[1].ends_with("xa") && shown[2].ends_with("xb"),
            "{shown:?}"
        );
        assert!(shown[1].len() < 200);
    }
}
