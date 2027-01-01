//! `rotated`, `facing`, `align`, `anchored` and `in`: where each leaves the source, seen by
//! where it sends a creature.

use blazerod_protocol::play::Clientbound;
use blazerod_text::english_message;

use crate::game::movement::tests::{arrive, world};
use crate::game::{Game, Out};
use blazerod_world::save::GameType;

/// A pig far from who it is measured against, and a cow which looks west and down.
fn scene() -> Game {
    let (mut game, _) = world(GameType::Creative, &[]);
    run(&mut game, "summon pig 8 -60 8 {NoAI:1b}");
    run(&mut game, "summon cow 3 -60 3 {NoAI:1b,Rotation:[90f,30f]}");
    game.tick();
    game
}

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, false).lines
}

/// Where the pig is after `execute <steps> run tp @e[type=pig] <to>`, to a hundredth.
fn sent(steps: &str, to: &str) -> [f64; 3] {
    let mut game = scene();
    let line = format!("execute {steps} run tp @e[type=pig] {to}");
    let said = run(&mut game, &line);
    let pig = game.mobs().iter();
    let pig = pig.filter(|mob| mob.species.kind == blazerod_data::EntityType::PIG);
    let at = pig.map(|pig| pig.position).next();
    let at = at.unwrap_or_else(|| panic!("{line}: {said:?}"));
    at.map(|c| (c * 100.0).round() / 100.0)
}

/// Written with decimals: a whole number is the middle of its block.
const HERE: &str = "positioned 0.0 -60 0.0";
const COW: &str = "@e[type=cow]";

/// The console looks south; `^ ^ ^2` is two blocks ahead of the source.
#[test]
fn rotated_turns_the_source() {
    let ahead = "^ ^ ^2";
    let turned = |steps: &str| sent(&format!("{HERE} {steps}"), ahead);
    assert_eq!(turned("rotated 90 0"), [-2.0, -60.0, 0.0]);
    assert_eq!(turned("rotated 180 0"), [0.0, -60.0, -2.0]);
    assert_eq!(turned("rotated 0 -90"), [0.0, -58.0, 0.0]);
    // Relative to how the source looks by then.
    assert_eq!(turned("rotated 90 0 rotated ~90 ~"), [0.0, -60.0, -2.0]);
    let cow = turned(&format!("rotated as {COW}"));
    assert_eq!(cow, [-1.73, -61.0, 0.0]);
}

#[test]
fn facing_looks_at_a_point_or_at_each_target() {
    let step = |steps: &str| sent(&format!("{HERE} {steps}"), "^ ^ ^2");
    assert_eq!(step("facing 0.0 -60 -10.0"), [0.0, -60.0, -2.0]);
    assert_eq!(step("facing 0.0 0 0.0"), [0.0, -58.0, 0.0]);
    // The cow at 3.5 -60 3.5: its feet are level, its eyes above.
    let feet = step(&format!("facing entity {COW} feet"));
    assert_eq!(feet, [1.41, -60.0, 1.41]);
    let eyes = step(&format!("facing entity {COW} eyes"));
    assert!(eyes[1] > -59.6 && eyes[0] < 1.41, "{eyes:?}");
}

#[test]
fn align_floors_the_axes_named() {
    let from = "positioned 1.5 -59.5 2.5";
    let aligned = |axes: &str| sent(&format!("{from} align {axes}"), "~ ~ ~");
    assert_eq!(aligned("x"), [1.0, -59.5, 2.5]);
    assert_eq!(aligned("y"), [1.5, -60.0, 2.5]);
    assert_eq!(aligned("zx"), [1.0, -59.5, 2.0]);
    for wrong in ["xx", "w", "xya"] {
        let mut game = scene();
        let said = run(&mut game, &format!("execute align {wrong} run say hi"));
        let message = english_message("arguments.swizzle.invalid", &[]);
        assert!(said[0].contains(&message), "{wrong}: {said:?}");
    }
}

