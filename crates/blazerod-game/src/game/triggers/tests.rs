//! Each trigger from where it happens to the advancement it gives.

use std::collections::HashMap;
use std::sync::Arc;

use blazerod_world::save::GameType;

use crate::advancements::tree::of;
use crate::game::movement::tests::{advance, world};
use crate::game::{CommandRules, Game, Input};

const NETHER: &str = "minecraft:the_nether";
const OVERWORLD: &str = "minecraft:overworld";

fn two_dimensions() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.set_command_rules(CommandRules {
        operators: HashMap::from([(1, 4)]),
        ..CommandRules::default()
    });
    assert!(game.open_dimension(NETHER));
    game.take_out(id);
    (game, id)
}

fn go(game: &mut Game, id: i32, dimension: &str, at: [f64; 3]) {
    let [x, y, z] = at;
    let command = format!("execute in {dimension} run tp @s {x} {y} {z}");
    game.input(id, Input::ChatCommand(command)).unwrap();
}

fn with_player<T>(game: &mut Game, id: i32, run: impl FnOnce(&mut Game) -> T) -> T {
    let dimension = game.elsewhere(id).unwrap_or(game.dimension);
    game.in_level(dimension, run).unwrap()
}

fn position(game: &mut Game, id: i32) -> [f64; 3] {
    with_player(game, id, |game| game.players[&id].player.position)
}

fn entered(game: &mut Game, id: i32) -> Option<[f64; 3]> {
    with_player(game, id, |game| game.players[&id].player.entered_nether)
}

fn has(game: &mut Game, id: i32, name: &str) -> bool {
    let tree = game.advancement_tree.clone();
    let node = tree
        .iter()
        .find(|node| node.id == format!("minecraft:{name}"));
    let node = node.expect(name);
    with_player(game, id, |game| {
        let mine = &game.players[&id].player.advancements;
        node.done(|one| mine.met(&node.id, one).is_some())
    })
}

#[test]
fn a_dimension_entered_is_earned_and_the_place_left_is_kept() {
    let (mut game, id) = two_dimensions();
    let left = position(&mut game, id);
    assert!(!has(&mut game, id, "story/enter_the_nether"));
    go(&mut game, id, NETHER, [10.5, 40.0, -3.5]);
    assert!(has(&mut game, id, "story/enter_the_nether"));
    assert!(has(&mut game, id, "nether/root"));
    assert!(!has(&mut game, id, "story/enter_the_end"));
    assert_eq!(entered(&mut game, id), Some(left));
    go(&mut game, id, OVERWORLD, left);
    assert_eq!(entered(&mut game, id), None);
    assert!(!has(&mut game, id, "nether/fast_travel"));
}

/// 7,000 blocks in any direction of the ground, up and down not counted.
#[test]
fn the_way_through_the_nether_is_measured_on_the_ground() {
    for (x, y, z, earned) in [
        (7000.0, 0.0, 0.0, true),
        (6999.0, 0.0, 0.0, false),
        (-7000.0, 0.0, 0.0, true),
        (0.0, 0.0, -7000.0, true),
        (0.0, 0.0, 6999.0, false),
        (4950.0, 0.0, -4950.0, true),
        (6999.0, 200.0, 0.0, false),
    ] {
        let (mut game, id) = two_dimensions();
        let left = position(&mut game, id);
        go(&mut game, id, NETHER, [0.5, 40.0, 0.5]);
        let back = [left[0] + x, left[1] + y, left[2] + z];
        go(&mut game, id, OVERWORLD, back);
        let found = has(&mut game, id, "nether/fast_travel");
        assert_eq!(found, earned, "{x} {y} {z}");
        assert_eq!(entered(&mut game, id), None);
    }
}

/// Who dies there goes back to respawn: nothing was travelled.
#[test]
fn a_respawn_is_no_way_through_the_nether() {
    let (mut game, id) = two_dimensions();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.position = [9000.5, -60.0, 0.5];
    go(&mut game, id, NETHER, [0.5, 40.0, 0.5]);
    // Nothing hurts who has not loaded.
    for _ in 0..70 {
        game.tick();
    }
    let kill = Input::ChatCommand("kill @s".into());
    game.input(id, kill).unwrap();
    for _ in 0..25 {
        game.tick();
    }
    game.input(id, Input::ClientCommand(0)).unwrap();
    for _ in 0..3 {
        advance(&mut game, &[]);
    }
    assert_eq!(game.elsewhere(id), None);
    assert!(!has(&mut game, id, "nether/fast_travel"));
    assert_eq!(entered(&mut game, id), Some([9000.5, -60.0, 0.5]));
}

/// With a tree of its own: `from` is looked at, and an advancement done by one criterion of
/// two is given no other.
#[test]
fn a_criterion_waits_for_its_dimensions_and_a_done_one_for_nothing() {
    let (mut game, id) = two_dimensions();
    let either = r#"{"criteria":{
        "there":{"trigger":"minecraft:changed_dimension","conditions":{"to":"minecraft:the_nether"}},
        "back":{"trigger":"minecraft:changed_dimension","conditions":{"from":"minecraft:the_nether"}}},
        "requirements":[["there","back"]]}"#;
    let from = r#"{"criteria":{"back":{"trigger":"minecraft:changed_dimension",
        "conditions":{"from":"minecraft:the_nether"}}}}"#;
    let tree = of(&[
        ("minecraft:test/either", either),
        ("minecraft:test/from", from),
    ]);
    game.advancement_tree = Arc::new(tree);
    let left = position(&mut game, id);
    go(&mut game, id, NETHER, [0.5, 40.0, 0.5]);
    assert!(has(&mut game, id, "test/either"));
    assert!(!has(&mut game, id, "test/from"));
    go(&mut game, id, OVERWORLD, left);
    assert!(has(&mut game, id, "test/from"));
    with_player(&mut game, id, |game| {
        let mine = &game.players[&id].player.advancements;
        assert!(mine.met("minecraft:test/either", "back").is_none());
    });
}
