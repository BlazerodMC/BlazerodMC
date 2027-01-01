//! Players in another dimension than the one a command runs in.

use blazerod_data::Item;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::collision::BlockView as _;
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
        // The one of the world and `p7`.
        ("give @a[distance=..1000000] minecraft:stick", 2),
        ("give @a[x=0] minecraft:stick", 2),
        // The source is in the nether: `p8` alone.
        (
            "execute in the_nether run give @a[distance=..1000000] minecraft:stick",
            1,
        ),
    ] {
        assert_eq!(run(&mut game, line).1, Some(result), "{line}");
    }
    assert_eq!(held(&game, here, Item::STICK), 2);
    assert_eq!(held(&game, there, Item::STICK), 1);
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
    // The one of the world and `p7`.
    assert_eq!(run(&mut game, line).1, Some(2), "{line}");
    assert_eq!(held(&game, here, Item::STICK), 1);
    // A selector of a step searches where the source is.
    let line = "execute in the_nether as @a[distance=..1000000] run tag @s add far";
    assert_eq!(run(&mut game, line).1, Some(1), "{line}");
    assert_eq!(run(&mut game, "tag p8 list").1, Some(1));
    assert_eq!(run(&mut game, "tag p7 list").1, Some(0));
    assert_eq!(game.dimension(), "minecraft:overworld");
}

/// What the overworld holds around the place where `p8` is in the nether, its chest with
/// its data, how many entities it has and where everybody respawns.
fn overworld(game: &mut Game, here: i32) -> String {
    let mut blocks = Vec::new();
    for x in -2..=6 {
        for y in -2..=5 {
            for z in -2..=6 {
                blocks.push(game.chunks.block_state(x, y, z).map(|state| state.id()));
            }
        }
    }
    let chest = run(game, "data get block 1 1 2").0;
    let live = game.entities.store.live().count();
    let playing = game.player(here).unwrap();
    let respawn = format!("{:?}", playing.player.respawn);
    let spawn = format!("{:?}", game.world_spawn());
    format!("{blocks:?} {chest} {live} {respawn} {spawn}")
}

/// The rule of a source: its place is read in its own dimension.
#[test]
fn a_place_in_another_dimension_changes_nothing_in_the_overworld() {
    let (mut game, here, _) = apart();
    run(&mut game, "tp p8 1 1 2");
    game.tick();
    // The teleport of the console brought them back: send them again.
    run(&mut game, "execute in the_nether run tp p8 1 1 2");
    game.tick();
    run(&mut game, "setblock 1 1 2 minecraft:chest");
    let before = overworld(&mut game, here);
    for command in [
        "setblock ~ ~ ~ minecraft:stone",
        "fill ~-1 ~ ~-1 ~1 ~1 ~1 minecraft:stone",
        "clone ~ ~-1 ~ ~1 ~ ~1 ~ ~2 ~",
        "summon minecraft:pig ~ ~ ~",
        "data merge block ~ ~ ~ {CustomName:'far'}",
        "data modify block ~ ~ ~ CustomName set value 'far'",
        "kill @e[distance=..10,type=!minecraft:player]",
        "particle minecraft:flame ~ ~ ~",
        "playsound minecraft:entity.pig.ambient master @a ~ ~ ~",
        "spawnpoint p7 ~ ~ ~",
        "setworldspawn ~ ~ ~",
        "execute store result block ~ ~ ~ x int 1 run seed",
        "execute if block ~ ~ ~ minecraft:chest run setblock ~ ~ ~ minecraft:stone",
    ] {
        for way in [
            "execute at p8 run",
            "execute in the_nether positioned 1 1 2 run",
        ] {
            let line = format!("{way} {command}");
            run(&mut game, &line);
            assert_eq!(overworld(&mut game, here), before, "{line}");
        }
    }
    assert_eq!(game.dimension(), "minecraft:overworld");
    // What cannot be done there yet says so, where the line does not fork.
    for name in ["spawnpoint p7", "setworldspawn"] {
        let (told, result) = run(&mut game, &format!("execute in the_nether run {name}"));
        assert!(
            told.contains("does not work in minecraft:the_nether"),
            "{told}"
        );
        assert_eq!(result, None);
    }
    let (told, _) = run(&mut game, "execute in the_nether run time set 100");
    let wanted = english_message("commands.time.no_default_clock", &["minecraft:the_nether"]);
    assert!(told.contains(&wanted), "{told}");
}

