//! The chest of a boat, through what a player does (`game/boats/cargo.rs`).

use blazerod_data::{EntityType, Item};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::{ContainerInput, PlayerCommandAction};

use super::tests::{accept, boat, told, use_it};
use crate::boat::Boat;
use crate::game::mobs::tests::{ready, run};
use crate::game::tests::join;
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};

/// The first slot of the chest, and the first of the main inventory and of the hotbar below it.
const CHEST: i16 = 0;
const STORAGE: i16 = 27;

/// A chest boat two blocks south of a player in survival who holds nothing but five diamonds
/// in the main inventory.
fn beside_a_chest_boat() -> (Game, i32, i32) {
    let (mut game, player) = ready();
    accept(&mut game, player);
    run(&mut game, "gamemode survival @a");
    let [x, floor, z] = game.players[&player].player.position;
    let at = format!("{x} {floor} {}", z + 2.0);
    run(&mut game, &format!("summon oak_chest_boat {at}"));
    game.tick();
    let boat = game.boats().iter().next().unwrap().id;
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.inventory_mut().slots[9] = Slot::Stack(Stack::plain(Item::DIAMOND, 5));
    (game, player, boat)
}

fn sneak_use(game: &mut Game, player: i32, target: i32) {
    game.input(player, Input::Sneak(true)).unwrap();
    use_it(game, player, target);
    game.input(player, Input::Sneak(false)).unwrap();
}

fn click(game: &mut Game, player: i32, slot: i16) {
    let input = Input::Click {
        container: game.players[&player].window_id(),
        slot,
        button: 0,
        input: ContainerInput::Pickup,
        seen: Default::default(),
    };
    game.input(player, input).unwrap();
}

fn count(slot: &Slot) -> i32 {
    match slot {
        Slot::Stack(stack) if stack.kind.item == Item::DIAMOND => stack.count,
        _ => 0,
    }
}

fn in_chest(game: &Game, id: i32) -> i32 {
    boat(game, id)
        .cargo
        .as_ref()
        .map_or(0, |held| count(&held[0]))
}

fn cursor(game: &Game, player: i32) -> i32 {
    let held = game.players[&player].player.inventory().cursor;
    held.filter(|stack| stack.kind.item == Item::DIAMOND)
        .map_or(0, |stack| stack.count)
}

#[test]
fn who_sneaks_opens_the_chest_and_what_is_put_there_stays() {
    let (mut game, player, id) = beside_a_chest_boat();
    game.take_out(player);
    sneak_use(&mut game, player, id);
    let menus = told(&mut game, player, |packet| match packet {
        Clientbound::OpenScreen(screen) => Some(screen.menu.0),
        _ => None,
    });
    assert_eq!(menus, [2]);
    assert_eq!(game.players[&player].riding(), None);
    click(&mut game, player, STORAGE);
    click(&mut game, player, CHEST);
    assert_eq!(in_chest(&game, id), 5);
    game.input(player, Input::CloseContainer).unwrap();
    sneak_use(&mut game, player, id);
    click(&mut game, player, CHEST);
    assert_eq!((in_chest(&game, id), cursor(&game, player)), (0, 5));
}

#[test]
fn one_sits_ahead_of_the_chest_and_opens_it_with_the_inventory_key() {
    let (mut game, player, id) = beside_a_chest_boat();
    let ask = || Input::Command(PlayerCommandAction::OpenInventory);
    game.input(player, ask()).unwrap();
    assert_eq!(game.players[&player].open_vehicle(), None);
    use_it(&mut game, player, id);
    assert_eq!(game.players[&player].riding(), Some(id));
    let [_, _, z] = game.players[&player].player.position;
    let ahead = z - boat(&game, id).position[2];
    assert!((ahead - f64::from(0.15_f32)).abs() < 1.0e-6, "{ahead}");
    game.input(player, ask()).unwrap();
    assert_eq!(game.players[&player].open_vehicle(), Some(id));
}

