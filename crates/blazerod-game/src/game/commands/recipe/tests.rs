//! The book through what a player and the console do.

use blazerod_data::recipes::{BOOK, book_index};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::serverbound::RecipeBookType;
use blazerod_text::english_message;
use blazerod_world::save::{GameType, Spawn};

use crate::game::movement::tests::{arrive_as, world};
use crate::game::{Game, Input, Out};
use crate::player::{JoinRules, Player};

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

/// A player in the world with an empty book: the first tick taught the crafting table.
fn blank() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    run(&mut game, "recipe take p1 *");
    game.take_out(id);
    (game, id)
}

/// The packets of the recipe book waiting for `id`, those of an addition as their number and
/// whether they replace the book, those of a removal as their number.
fn book_packets(game: &mut Game, id: i32) -> Vec<String> {
    let out = game.take_out(id);
    let described = out.iter().filter_map(|out| {
        let Out::Packet(body) = out else {
            return None;
        };
        match Packet::decode(body).unwrap() {
            Packet::RecipeBookAdd(add) => {
                Some(format!("add {} {}", add.entries.count, add.replace))
            }
            Packet::RecipeBookRemove(remove) => Some(format!("remove {}", remove.recipes.0.len())),
            _ => None,
        }
    });
    described.collect()
}

fn book(game: &Game, id: i32) -> blazerod_nbt::Compound {
    let file = game.players[&id].player.save(1);
    let Some(Tag::Compound(book)) = file.get("recipeBook") else {
        panic!("a book");
    };
    book.clone()
}

#[test]
fn a_recipe_is_given_and_taken_once() {
    let (mut game, id) = blank();
    assert_eq!(
        run(&mut game, "recipe give p1 stick"),
        said("commands.recipe.give.success.single", &["1", "p1"])
    );
    assert_eq!(book_packets(&mut game, id), ["add 1 false"]);
    assert_eq!(
        run(&mut game, "recipe give p1 minecraft:stick"),
        said("commands.recipe.give.failed", &[])
    );
    assert_eq!(book_packets(&mut game, id), [""; 0]);
    let names = Tag::List(vec![Tag::String("minecraft:stick".into())]);
    assert_eq!(book(&game, id).get("recipes"), Some(&names));
    assert_eq!(
        run(&mut game, "recipe take p1 stick"),
        said("commands.recipe.take.success.single", &["1", "p1"])
    );
    assert_eq!(book_packets(&mut game, id), ["remove 1"]);
    assert_eq!(
        run(&mut game, "recipe take p1 stick"),
        said("commands.recipe.take.failed", &[])
    );
    assert_eq!(book(&game, id).get("recipes"), Some(&Tag::List(Vec::new())));
}

/// Every display of the book is counted, and only the players who learned something.
#[test]
fn every_recipe_goes_to_every_player() {
    let (mut game, first) = blank();
    let second = crate::game::tests::join(&mut game, 2);
    let all: usize = BOOK.iter().map(|recipe| recipe.displays.len()).sum();
    run(&mut game, "recipe give p2 stick");
    game.take_out(first);
    game.take_out(second);
    let total = (2 * all - 1).to_string();
    assert_eq!(
        run(&mut game, "recipe give @a *"),
        said("commands.recipe.give.success.multiple", &[&total, "2"])
    );
    assert_eq!(book_packets(&mut game, first), [format!("add {all} false")]);
    let rest = format!("add {} false", all - 1);
    assert_eq!(book_packets(&mut game, second), [rest]);
    // Who has nothing to lose is not counted.
    run(&mut game, "recipe take p2 *");
    assert_eq!(
        run(&mut game, "recipe take @a *"),
        said(
            "commands.recipe.take.success.single",
            &[&all.to_string(), "p1"]
        )
    );
}

#[test]
fn a_recipe_which_does_not_exist_is_refused() {
    let (mut game, id) = blank();
    // A special recipe is one of them.
    for name in ["minecraft:nothing", "minecraft:armor_dye", "repair_item"] {
        let full = format!("minecraft:{}", name.trim_start_matches("minecraft:"));
        let lines = run(&mut game, &format!("recipe give p1 {name}"));
        let error = english_message("argument.resource.not_found", &[&full, "minecraft:recipe"]);
        assert!(lines[0].contains(&error), "{lines:?}");
    }
    assert_eq!(book_packets(&mut game, id), [""; 0]);
}

/// What the client says of its book is kept, and sent again on the next login.
#[test]
fn what_the_client_changes_is_saved() {
    let (mut game, id) = blank();
    run(&mut game, "recipe give p1 stick");
    let stick = &BOOK[usize::from(book_index("minecraft:stick").unwrap())];
    let seen = Input::RecipeSeen(stick.first_display.into());
    game.input(id, seen).unwrap();
    let settings = Input::BookSettings {
        book: RecipeBookType::BlastFurnace,
        open: true,
        filtering: false,
    };
    game.input(id, settings).unwrap();
    let saved = book(&game, id);
    assert_eq!(saved.get("toBeDisplayed"), Some(&Tag::List(Vec::new())));
    assert_eq!(saved.get("isBlastingFurnaceGuiOpen"), Some(&Tag::Byte(1)));
    assert_eq!(saved.get("isFurnaceGuiOpen"), None);
}

/// The settings and the recipes of the player file are those sent at login.
#[test]
fn the_saved_book_is_sent_at_login() {
    let (mut game, id) = blank();
    run(&mut game, "recipe give p1 stick");
    let opened = Input::BookSettings {
        book: RecipeBookType::Furnace,
        open: true,
        filtering: false,
    };
    game.input(id, opened).unwrap();
    game.tick();
    let file = game.players[&id].player.save(1);
    let spawn = Spawn::default();
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &spawn,
        random_yaw: 0.0,
    };
    let player = Player::join(Some(file), &rules, |_, _| [0.5, -60.0, 0.5]);
    let again = arrive_as(&mut game, player.unwrap(), 2);
    let mut sent = Vec::new();
    for out in game.take_out(again) {
        let Out::Packet(body) = out else {
            continue;
        };
        match Packet::decode(&body).unwrap() {
            Packet::RecipeBookSettings(settings) => {
                assert!(settings.furnace.open && !settings.furnace.filtering);
                assert!(!settings.crafting.open);
                sent.push("settings".to_owned());
            }
            Packet::RecipeBookAdd(add) => {
                sent.push(format!("add {} {}", add.entries.count, add.replace));
            }
            _ => {}
        }
    }
    assert_eq!(sent, ["settings", "add 1 true"]);
}
