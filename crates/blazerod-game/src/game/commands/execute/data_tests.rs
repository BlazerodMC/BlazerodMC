//! `execute if data` and `execute store` into the data of a block, an entity and the storage.

use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::game::Game;
use crate::game::movement::tests::world;

fn flat() -> Game {
    world(GameType::Creative, &[]).0
}

fn run(game: &mut Game, line: &str) -> (String, Option<i32>) {
    let output = game.run_console(line, true);
    (output.lines.join("\n"), output.result)
}

fn said(key: &str, args: &[&str]) -> String {
    format!("System chat: {}", english_message(key, args))
}

/// What a `data get` of the storage `a` answers for `path`, after its preamble.
fn stored(game: &mut Game, path: &str) -> String {
    let (told, _) = run(game, &format!("data get storage a {path}"));
    let start = said("commands.data.storage.query", &["minecraft:a", ""]);
    told.strip_prefix(&start).unwrap_or(&told).to_owned()
}

#[test]
fn if_data_counts_what_a_path_leads_to() {
    let mut game = flat();
    run(&mut game, "data merge storage a {l:[1,2,3],o:{}}");
    let pass = |count: &str| said("commands.execute.conditional.pass_count", &[count]);
    for (line, told, result) in [
        ("if data storage a l[]", pass("3"), Some(3)),
        ("if data storage a o", pass("1"), Some(1)),
        (
            "unless data storage a nope",
            said("commands.execute.conditional.pass", &[]),
            Some(1),
        ),
        (
            "if data storage a nope",
            said("commands.execute.conditional.fail", &[]),
            None,
        ),
        (
            "unless data storage a l[]",
            said("commands.execute.conditional.fail_count", &["3"]),
            None,
        ),
    ] {
        let found = run(&mut game, &format!("execute {line}"));
        assert_eq!(found, (told, result), "{line}");
    }
    // In a chain it passes or drops the source.
    for (line, runs) in [
        ("if data storage a l", true),
        ("if data storage a nope", false),
        ("unless data storage a nope", true),
        ("unless data storage a l", false),
    ] {
        let (_, result) = run(&mut game, &format!("execute {line} run seed"));
        assert_eq!(result.is_some(), runs, "{line}");
    }
    // A holder which is not one is an error, told when nothing follows.
    let (told, _) = run(&mut game, "execute if data block 2 -60 3 id");
    assert_eq!(told, said("commands.data.block.invalid", &[]));
}

#[test]
fn if_data_reads_blocks_and_entities() {
    let mut game = flat();
    run(
        &mut game,
        "setblock 2 -60 3 minecraft:chest{CustomName:\"C\"}",
    );
    run(
        &mut game,
        "summon minecraft:pig 2 -60 3 {NoAI:1b,CustomName:\"Bob\"}",
    );
    for line in [
        "if data block 2 -60 3 CustomName",
        "if data entity @e[type=pig,limit=1] CustomName",
        "unless data entity @e[type=pig,limit=1] nope",
    ] {
        let (told, result) = run(&mut game, &format!("execute {line}"));
        assert_eq!(result, Some(1), "{line}: {told}");
    }
}

#[test]
fn store_writes_the_result_in_the_type_and_scale_asked() {
    let mut game = flat();
    run(&mut game, "scoreboard objectives add o dummy");
    run(&mut game, "scoreboard players set #a o 300");
    for (kind, scale, shown) in [
        ("int", "1", "300"),
        ("int", "0.5", "150"),
        ("int", "-0.005", "-1"),
        ("int", "10000000000", "2147483647"),
        ("byte", "1", "44b"),
        ("byte", "10000000000", "-1b"),
        ("short", "200", "-5536s"),
        ("long", "99999999999999999999", "9223372036854775807L"),
        ("float", "0.5", "150.0f"),
        ("double", "2", "600.0d"),
    ] {
        let line = format!(
            "execute store result storage a v {kind} {scale} run scoreboard players get #a o"
        );
        run(&mut game, &line);
        assert_eq!(stored(&mut game, "v"), shown, "{kind} {scale}");
    }
    // `success` stores 1 or 0, also of a command which failed.
    for (command, shown) in [
        ("scoreboard players get #a o", "1"),
        ("kill @e[type=cow]", "0"),
    ] {
        run(
            &mut game,
            &format!("execute store success storage a v int 1 run {command}"),
        );
        assert_eq!(stored(&mut game, "v"), shown, "{command}");
    }
    // A failed command gives 0 as a result.
    run(
        &mut game,
        "execute store result storage a v int 1 run kill @e[type=cow]",
    );
    assert_eq!(stored(&mut game, "v"), "0");
}

#[test]
fn store_writes_into_a_block_and_an_entity() {
    let mut game = flat();
    run(&mut game, "setblock 2 -60 3 minecraft:spawner");
    run(&mut game, "summon minecraft:pig 2 -60 3 {NoAI:1b}");
    run(&mut game, "scoreboard objectives add o dummy");
    run(&mut game, "scoreboard players set #a o 7");
    for target in [
        "block 2 -60 3 Delay short",
        "entity @e[type=pig,limit=1] Health float",
    ] {
        let line = format!("execute store result {target} 1 run scoreboard players get #a o");
        run(&mut game, &line);
    }
    let (told, result) = run(&mut game, "data get block 2 -60 3 Delay");
    assert_eq!(result, Some(7), "{told}");
    let (told, result) = run(&mut game, "data get entity @e[type=pig,limit=1] Health");
    assert_eq!(result, Some(7), "{told}");
}

#[test]
fn store_says_nothing_of_what_it_cannot_write() {
    let mut game = flat();
    let seed = "run seed";
    let id = crate::game::tests::join(&mut game, 7);
    let name = game.players[&id].name.clone();
    // A player cannot be written, and the command is done all the same.
    let (told, result) = run(
        &mut game,
        &format!("execute store result entity {name} Health float 1 {seed}"),
    );
    assert!(result.is_some() && !told.contains("Unable"), "{told}");
    let (told, _) = run(&mut game, &format!("data get entity {name} Health"));
    assert!(told.ends_with("20.0f"), "{told}");
    // A block which gave way to another kind is not written.
    run(&mut game, "setblock 2 -60 3 minecraft:chest");
    run(
        &mut game,
        "execute store result block 2 -60 3 CustomName int 1 run setblock 2 -60 3 minecraft:barrel",
    );
    let (told, _) = run(&mut game, "data get block 2 -60 3 CustomName");
    assert!(told.contains("Found no elements"), "{told}");
    // Nor one which would take the number.
    run(&mut game, "setblock 2 -60 3 minecraft:chest");
    run(
        &mut game,
        "execute store result block 2 -60 3 cooking_time_spent int 7 run \
         setblock 2 -60 3 minecraft:furnace",
    );
    let (told, _) = run(&mut game, "data get block 2 -60 3 cooking_time_spent");
    assert!(told.ends_with('0') && !told.ends_with("10"), "{told}");
    // A holder which is none is told, and nothing runs.
    let (told, result) = run(
        &mut game,
        "execute store result block 2 -60 4 a int 1 run setblock 2 -60 4 minecraft:stone",
    );
    assert_eq!(
        (told, result),
        (said("commands.data.block.invalid", &[]), None)
    );
}
