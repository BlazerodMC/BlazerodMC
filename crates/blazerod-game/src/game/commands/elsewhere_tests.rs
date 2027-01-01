//! Players in another dimension than the one a command runs in.

use blazerod_data::Item;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::game::movement::tests::{packets, world};
use crate::game::tests::join;
use crate::game::{Game, Input};
use crate::inventory::Slot;

const NETHER: &str = "minecraft:the_nether";

fn run(game: &mut Game, line: &str) -> (String, Option<i32>) {
    let output = game.run_console(line, true);
    (output.lines.join("\n"), output.result)
}

/// A game with `p7` in the overworld and `p8` in the nether.
fn apart() -> (Game, i32, i32) {
    let (mut game, _) = world(GameType::Creative, &[]);
    let here = join(&mut game, 7);
    let there = join(&mut game, 8);
    assert!(game.open_dimension(NETHER));
    let (told, _) = run(&mut game, "execute in the_nether run tp p8 0 100 0");
    assert_eq!(game.elsewhere(there), Some(1), "{told}");
    // Their client has loaded the nether: nothing hurts them before.
    game.input(there, Input::Loaded).unwrap();
    (game, here, there)
}

fn held(game: &Game, id: i32, item: Item) -> i32 {
    let playing = game.player(id).expect("a player");
    let inventory = playing.player.inventory();
    let slots = inventory.slots.iter();
    slots
        .filter_map(|slot| match slot {
            Slot::Stack(stack) if stack.kind.item == item => Some(stack.count),
            _ => None,
        })
        .sum()
}

#[test]
fn selectors_without_a_position_find_players_in_every_dimension() {
    let (mut game, here, there) = apart();
    for (line, result) in [
        // The one of the world, `p7` and `p8`.
        ("give @a minecraft:stone 2", 3),
        ("give p8 minecraft:stone 1", 1),
        ("give @p minecraft:dirt 1", 1),
    ] {
        assert_eq!(run(&mut game, line).1, Some(result), "{line}");
    }
    assert_eq!(held(&game, here, Item::STONE), 2);
    assert_eq!(held(&game, there, Item::STONE), 3);
    // A distance or a position keeps to the dimension run in.
    for (line, result) in [
        ("give @a[distance=..1000000] minecraft:stick", Some(1)),
        ("give @a[x=0] minecraft:stick", Some(1)),
        (
            "execute in the_nether run give @a[distance=..1000000] minecraft:stick",
            None,
        ),
    ] {
        let (told, got) = run(&mut game, line);
        assert_eq!(got.is_some(), result.is_some(), "{line}: {told}");
    }
    assert_eq!(held(&game, here, Item::STICK), 2);
    assert_eq!(held(&game, there, Item::STICK), 0);
}

#[test]
fn what_a_command_does_to_a_player_happens_where_they_are() {
    let (mut game, _, there) = apart();
    run(&mut game, "gamemode survival p8");
    assert_eq!(
        game.player(there).unwrap().player.game_mode,
        GameType::Survival
    );
    run(&mut game, "experience add p8 5 levels");
    assert_eq!(game.player(there).unwrap().player.xp_level, 5);
    assert_eq!(run(&mut game, "experience query p8 levels").1, Some(5));
    run(&mut game, "effect give p8 minecraft:speed");
    assert_eq!(run(&mut game, "effect clear p8").1, Some(1));
    run(&mut game, "tag p8 add far");
    assert_eq!(run(&mut game, "tag p8 list").1, Some(1));
    run(&mut game, "give p8 minecraft:stone 4");
    assert_eq!(run(&mut game, "clear p8 minecraft:stone").1, Some(4));
    packets(&mut game, there);
    let (told, result) = run(&mut game, "msg p8 hello");
    assert_eq!(result, Some(1), "{told}");
    assert!(!packets(&mut game, there).is_empty());
    let (told, _) = run(&mut game, "data get entity p8 Health");
    assert!(told.ends_with("20.0f"), "{told}");
    run(&mut game, "damage p8 4");
    assert!(game.player(there).unwrap().player.health < 20.0);
    run(&mut game, "kill p8");
    assert!(game.player(there).unwrap().player.health <= 0.0);
    let (told, result) = run(&mut game, "kick p8");
    let wanted = english_message("commands.kick.success", &["p8", "Kicked by an operator"]);
    assert_eq!((told, result), (format!("System chat: {wanted}"), Some(1)));
}

#[test]
fn a_teleport_brings_a_player_from_another_dimension() {
    let (mut game, here, there) = apart();
    // To a place: that of the dimension the command runs in.
    run(&mut game, "tp p8 1 -60 2");
    game.tick();
    assert_eq!(game.elsewhere(there), None);
    // To a player elsewhere: into their dimension.
    run(&mut game, "execute in the_nether run tp p8 3 90 4");
    game.tick();
    assert_eq!(game.elsewhere(there), Some(1));
    run(&mut game, "tp p7 p8");
    game.tick();
    assert_eq!(game.elsewhere(here), Some(1));
    let at = game.player(here).unwrap().player.position;
    assert_eq!([at[0], at[2]], [3.5, 4.5]);
}

#[test]
fn after_execute_in_a_command_acts_in_that_dimension() {
    let (mut game, here, there) = apart();
    // Conditions, selectors by distance and the command itself look there.
    let line = "execute in the_nether run give @a[distance=..1000000] minecraft:stick";
    assert_eq!(run(&mut game, line).1, Some(1), "{line}");
    assert_eq!(held(&game, there, Item::STICK), 1);
    assert_eq!(held(&game, here, Item::STICK), 0);
    // `at` takes the dimension of the entity, not the one run in.
    let line = "execute at p8 run give @a[distance=..1000000] minecraft:stick";
    assert_eq!(run(&mut game, line).1, Some(1), "{line}");
    assert_eq!(held(&game, there, Item::STICK), 2);
    let line = "execute in the_nether at p7 run give @a[distance=..1000000] minecraft:stick";
    assert_eq!(run(&mut game, line).1, Some(1), "{line}");
    assert_eq!(held(&game, here, Item::STICK), 1);
    // A selector of a step searches where the source is.
    let line = "execute in the_nether as @a[distance=..1000000] run tag @s add far";
    assert_eq!(run(&mut game, line).1, Some(1), "{line}");
    assert_eq!(run(&mut game, "tag p8 list").1, Some(1));
    assert_eq!(run(&mut game, "tag p7 list").1, Some(0));
    assert_eq!(game.dimension(), "minecraft:overworld");
}
