//! The scenarios of `blazerod-bot` on the running binary: each one ends, and reads every
//! packet it receives.

use std::net::SocketAddr;

use crate::common::Server;
use blazerod_bot::{Local, diff, run};

fn play(scenario: &str) -> String {
    // Adventure puts a new player at the world spawn itself, the same from run to run.
    let settings = "online-mode=false\nview-distance=3\ngamemode=adventure";
    let mut server = Server::start(&format!("bot-{scenario}"), settings);
    let address = SocketAddr::from(([127, 0, 0, 1], server.port));
    let trace = run(scenario, Local::new(address).unwrap()).unwrap();
    server.stop();
    assert!(!trace.contains("NOT DECODED"), "{trace}");
    // A real trace holds every timing rule.
    assert_eq!(diff(&trace, &trace), Vec::<String>::new());
    trace
}

fn count(trace: &str, start: &str) -> usize {
    trace.lines().filter(|line| line.starts_with(start)).count()
}

#[test]
fn a_bot_stands() {
    let trace = play("idle");
    assert_eq!(count(&trace, "status status {"), 1);
    assert_eq!(count(&trace, "Alice play login "), 1);
    assert!(count(&trace, "Alice play level_chunk_with_light ") > 20);
    assert_eq!(count(&trace, "Alice play disconnect "), 0);
    defects_that_take_time_to_show_are_caught(&trace);
}

#[test]
fn a_bot_walks_over_several_chunks() {
    let trace = play("walk");
    assert!(count(&trace, "Alice play set_chunk_cache_center ") >= 4);
    assert!(count(&trace, "Alice play forget_level_chunk ") > 0);
    // The server never put it back.
    assert_eq!(count(&trace, "Alice play player_position "), 1);
}

#[test]
fn two_bots_see_each_other() {
    let trace = play("meet");
    assert_eq!(count(&trace, "Alice play add_entity "), 1);
    assert_eq!(count(&trace, "Bob play add_entity "), 1);
    assert!(count(&trace, "Alice play swing_animation ") == 1);
    assert!(count(&trace, "Alice play set_entity_data ") >= 2);
    assert_eq!(count(&trace, "Alice play remove_entities "), 1);
    defects_in_what_two_players_see_are_caught(&trace);
}

#[test]
fn a_bot_watches_another_turn_and_jump() {
    let trace = play("watch");
    // Three directions; the first may come with a position sync, which carries the head.
    assert!(count(&trace, "Alice play rotate_head ") >= 2);
    // In the air, then on the ground again.
    assert!(trace.lines().any(|line| {
        line.starts_with("Alice play entity_position_sync ") && line.contains("on_ground: false")
    }));
    assert_eq!(count(&trace, "Bob play player_position "), 1);
}

#[test]
fn a_bot_turns_and_jumps_without_being_put_back() {
    let trace = play("jump");
    assert_eq!(count(&trace, "Alice play player_position "), 1);
}

#[test]
fn a_bot_comes_back_where_it_left() {
    let trace = play("rejoin");
    let position = |label: &str| {
        let start = format!("{label} play player_position ");
        let line = trace.lines().find(|line| line.starts_with(&start)).unwrap();
        let (_, position) = line.split_once("x: ").unwrap();
        position.split(',').next().unwrap().parse::<f64>().unwrap()
    };
    let walked = position("Alice-2") - position("Alice");
    assert!((walked - 32.0).abs() < 1e-6, "{walked}");
}

/// Rewrites the lines of a trace: `None` removes one.
fn each(trace: &str, change: impl Fn(&str) -> Option<String>) -> String {
    let lines: Vec<String> = trace.lines().filter_map(change).collect();
    lines.join("\n")
}

/// The number after `field`, `VarInt(` included, changed by `by`.
fn add(line: &str, field: &str, by: i64) -> String {
    let Some(at) = line.find(field) else {
        return line.to_owned();
    };
    let mut start = at + field.len();
    if line[start..].starts_with("VarInt(") {
        start += "VarInt(".len();
    }
    let digits = |c: char| c.is_ascii_digit() || c == '-';
    let length = line[start..].find(|c| !digits(c)).unwrap_or(0);
    let Ok(value) = line[start..start + length].parse::<i64>() else {
        return line.to_owned();
    };
    let mut changed = line.to_owned();
    changed.replace_range(start..start + length, &(value + by).to_string());
    changed
}

/// The defect must show, whichever server has it.
fn caught(good: &str, what: &str, bad: &str) {
    assert_ne!(good, bad, "{what}: nothing changed");
    assert!(!diff(good, bad).is_empty(), "{what}: not seen");
}

fn replaced(trace: &str, name: &str, from: &str, to: &str) -> String {
    let name = format!(" play {name} ");
    each(trace, |line| {
        Some(if line.contains(&name) {
            line.replace(from, to)
        } else {
            line.to_owned()
        })
    })
}

fn without(trace: &str, name: &str) -> String {
    let name = format!(" play {name} ");
    each(trace, |line| {
        (!line.contains(&name)).then(|| line.to_owned())
    })
}

fn defects_in_what_two_players_see_are_caught(good: &str) {
    // Other entity numbers are not one.
    let shifted = each(good, |line| {
        let line = add(line, "entity_id: ", 99);
        Some(add(&line, "entity_ids: List([", 99))
    });
    assert_ne!(good, shifted);
    assert_eq!(diff(good, &shifted), Vec::<String>::new());

    for (what, name, from, to) in [
        (
            "metadata",
            "set_entity_data",
            "values: [(",
            "values: [(99, Byte(0)), (",
        ),
        ("entry position", "player_position", "x: 0.5", "x: 1.5"),
        ("where the other enters", "add_entity", "x: 0.5", "x: 1.5"),
        ("chunk content", "level_chunk_with_light", "hash ", "hash 0"),
        (
            "batch size",
            "chunk_batch_finished",
            "batch_size: VarInt(",
            "batch_size: VarInt(1",
        ),
        ("world time", "set_time", "game_time: ", "game_time: 1000"),
    ] {
        caught(good, what, &replaced(good, name, from, to));
    }
    for name in ["set_held_slot", "swing_animation", "chunk_batch_start"] {
        caught(good, name, &without(good, name));
    }
    let extra = good.replacen(
        " play set_held_slot ",
        " play other 1\nAlice play set_held_slot ",
        1,
    );
    caught(good, "extra packet", &extra);
    // The end of a batch before its chunks.
    let mut lines: Vec<&str> = good.lines().collect();
    let first = |what: &str| lines.iter().position(|l| l.contains(what)).unwrap();
    let (start, finished) = (
        first(" chunk_batch_start "),
        first(" chunk_batch_finished "),
    );
    let moved = lines.remove(finished);
    lines.insert(start + 1, moved);
    caught(good, "batch order", &lines.join("\n"));
}

fn defects_that_take_time_to_show_are_caught(good: &str) {
    assert!(count(good, "Alice play keep_alive ") >= 1);
    caught(good, "no keep-alive", &without(good, "keep_alive"));
    let once = std::cell::Cell::new(0);
    let stopped = each(good, |line| {
        let time = line.contains(" play set_time ");
        once.set(once.get() + usize::from(time));
        (!time || once.get() == 1).then(|| line.to_owned())
    });
    caught(good, "the time stops", &stopped);
}

#[test]
fn a_bot_that_keeps_jumping_is_not_taken_for_a_flyer() {
    let trace = play("hop");
    assert_eq!(count(&trace, "Alice play disconnect "), 0);
    // Never put back either.
    assert_eq!(count(&trace, "Alice play player_position "), 1);
}