#[test]
fn a_taken_boat_shows_its_chest_and_both_see_one_another_at_work() {
    let (mut game, player, id) = beside_a_chest_boat();
    use_it(&mut game, player, id);
    accept(&mut game, player);
    let other = join(&mut game, 2);
    accept(&mut game, other);
    // There is one seat: who finds it taken gets the chest.
    use_it(&mut game, other, id);
    assert_eq!(game.players[&other].riding(), None);
    assert_eq!(game.players[&other].open_vehicle(), Some(id));
    game.input(player, Input::Command(PlayerCommandAction::OpenInventory))
        .unwrap();
    click(&mut game, player, STORAGE);
    game.take_out(other);
    click(&mut game, player, CHEST);
    let shown = told(&mut game, other, |packet| match packet {
        Clientbound::ContainerSetSlot(_) | Clientbound::ContainerSetContent(_) => Some(()),
        _ => None,
    });
    game.tick();
    let shown = !shown.is_empty()
        || !told(&mut game, other, |packet| match packet {
            Clientbound::ContainerSetSlot(_) | Clientbound::ContainerSetContent(_) => Some(()),
            _ => None,
        })
        .is_empty();
    assert!(shown);
    // What the other took since is not handed out twice.
    click(&mut game, other, CHEST);
    click(&mut game, player, CHEST);
    let total = cursor(&game, player) + cursor(&game, other) + in_chest(&game, id);
    assert_eq!(total, 5);
    assert_eq!(cursor(&game, other), 5);
}

fn dropped(game: &Game) -> (i32, i32) {
    let items = game.items();
    let live = items.iter().filter(|item| !item.removed);
    live.fold((0, 0), |(diamonds, boats), item| {
        let count = item.stack.count;
        match item.stack.kind.item {
            Item::DIAMOND => (diamonds + count, boats),
            Item::OAK_CHEST_BOAT => (diamonds, boats + count),
            _ => (diamonds, boats),
        }
    })
}

#[test]
fn a_broken_boat_spills_its_chest_once_and_shuts_it() {
    let (mut game, player, id) = beside_a_chest_boat();
    sneak_use(&mut game, player, id);
    click(&mut game, player, STORAGE);
    click(&mut game, player, CHEST);
    game.break_boat(id, true);
    game.take_out(player);
    // Before the window is closed, a click gets nothing out of it.
    click(&mut game, player, CHEST);
    assert_eq!(cursor(&game, player), 0);
    assert_eq!(game.players[&player].open_vehicle(), None);
    assert_eq!(dropped(&game), (5, 1));
    let closed = told(&mut game, player, |packet| match packet {
        Clientbound::ContainerClose(_) => Some(()),
        _ => None,
    });
    assert_eq!(closed.len(), 1);
}

#[test]
fn a_window_closes_when_the_boat_is_far_or_gone() {
    let (mut game, player, id) = beside_a_chest_boat();
    sneak_use(&mut game, player, id);
    game.tick();
    assert_eq!(game.players[&player].open_vehicle(), Some(id));
    game.entities.store.get_mut::<Boat>(id).unwrap().position[2] += 8.0;
    game.tick();
    assert_eq!(game.players[&player].open_vehicle(), None);
    // Too far to open it, too.
    game.open_cargo(player, id);
    game.tick();
    assert_eq!(game.players[&player].open_vehicle(), None);
}

#[test]
fn with_entity_drops_off_nothing_is_spilled() {
    let (mut game, player, id) = beside_a_chest_boat();
    sneak_use(&mut game, player, id);
    click(&mut game, player, STORAGE);
    click(&mut game, player, CHEST);
    run(&mut game, "gamerule entity_drops false");
    game.break_boat(id, true);
    assert_eq!(dropped(&game), (0, 0));
}

#[test]
fn what_a_chest_boat_holds_is_saved_with_it() {
    let (mut game, player, id) = beside_a_chest_boat();
    sneak_use(&mut game, player, id);
    click(&mut game, player, STORAGE);
    click(&mut game, player, CHEST);
    let saved = boat(&game, id).save();
    let loaded = Boat::load(1, &saved, 1).unwrap();
    assert_eq!(loaded.kind, EntityType::OAK_CHEST_BOAT);
    assert_eq!(count(&loaded.cargo.unwrap()[0]), 5);
    // A plain boat has no chest.
    let raft = Boat::new(1, 1, EntityType::BAMBOO_RAFT, [0.0; 3]);
    assert!(raft.cargo.is_none() && raft.save().get("Items").is_none());
}

#[test]
fn a_chest_with_a_table_still_to_draw_stays_shut_and_keeps_it() {
    let (mut game, player, id) = beside_a_chest_boat();
    let mut saved = boat(&game, id).save();
    let table = Tag::String("minecraft:chests/abandoned_mineshaft".into());
    saved.insert("LootTable", table.clone());
    let loaded = Boat::load(id, &saved, 1).unwrap();
    assert!(loaded.cargo.is_none());
    assert_eq!(loaded.save().get("LootTable"), Some(&table));
    *game.entities.store.get_mut::<Boat>(id).unwrap() = loaded;
    sneak_use(&mut game, player, id);
    assert_eq!(game.players[&player].open_vehicle(), None);
}
