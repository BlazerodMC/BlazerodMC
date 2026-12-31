use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_nbt::Tag;
use blazerod_text::english_message;

use crate::game::commands::CommandRules;
use crate::game::movement::tests::{arrive, world};
use crate::game::{Game, Input, Out};
use crate::inventory::{Slot, Stack};
use blazerod_data::Item;
use blazerod_world::save::GameType;

/// What the console is told, and the number the line gives back.
fn run(game: &mut Game, line: &str) -> (Vec<String>, Option<i32>) {
    let output = game.run_console(line, false);
    (output.lines, output.result)
}

fn told(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

/// The end of a line which passed, with its count if it has one.
fn passed(count: Option<i32>) -> (Vec<String>, Option<i32>) {
    match count {
        Some(count) => {
            let said = told(
                "commands.execute.conditional.pass_count",
                &[&count.to_string()],
            );
            (said, Some(count))
        }
        None => (told("commands.execute.conditional.pass", &[]), Some(1)),
    }
}

fn failed(count: Option<i32>) -> (Vec<String>, Option<i32>) {
    let said = match count {
        Some(count) => told(
            "commands.execute.conditional.fail_count",
            &[&count.to_string()],
        ),
        None => told("commands.execute.conditional.fail", &[]),
    };
    (said, None)
}

const HI: &str = "[Not Secure] [Server] hi";

fn flat() -> Game {
    let (mut game, _) = world(GameType::Creative, &[]);
    game.tick();
    game
}

/// Each condition, as the end of a line and before `run`, when it holds and when it does not.
#[test]
fn each_condition_passes_or_fails_and_keeps_or_drops_the_source() {
    let mut game = flat();
    run(&mut game, "setblock 3 -60 3 stone");
    let here = game.biome_at([3, -60, 3]).unwrap();
    let here = WORLDGEN_BIOME.registry.entries[usize::from(here)];
    let other = if here == "minecraft:desert" {
        "plains"
    } else {
        "desert"
    };
    let there = format!("biome 3 -60 3 {other}");
    let here = format!("biome 3 -60 3 {here}");
    let cases = [
        ("block 3 -60 3 stone", true),
        ("block 3 -60 3 dirt", false),
        ("block 3 -60 3 #base_stone_overworld", true),
        (here.as_str(), true),
        (there.as_str(), false),
        ("loaded 3 -60 3", true),
        ("loaded 100000 0 0", false),
        ("dimension overworld", true),
        ("dimension the_nether", false),
    ];
    for (condition, holds) in cases {
        for (name, expected) in [("if", true), ("unless", false)] {
            let line = format!("execute {name} {condition}");
            let end = if holds == expected {
                passed(None)
            } else {
                failed(None)
            };
            assert_eq!(run(&mut game, &line), end, "{line}");
            let said = run(&mut game, &format!("{line} run say hi")).0;
            let kept: &[&str] = if holds == expected { &[HI] } else { &[] };
            assert_eq!(said, kept, "{line} run");
        }
    }
    let invalid = told("argument.dimension.invalid", &["minecraft:nowhere"]);
    assert_eq!(
        run(&mut game, "execute if dimension nowhere"),
        (invalid, None)
    );
    // The position is that of the source.
    let line = "execute positioned 3 -60 3 if block ~ ~ ~ stone";
    assert_eq!(run(&mut game, line), passed(None));
}

#[test]
fn a_position_which_cannot_be_read_is_told_unless_the_line_forked() {
    let mut game = flat();
    for (line, key) in [
        ("execute if block 100000 0 0 stone", "argument.pos.unloaded"),
        (
            "execute unless block 0 1000 0 stone",
            "argument.pos.outofworld",
        ),
        (
            "execute if biome 100000 0 0 plains",
            "argument.pos.unloaded",
        ),
        (
            "execute if blocks 0 -60 0 1 -60 1 100000 0 0 all",
            "argument.pos.unloaded",
        ),
        (
            "execute if blocks 100000 0 0 0 -60 0 0 -60 0 all",
            "argument.pos.unloaded",
        ),
        (
            "execute if blocks 0 -60 0 100000 0 0 0 -60 0 all",
            "argument.pos.unloaded",
        ),
    ] {
        assert_eq!(run(&mut game, line), (told(key, &[]), None), "{line}");
        // The condition is itself a step which forks.
        assert_eq!(
            run(&mut game, &format!("{line} run say hi")),
            (Vec::new(), None)
        );
    }
}

#[test]
fn entities_are_counted() {
    let mut game = flat();
    for x in [3, 4] {
        run(&mut game, &format!("summon cow {x} -60 3 {{NoAI:1b}}"));
    }
    game.tick();
    let cows = "execute if entity @e[type=cow]";
    assert_eq!(run(&mut game, cows), passed(Some(2)));
    assert_eq!(
        run(&mut game, "execute unless entity @e[type=cow]"),
        failed(Some(2))
    );
    assert_eq!(
        run(&mut game, "execute if entity @e[type=pig]"),
        failed(None)
    );
    assert_eq!(
        run(&mut game, "execute unless entity @e[type=pig]"),
        passed(None)
    );
    // One source stays one, however many are found.
    assert_eq!(run(&mut game, &format!("{cows} run say hi")).0, [HI]);
    // `@s` of each source of the chain.
    let said = run(&mut game, "execute as @e if entity @s[type=cow] run say hi").0;
    assert_eq!(said.len(), 2, "{said:?}");
}

#[test]
fn two_boxes_are_compared_block_for_block() {
    let mut game = flat();
    run(&mut game, "setblock 0 -60 0 stone");
    run(&mut game, "setblock 1 -60 0 oak_stairs[facing=east]");
    run(&mut game, "setblock 0 -60 2 stone");
    run(&mut game, "setblock 1 -60 2 oak_stairs[facing=east]");
    let same = "blocks 1 -60 0 0 -60 0 0 -60 2 all";
    assert_eq!(
        run(&mut game, &format!("execute if {same}")),
        passed(Some(2))
    );
    assert_eq!(
        run(&mut game, &format!("execute unless {same}")),
        failed(Some(2))
    );
    assert_eq!(
        run(&mut game, &format!("execute if {same} run say hi")).0,
        [HI]
    );
    // The state counts, not only the block.
    run(&mut game, "setblock 1 -60 2 oak_stairs[facing=west]");
    assert_eq!(run(&mut game, &format!("execute if {same}")), failed(None));
    assert_eq!(
        run(&mut game, &format!("execute unless {same}")),
        passed(None)
    );
    assert_eq!(
        run(&mut game, &format!("execute if {same} run say hi")).0,
        [] as [String; 0]
    );
    // `masked` passes over the air of the first box, whatever is across from it.
    run(&mut game, "setblock 1 -60 2 oak_stairs[facing=east]");
    run(&mut game, "setblock 0 -59 2 dirt");
    let higher = "blocks 0 -60 0 1 -59 0 0 -60 2";
    assert_eq!(
        run(&mut game, &format!("execute if {higher} all")),
        failed(None)
    );
    assert_eq!(
        run(&mut game, &format!("execute if {higher} masked")),
        passed(Some(2))
    );
    // Two boxes of air: none is counted, and the test passes.
    let air = "execute if blocks 0 -50 0 1 -50 0 0 -50 2 masked";
    assert_eq!(run(&mut game, air), passed(Some(0)));
}

#[test]
fn what_two_containers_hold_is_compared() {
    let mut game = flat();
    run(&mut game, "setblock 0 -60 0 chest");
    run(&mut game, "setblock 0 -60 2 chest");
    let line = "execute if blocks 0 -60 0 0 -60 0 0 -60 2 all";
    assert_eq!(run(&mut game, line), passed(Some(1)));
    for (more, at) in [("LootTable", [0, -60, 2]), ("CustomName", [0, -60, 0])] {
        let mut held = game.chunks.block_entity(at).unwrap().clone();
        held.insert(more, Tag::String("x".into()));
        game.chunks.restore_block_entity(at, held);
        assert_eq!(run(&mut game, line), failed(None), "{more}");
        let other = [0, -60, 2 - at[2]];
        let mut same = game.chunks.block_entity(other).unwrap().clone();
        same.insert(more, Tag::String("x".into()));
        game.chunks.restore_block_entity(other, same);
        assert_eq!(run(&mut game, line), passed(Some(1)), "{more}");
    }
    let at = [0, -60, 2];
    let mut held = game.chunks.block_entity(at).unwrap().clone();
    held.insert("CustomName", Tag::String("y".into()));
    game.chunks.restore_block_entity(at, held);
    assert_eq!(run(&mut game, line), failed(None));
}

#[test]
fn no_more_than_32768_blocks_are_compared() {
    let mut game = flat();
    let fits = "execute if blocks 0 -60 0 31 -29 31 0 -60 0 all";
    assert_eq!(run(&mut game, fits), passed(Some(32768)));
    let large = "execute if blocks 0 -60 0 31 -29 32 0 -60 0 all";
    let said = told("commands.execute.blocks.toobig", &["32768", "33792"]);
    assert_eq!(run(&mut game, large), (said, None));
}

#[test]
fn the_other_operators_are_not_told_of_a_test() {
    let mut game = flat();
    let two = arrive(&mut game, GameType::Creative, 2);
    game.set_command_rules(CommandRules {
        operators: [(1, 2), (2, 2)].into_iter().collect(),
        ..CommandRules::default()
    });
    game.tick();
    game.take_out(two);
    let line = "execute if block 0 -60 0 air".to_owned();
    let one = game.players.keys().copied().find(|&id| id != two).unwrap();
    game.input(one, Input::ChatCommand(line)).unwrap();
    game.tick();
    let key: &[u8] = b"chat.type.admin";
    let told =
        |out: &Out| matches!(out, Out::Packet(body) if body.windows(key.len()).any(|w| w == key));
    assert!(!game.take_out(two).iter().any(told));
}

/// The box which is compared to is as much to be loaded as the other, not only its corner.
#[test]
fn a_box_which_reaches_past_what_is_loaded_is_not_compared() {
    let mut game = flat();
    let edge = (0..).find(|&x| game.chunks.heights([x, -60, 0]).is_none());
    let start = edge.unwrap() - 2;
    let line = format!("execute if blocks 0 -60 0 3 -60 0 {start} -60 0 all");
    let unloaded = told("argument.pos.unloaded", &[]);
    assert_eq!(run(&mut game, &line), (unloaded, None));
}

/// What a container holds now counts, not what its entry last said.
#[test]
fn an_item_just_put_in_a_chest_is_seen() {
    let mut game = flat();
    run(&mut game, "setblock 0 -60 0 chest");
    run(&mut game, "setblock 0 -60 2 chest");
    let line = "execute if blocks 0 -60 0 0 -60 0 0 -60 2 all";
    assert_eq!(run(&mut game, line), passed(Some(1)));
    let stone = Slot::Stack(Stack::plain(Item::STONE, 1));
    assert!(game.chunks.set_slot([0, -60, 2], 0, stone));
    assert_eq!(run(&mut game, line), failed(None));
}
