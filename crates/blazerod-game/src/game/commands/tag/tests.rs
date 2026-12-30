use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::game::movement::tests::world;
use crate::game::{Game, Input};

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
fn level_2_is_needed() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let line = Input::ChatCommand("tag @s add red".to_owned());
    game.input(id, line).unwrap();
    game.tick();
    assert!(game.players[&id].player.tags().is_none());
}
