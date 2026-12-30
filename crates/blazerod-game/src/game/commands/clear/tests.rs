use blazerod_data::Item;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use super::*;
use crate::game::movement::tests::{arrive, world};
use crate::game::{Input, Out};
use crate::inventory::Slot;

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

fn stack(name: &str, count: i32) -> Slot {
    let item = Item::from_name(name).unwrap();
    Slot::Stack(crate::crafting::stack(item, count, None))
}

fn put(game: &mut Game, id: i32, slot: usize, name: &str, count: i32) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[slot] = stack(name, count);
}

/// The slots in use, with what they hold.
fn held(game: &Game, id: i32) -> Vec<(usize, &'static str, i32)> {
    let inventory = game.players[&id].player.inventory();
    let slots = inventory.slots.iter().enumerate();
    let stacks = slots.filter_map(|(at, slot)| match slot {
        Slot::Stack(stack) => Some((at, stack.kind.item.name(), stack.count)),
        _ => None,
    });
    stacks.collect()
}

fn equipped() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    put(&mut game, id, 0, "minecraft:oak_planks", 10);
    put(&mut game, id, 36, "minecraft:iron_boots", 1);
    put(&mut game, id, 40, "minecraft:birch_planks", 5);
    put(&mut game, id, 42, "minecraft:oak_planks", 3);
    (game, id)
}

#[test]
fn everything_goes_without_a_filter() {
    let (mut game, id) = equipped();
    assert_eq!(
        run(&mut game, "clear p1"),
        said("commands.clear.success.single", &["19", "p1"])
    );
    assert_eq!(held(&game, id), []);
    assert_eq!(
        run(&mut game, "clear p1"),
        said("clear.failed.single", &["p1"])
    );
}

#[test]
fn a_filter_chooses_and_a_count_bounds() {
    let (mut game, id) = equipped();
    let test = said("commands.clear.test.single", &["18", "p1"]);
    assert_eq!(run(&mut game, "clear p1 #planks 0"), test);
    assert_eq!(held(&game, id).len(), 4);
    let done = said("commands.clear.success.single", &["12", "p1"]);
    assert_eq!(run(&mut game, "clear p1 #minecraft:planks 12"), done);
    // In the order of the slots: the first whole, then part of the next.
    let left = [
        (36, "minecraft:iron_boots", 1),
        (40, "minecraft:birch_planks", 3),
        // What the planks left in the grid give.
        (41, "minecraft:oak_button", 1),
        (42, "minecraft:oak_planks", 3),
    ];
    assert_eq!(held(&game, id), left);
    let done = said("commands.clear.success.single", &["1", "p1"]);
    assert_eq!(run(&mut game, "clear p1 iron_boots"), done);
    assert_eq!(
        run(&mut game, "clear p1 stone"),
        said("clear.failed.single", &["p1"])
    );
    let done = said("commands.clear.success.single", &["6", "p1"]);
    assert_eq!(run(&mut game, "clear p1 *"), done);
}

#[test]
fn the_stack_on_the_mouse_and_the_crafting_result_go_too() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    let inventory = player.inventory_mut();
    let oak = Item::from_name("minecraft:oak_log").unwrap();
    inventory.cursor = Some(crate::crafting::stack(oak, 4, None));
    inventory.slots[42] = stack("minecraft:oak_log", 1);
    // The last cell of the grid.
    inventory.slots[45] = stack("minecraft:stick", 2);
    // Planks in the result, which the grid gives: not counted, and gone with the log.
    inventory.slots[41] = stack("minecraft:oak_planks", 4);
    let done = said("commands.clear.success.single", &["7", "p1"]);
    assert_eq!(run(&mut game, "clear p1"), done);
    assert_eq!(held(&game, id), []);
    assert!(game.players[&id].player.inventory().cursor.is_none());
}

#[test]
fn several_players_are_counted_apart() {
    let (mut game, id) = equipped();
    let other = arrive(&mut game, GameType::Survival, 2);
    let one = said("commands.clear.test.single", &["19", "p1"]);
    assert_eq!(run(&mut game, "clear @a * 0"), one);
    put(&mut game, other, 0, "minecraft:stone", 1);
    let both = said("commands.clear.success.multiple", &["20", "2"]);
    assert_eq!(run(&mut game, "clear @a"), both);
    assert_eq!(held(&game, id), []);
    assert_eq!(
        run(&mut game, "clear @a"),
        said("clear.failed.multiple", &["2"])
    );
}

#[test]
fn without_targets_the_sender_is_cleared() {
    let (mut game, _) = equipped();
    assert_eq!(
        run(&mut game, "clear"),
        said("permissions.requires.player", &[])
    );
}

#[test]
fn a_cleared_player_is_sent_their_inventory_again() {
    let (mut game, id) = equipped();
    for _ in 0..30 {
        game.tick();
    }
    game.take_out(id);
    run(&mut game, "clear p1");
    for _ in 0..30 {
        game.tick();
    }
    let sent = game.take_out(id);
    let told = sent.iter().any(|out| {
        let Out::Packet(bytes) = out else {
            return false;
        };
        matches!(Packet::decode(bytes), Ok(Packet::ContainerSetContent(_)))
    });
    assert!(told);
}

#[test]
fn who_sees_a_cleared_player_is_told_of_the_armor() {
    let (mut game, id) = equipped();
    let other = arrive(&mut game, GameType::Survival, 2);
    // What was put in the slots above is worn for the others too.
    game.players.get_mut(&id).unwrap().body.equipment.touch();
    // Until each sees the other.
    for _ in 0..4 {
        for player in [id, other] {
            game.input(player, Input::ChunkBatch(64.0)).unwrap();
            // A step, so that who sees whom is examined again.
            let at = [0.5 + f64::from(player) / 100.0, -60.0, 0.5];
            crate::game::movement::tests::go(&mut game, player, at, true);
            game.update_view(player);
        }
        game.tick();
    }
    game.take_out(other);
    run(&mut game, "clear p1");
    for _ in 0..3 {
        game.tick();
    }
    let sent = game.take_out(other);
    let told = sent.iter().any(|out| {
        let Out::Packet(bytes) = out else {
            return false;
        };
        matches!(Packet::decode(bytes), Ok(Packet::SetEquipment(_)))
    });
    assert!(told);
}
