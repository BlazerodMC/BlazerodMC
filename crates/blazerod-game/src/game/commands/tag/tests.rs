use blazerod_nbt::Tag;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::game::commands::CommandRules;
use crate::game::movement::tests::{arrive, world};
use crate::game::{Game, Input, Out};
use crate::item_entity::ItemEntity;
use crate::mob::Mob;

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
    // Nothing is left in the files, not even an empty list.
    assert!(game.players[&id].player.tags().is_none());
    run(&mut game, "tag @e remove herd");
    assert!(game.mobs().iter().all(|cow| cow.tag("Tags").is_none()));
}

#[test]
fn a_selector_asks_for_a_tag_for_its_absence_or_for_none() {
    let (mut game, id) = with_cows();
    run(&mut game, "tag p1 add red");
    run(&mut game, "tag p1 add big");
    run(&mut game, "tag @e[type=cow,limit=1] add red");
    let cow = game.mobs().iter().next().expect("a cow").id;
    // Whom each selector finds: the player, the tagged cow and the other one.
    let mut cows: Vec<i32> = game.mobs().iter().map(|mob| mob.id).collect();
    cows.sort_by_key(|&id| game.entity_tags(id).is_none());
    assert!(cows.contains(&cow));
    let entities = [id, cows[0], cows[1]];
    for (selector, found) in [
        ("@e[tag=red]", [true, true, false]),
        ("@e[tag=red,tag=big]", [true, false, false]),
        ("@e[tag=red,tag=!big]", [false, true, false]),
        ("@e[tag=!red]", [false, false, true]),
        ("@e[tag=]", [false, false, true]),
        ("@e[tag=!]", [true, true, false]),
        ("@a[tag=big]", [true, false, false]),
    ] {
        run(&mut game, &format!("tag {selector} add probe"));
        let probed = entities.map(|id| super::tagged(game.entity_tags(id), "probe"));
        assert_eq!(probed, found, "{selector}");
        run(&mut game, "tag @e remove probe");
    }
}

#[test]
fn the_tags_are_listed_in_order_and_nobody_is_said_to_be_nobody() {
    let (mut game, _) = with_cows();
    for name in ["f", "c", "a", "e", "b", "d"] {
        run(&mut game, &format!("tag p1 add {name}"));
    }
    let list = "commands.tag.list.single.success";
    check(
        &mut game,
        "tag p1 list",
        list,
        &["p1", "6", "a, b, c, d, e, f"],
    );
    let nobody = "argument.entity.notfound.entity";
    check(&mut game, "tag nobody add a", nobody, &[]);
    check(&mut game, "tag nobody list", nobody, &[]);
}

#[test]
fn a_new_item_is_saved_whole_when_it_is_tagged() {
    let stack = crate::crafting::stack(blazerod_data::Item::STONE, 1, None);
    let mut item = ItemEntity::new(1, 1, [0.0; 3], [0.0; 3], stack);
    let untouched = item.save().len();
    item.set_tags(Tag::List(vec![Tag::String("loot".into())]));
    assert_eq!(item.save().len(), untouched + 1);
    item.set_tags(Tag::List(Vec::new()));
    assert_eq!(item.save().len(), untouched);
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
    assert!(bare.save().get("Tags").is_none());
    assert_eq!(bare.save().len(), saved.len() - 1);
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

/// A list which a file or `/summon` gave is read no further than the limit.
#[test]
fn a_creature_with_more_than_1024_tags_is_not_found_by_the_last() {
    let (mut game, _) = world(GameType::Survival, &[]);
    run(&mut game, "summon cow 3 -60 3");
    let cow = game.mobs().iter().next().expect("a cow").id;
    let many = (0..1025).map(|n| Tag::String(format!("t{n}").as_str().into()));
    let cow = game.entities.store.get_mut::<Mob>(cow).unwrap();
    cow.set_tags(Tag::List(many.collect()));
    let none = "argument.entity.notfound.entity";
    check(&mut game, "tag @e[tag=t1024] add x", none, &[]);
    let line = "tag @e[type=cow,tag=t1023] remove t0";
    let removed = "commands.tag.remove.success.single";
    check(&mut game, line, removed, &["t0", "Cow"]);
}

#[test]
fn level_2_is_needed() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let line = Input::ChatCommand("tag @s add red".to_owned());
    game.input(id, line).unwrap();
    game.tick();
    assert!(game.players[&id].player.tags().is_none());
}
