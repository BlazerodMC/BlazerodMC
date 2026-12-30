use blazerod_nbt::Tag;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::game::commands::CommandRules;
use crate::game::movement::tests::{arrive, world};
use crate::game::{Game, Input, Out};

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn check(game: &mut Game, line: &str, key: &str, args: &[&str]) {
    let told = vec![format!("System chat: {}", english_message(key, args))];
    assert_eq!(run(game, line), told, "{line}");
}

fn with_cows() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    run(&mut game, "summon cow 3 -60 3");
    run(&mut game, "summon cow 4 -60 3");
    game.tick();
    game.take_out(id);
    (game, id)
}

#[test]
fn tags_are_added_listed_and_removed_on_players_and_creatures() {
    let (mut game, id) = with_cows();
    let added = "commands.tag.add.success.single";
    check(&mut game, "tag p1 add red", added, &["red", "p1"]);
    check(&mut game, "tag p1 add red", "commands.tag.add.failed", &[]);
    let many = "commands.tag.add.success.multiple";
    check(&mut game, "tag @e[type=cow] add herd", many, &["herd", "2"]);
    check(&mut game, "tag @e add red", many, &["red", "2"]);
    assert!(game.players[&id].player.tags().is_some());

    let list = "commands.tag.list.single.success";
    check(&mut game, "tag p1 list", list, &["p1", "1", "red"]);
    let lists = "commands.tag.list.multiple.success";
    check(&mut game, "tag @e list", lists, &["3", "2", "herd, red"]);

    let removed = "commands.tag.remove.success.multiple";
    check(&mut game, "tag @e remove red", removed, &["red", "3"]);
    check(
        &mut game,
        "tag @e remove red",
        "commands.tag.remove.failed",
        &[],
    );
    check(
        &mut game,
        "tag p1 list",
        "commands.tag.list.multiple.empty",
        &["0"],
    );
}

#[test]
fn a_selector_asks_for_a_tag_for_its_absence_or_for_none() {
    let (mut game, _) = with_cows();
    run(&mut game, "tag p1 add red");
    run(&mut game, "tag p1 add big");
    run(&mut game, "tag @e[type=cow,limit=1] add red");
    for (selector, found) in [
        ("@e[tag=red]", 2),
        ("@e[tag=red,tag=big]", 1),
        ("@e[tag=red,tag=!big]", 1),
        ("@e[tag=!red]", 1),
        ("@e[tag=]", 1),
        ("@e[tag=!]", 2),
        ("@a[tag=big]", 1),
    ] {
        let victims = run(&mut game, &format!("tag {selector} add seen_{found}"));
        let many = found.to_string();
        let done = match victims.as_slice() {
            [line] => line.contains(&many) || found == 1,
            _ => false,
        };
        assert!(done, "{selector}: {victims:?}");
        let undone = run(&mut game, &format!("tag @e remove seen_{found}"));
        assert_eq!(undone.len(), 1);
    }
}

#[test]
fn an_entity_holds_no_more_than_1024_tags() {
    let (mut game, id) = with_cows();
    for n in 0..1024 {
        run(&mut game, &format!("tag p1 add t{n}"));
    }
    check(&mut game, "tag p1 add last", "commands.tag.add.failed", &[]);
    assert_eq!(
        super::strings(game.players[&id].player.tags()).count(),
        1024
    );
}

#[test]
fn an_item_is_tagged_and_saved_with_what_a_new_one_holds() {
    let (mut game, _) = with_cows();
    run(&mut game, "summon item 1 -60 1 {Item:{id:'stone',count:1}}");
    let added = "commands.tag.add.success.single";
    check(
        &mut game,
        "tag @e[type=item] add loot",
        added,
        &["loot", "Stone"],
    );
    let found = "commands.tag.list.single.success";
    let line = "tag @e[tag=loot] list";
    check(&mut game, line, found, &["Stone", "1", "loot"]);
    let item = game.items().iter().next().expect("the item");
    let mut bare = item.clone();
    let saved = item.save();
    assert!(matches!(saved.get("Tags"), Some(Tag::List(list)) if list.len() == 1));
    bare.set_tags(Tag::List(Vec::new()));
    assert_eq!(bare.save().len(), saved.len());
}

#[test]
fn a_player_keeps_their_tags_when_they_respawn() {
    let (mut game, id) = world(GameType::Survival, &[]);
    run(&mut game, "tag p1 add red");
    run(&mut game, "kill p1");
    game.tick();
    game.input(id, Input::ClientCommand(0)).unwrap();
    game.tick();
    assert!(game.players[&id].player.health > 0.0);
    let line = "tag p1 list";
    let found = "commands.tag.list.single.success";
    check(&mut game, line, found, &["p1", "1", "red"]);
}

/// Another operator is told of what is added, not of what is listed.
#[test]
fn the_other_operators_are_told_of_changes_only() {
    let (mut game, id) = with_cows();
    let other = arrive(&mut game, GameType::Survival, 2);
    game.set_command_rules(CommandRules {
        operators: [(1, 2), (2, 2)].into_iter().collect(),
        ..Default::default()
    });
    game.tick();
    let mut told = |line: &str| {
        game.take_out(other);
        game.input(id, Input::ChatCommand(line.to_owned())).unwrap();
        game.tick();
        let outs = game.take_out(other);
        outs.iter()
            .filter(
                |out| matches!(out, Out::Packet(b) if b.windows(12).any(|w| w == b"commands.tag")),
            )
            .count()
    };
    assert_eq!(told("tag @e[type=cow] add herd"), 1);
    assert_eq!(told("tag @e[type=cow] remove herd"), 1);
    assert_eq!(told("tag @e[type=cow] list"), 0);
}

#[test]
fn level_2_is_needed() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let line = Input::ChatCommand("tag @s add red".to_owned());
    game.input(id, line).unwrap();
    game.tick();
    assert!(game.players[&id].player.tags().is_none());
}