#[test]
fn players_elsewhere_have_their_spawn_points_their_scores_and_their_data() {
    let (mut game, _, there) = apart();
    assert_eq!(run(&mut game, "spawnpoint p8 1 2 3").1, Some(1));
    let respawn = game.player(there).unwrap().player.respawn.clone();
    let respawn = respawn.expect("a spawn point");
    assert_eq!(respawn.dimension.as_str(), "minecraft:overworld");
    assert_eq!([respawn.position.x, respawn.position.z], [1, 3]);
    run(&mut game, "scoreboard objectives add o dummy");
    // The one of the world, `p7` and `p8`.
    assert_eq!(run(&mut game, "scoreboard players add @a o 2").1, Some(6));
    assert_eq!(run(&mut game, "scoreboard players get p8 o").1, Some(2));
    let (told, _) = run(&mut game, "data merge entity p8 {Health:1.0f}");
    let wanted = english_message("commands.data.entity.invalid", &[]);
    assert!(told.contains(&wanted), "{told}");
}

#[test]
fn a_store_writes_in_the_dimension_where_it_was_set_up() {
    let (mut game, _, _) = apart();
    run(&mut game, "setblock 1 1 2 minecraft:furnace");
    let line = "execute store result block 1 1 2 cooking_total_time int 1 \
                run execute in the_nether run data get entity p8 Health";
    assert_eq!(run(&mut game, line).1, Some(20), "{line}");
    let (told, _) = run(&mut game, "data get block 1 1 2 cooking_total_time");
    assert!(told.ends_with("20"), "{told}");
}

#[test]
fn a_search_is_made_in_the_dimension_of_its_source() {
    let (mut game, _, _) = apart();
    for (line, dimension) in [
        ("locate structure minecraft:fortress", "minecraft:overworld"),
        (
            "execute in the_nether run locate structure minecraft:fortress",
            NETHER,
        ),
        (
            "execute at p8 run locate biome minecraft:crimson_forest",
            NETHER,
        ),
    ] {
        run(&mut game, line);
        let [job] = &game.take_locate_jobs()[..] else {
            panic!("{line}");
        };
        assert_eq!(job.dimension, dimension, "{line}");
    }
}