/// The eyes are what `^` and `facing` count from; `~` counts from the feet still, and
/// `positioned` goes back to them.
#[test]
fn anchored_counts_from_the_eyes_of_who_it_runs_as() {
    let start = format!("as {COW} at @s anchored eyes");
    let ahead = sent(&format!("{start} rotated 0 0"), "^ ^ ^2");
    assert!(ahead[1] > -59.0 && ahead[1] < -58.0, "{ahead:?}");
    assert_eq!([ahead[0], ahead[2]], [3.5, 5.5]);
    assert_eq!(sent(&start, "~ ~ ~"), [3.5, -60.0, 3.5]);
    let back = sent(&format!("{start} anchored feet rotated 0 0"), "^ ^ ^2");
    assert_eq!(back, [3.5, -60.0, 5.5]);
    let moved = sent(&format!("{start} positioned ~ ~ ~ rotated 0 0"), "^ ^ ^2");
    assert_eq!(moved, [3.5, -60.0, 5.5]);
    // Level with its own eyes: straight ahead, not upwards.
    let facing = sent(
        &format!("{start} facing entity @s eyes rotated as @s"),
        "~ ~ ~",
    );
    assert_eq!(facing, [3.5, -60.0, 3.5]);
    // Who has no eyes to count from, the console, counts from where it stands.
    let none = sent(&format!("{HERE} anchored eyes"), "^ ^ ^2");
    assert_eq!(none, [0.0, -60.0, 2.0]);
}

#[test]
fn in_takes_no_dimension_which_is_not_open() {
    assert_eq!(
        sent(&format!("{HERE} in overworld"), "~ ~ ~"),
        [0.0, -60.0, 0.0]
    );
    let mut game = scene();
    let line = "execute in the_end run say hi";
    let invalid = english_message("argument.dimension.invalid", &["minecraft:the_end"]);
    assert_eq!(run(&mut game, line), [format!("System chat: {invalid}")]);
    // Nothing opens the nether of this one.
    let line = "execute in the_nether run say hi";
    let closed = "System chat: The Nether is not open on this server yet";
    assert_eq!(run(&mut game, line), [closed]);
}

/// Anchored at the eyes, `facing` looks from them.
#[test]
fn facing_counts_from_the_anchor() {
    let start = format!("as {COW} at @s anchored eyes");
    // A point level with the feet of the cow: from its eyes, downwards.
    let point = sent(&format!("{start} facing ~ ~ ~4 anchored feet"), "^ ^ ^2");
    assert!(point[1] < -60.2, "{point:?}");
    // Its own feet: straight down.
    let own = sent(
        &format!("{start} facing entity @s feet anchored feet"),
        "^ ^ ^2",
    );
    assert_eq!(own, [3.5, -62.0, 3.5]);
}

/// Once the line forks, what fails is told to nobody.
#[test]
fn facing_entity_and_rotated_as_fork() {
    for step in ["facing entity @e[type=cow] feet", "rotated as @e[type=cow]"] {
        let mut game = scene();
        let line = format!("execute {step} run kill @e[type=bat]");
        assert_eq!(run(&mut game, &line), [""; 0], "{step}");
    }
}

/// `rotate` and `tp` turn their targets from the anchor of the line, and tell a player which.
#[test]
fn what_turns_a_target_takes_the_anchor_of_the_line() {
    for command in ["rotate @s facing", "tp @s ~ ~ ~ facing"] {
        for (anchored, from) in [("", 0), ("anchored eyes ", 1)] {
            let mut game = scene();
            let id = arrive(&mut game, GameType::Creative, 2);
            game.take_out(id);
            let line = format!("execute as p2 at p2 {anchored}run {command} ~ ~ ~4");
            run(&mut game, &line);
            let out = game.take_out(id);
            let told: Vec<i32> = out
                .iter()
                .filter_map(|out| {
                    let Out::Packet(body) = out else { return None };
                    match Clientbound::decode(body).unwrap() {
                        Clientbound::PlayerLookAt(packet) => Some(packet.from.0),
                        _ => None,
                    }
                })
                .collect();
            assert_eq!(told, [from], "{line}");
            let pitch = game.turned(id).unwrap().rotation[0];
            assert_eq!(pitch > 1.0, from == 1, "{line}: {pitch}");
        }
    }
}