#[test]
fn selectors_find_entities_in_every_dimension_and_act_where_they_are() {
    let (mut game, _, _) = apart();
    run(&mut game, "summon minecraft:pig 1 1 2");
    run(
        &mut game,
        "execute in the_nether run summon minecraft:pig 1 1 2",
    );
    let pigs = "@e[type=minecraft:pig]";
    assert_eq!(run(&mut game, &format!("tag {pigs} add both")).1, Some(2));
    // A distance keeps to the dimension of the source.
    let near = "tag @e[type=minecraft:pig,distance=..1000000] add near";
    assert_eq!(run(&mut game, near).1, Some(1));
    let far = "execute in the_nether run tag @e[type=minecraft:pig,distance=..1000000] add far";
    assert_eq!(run(&mut game, far).1, Some(1));
    for (line, result) in [
        (format!("execute if entity {pigs}"), 2),
        ("execute if entity @e[tag=far]".to_owned(), 1),
        ("scoreboard players add @e[tag=far] o 3".to_owned(), 3),
        ("effect give @e[tag=far] minecraft:speed".to_owned(), 1),
        ("effect clear @e[tag=far]".to_owned(), 1),
        (
            "data merge entity @e[tag=far,limit=1] {CustomName:'x'}".to_owned(),
            1,
        ),
        (
            "execute at @e[tag=far] run tag @e[distance=..1,type=minecraft:pig] add at".to_owned(),
            1,
        ),
        ("execute as @e[tag=far] run tag @s add self".to_owned(), 1),
    ] {
        if line.starts_with("scoreboard") {
            run(&mut game, "scoreboard objectives add o dummy");
        }
        let (told, got) = run(&mut game, &line);
        assert_eq!(got, Some(result), "{line}: {told}");
    }
    let (told, _) = run(&mut game, "data get entity @e[tag=far,limit=1] CustomName");
    assert!(told.contains('x'), "{told}");
    // By UUID, wherever it is.
    let (told, _) = run(&mut game, "data get entity @e[tag=far,limit=1] UUID");
    let (_, list) = told.split_once("[I; ").expect("a list of four");
    let list = list.trim_end_matches(']').split(", ");
    let uuid: Vec<i32> = list.map(|part| part.parse().unwrap()).collect();
    assert_eq!(uuid.len(), 4);
    let joined = uuid
        .iter()
        .fold(0_u128, |all, &part| all << 32 | u128::from(part as u32));
    let text = format!("{joined:032x}");
    let text = format!(
        "{}-{}-{}-{}-{}",
        &text[..8],
        &text[8..12],
        &text[12..16],
        &text[16..20],
        &text[20..]
    );
    assert_eq!(run(&mut game, &format!("tag {text} add named")).1, Some(1));
    assert_eq!(
        run(&mut game, "execute if entity @e[tag=named,tag=far]").1,
        Some(1)
    );
    // Nothing but a player leaves its dimension, and then nothing moves.
    let (told, result) = run(&mut game, &format!("tp {pigs} 5 5 5"));
    assert_eq!(result, None, "{told}");
    let stayed = "execute if entity @e[type=minecraft:pig,x=5,y=5,z=5,distance=..1]";
    assert_eq!(run(&mut game, stayed).1, None);
    assert_eq!(run(&mut game, &format!("kill {pigs}")).1, Some(2));
}

/// `data get` of the one entity which has the tag `tag`, empty if none does.
fn of(game: &mut Game, tag: &str, path: &str) -> String {
    let (told, result) = run(
        game,
        &format!("data get entity @e[tag={tag},limit=1] {path}"),
    );
    match result {
        Some(_) => told
            .split_once(": ")
            .map_or(told.clone(), |(_, data)| data.to_owned()),
        None => String::new(),
    }
}

/// A pig in the nether and its twin at the same place of the overworld, and what of each
/// a command may change.
fn twins() -> (Game, i32, i32) {
    let (mut game, here, there) = apart();
    run(
        &mut game,
        "summon minecraft:pig 1 1 2 {Tags:['near'],NoAI:1b}",
    );
    let far = "execute in the_nether run summon minecraft:pig 1 1 2 {Tags:['far'],NoAI:1b}";
    run(&mut game, far);
    run(&mut game, "scoreboard objectives add o dummy");
    (game, here, there)
}

fn seen(game: &mut Game, tag: &str) -> Vec<String> {
    let mut seen: Vec<String> = ["Pos", "Rotation", "Health", "Tags", "CustomName"]
        .iter()
        .chain(&["active_effects", "attributes"])
        .map(|path| of(game, tag, path))
        .collect();
    seen.push(
        run(
            game,
            &format!("scoreboard players get @e[tag={tag},limit=1] o"),
        )
        .0,
    );
    seen
}

/// Every command which takes entities, on a creature of another dimension than its source:
/// it is the one changed, and its twin at the same place is left as it was.
#[test]
fn a_command_changes_the_entity_it_names_in_its_own_dimension() {
    for command in [
        "tag @e[tag=far] add more",
        "rotate @e[tag=far,limit=1] 90 10",
        "rotate @e[tag=far,limit=1] facing 5 1 2",
        "effect give @e[tag=far] minecraft:speed",
        "data merge entity @e[tag=far,limit=1] {CustomName:'x'}",
        "data modify entity @e[tag=far,limit=1] CustomName set value 'y'",
        "attribute @e[tag=far,limit=1] minecraft:max_health base set 30",
        "damage @e[tag=far,limit=1] 3",
        "scoreboard players add @e[tag=far] o 2",
        "execute store result score @e[tag=far] o run seed",
        "execute store result entity @e[tag=far,limit=1] Health float 1 run time query gametime",
        "execute as @e[tag=far] run tag @s add as",
        "execute in the_nether run tp @e[tag=far] 3 1 2",
        "kill @e[tag=far]",
    ] {
        let (mut game, _, _) = twins();
        game.tick();
        let (near, far) = (seen(&mut game, "near"), seen(&mut game, "far"));
        let (told, result) = run(&mut game, command);
        assert!(result.is_some(), "{command}: {told}");
        assert_eq!(seen(&mut game, "near"), near, "{command}");
        assert_ne!(seen(&mut game, "far"), far, "{command}");
    }
}

#[test]
fn what_is_no_creature_is_killed_where_it_is() {
    let (mut game, _, _) = apart();
    let item = "summon minecraft:item 1 1 2 {Tags:['gone'],Item:{id:'minecraft:stone',count:1}}";
    run(&mut game, &format!("execute in the_nether run {item}"));
    assert_eq!(run(&mut game, "execute if entity @e[tag=gone]").1, Some(1));
    assert_eq!(run(&mut game, "kill @e[tag=gone]").1, Some(1));
    assert_eq!(run(&mut game, "execute if entity @e[tag=gone]").1, None);
}

#[test]
fn only_a_player_follows_to_another_dimension() {
    let (mut game, _, there) = twins();
    for line in [
        "tp @e[tag=far] p7",
        "tp @e[tag=far] @e[tag=near,limit=1]",
        "tp @e[tag=near] p8",
        "execute in the_nether run tp @e[tag=near] 3 1 2",
    ] {
        let before = (seen(&mut game, "near"), seen(&mut game, "far"));
        let (told, result) = run(&mut game, line);
        assert_eq!(result, None, "{line}: {told}");
        assert!(
            told.contains("Only players change dimension"),
            "{line}: {told}"
        );
        assert_eq!(
            (seen(&mut game, "near"), seen(&mut game, "far")),
            before,
            "{line}"
        );
    }
    assert_eq!(run(&mut game, "tp p8 @e[tag=near,limit=1]").1, Some(1));
    game.tick();
    assert_eq!(game.elsewhere(there), None);
}

/// `damage ... by` a creature of another dimension hurts as that creature does.
#[test]
fn a_creature_of_another_dimension_strikes_with_the_difficulty() {
    let (mut game, here, _) = apart();
    run(&mut game, "gamemode survival p7");
    game.input(here, Input::Loaded).unwrap();
    run(&mut game, "difficulty hard");
    run(
        &mut game,
        "execute in the_nether run summon minecraft:zombie 1 1 2 {Tags:['z']}",
    );
    let (told, result) = run(
        &mut game,
        "damage p7 4 minecraft:mob_attack by @e[tag=z,limit=1]",
    );
    assert_eq!(result, Some(1), "{told}");
    let health = game.player(here).unwrap().player.health;
    assert!((health - 14.0).abs() < 1e-3, "{health}");
}

#[test]
fn if_dimension_asks_for_the_dimension_of_the_source() {
    let (mut game, _, _) = apart();
    for (line, holds) in [
        ("execute if dimension overworld", true),
        ("execute if dimension the_nether", false),
        ("execute in the_nether if dimension the_nether", true),
        ("execute in the_nether if dimension overworld", false),
        ("execute at p8 if dimension the_nether", true),
        ("execute in the_nether unless dimension the_nether", false),
    ] {
        let (told, result) = run(&mut game, &format!("{line} run seed"));
        assert_eq!(result.is_some(), holds, "{line}: {told}");
    }
}
