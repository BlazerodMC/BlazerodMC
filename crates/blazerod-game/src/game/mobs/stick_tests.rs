//! A strider steered with a warped fungus on a stick.

use blazerod_data::{EntityType, Item};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_world::save::GameType;

use super::tests::{ready, run};
use crate::game::{Game, Input, Out};
use crate::inventory::{Slot, Stack};
use crate::mob::Mob;

const SADDLED: &str =
    "summon strider 2.5 -60 0.5 {equipment:{saddle:{id:\"minecraft:saddle\",count:1}}}";

/// The client takes the place it was put at.
fn accept(game: &mut Game, player: i32) {
    let playing = &game.players[&player];
    if playing.awaits_teleport() {
        let accept = Input::AcceptTeleport {
            id: playing.teleport_id(),
            position: playing.player.position,
            rotation: [0.0; 2],
        };
        game.input(player, accept).unwrap();
    }
}

/// A player in survival on a saddled strider, holding `item`.
fn riding(item: Item) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.game_mode = GameType::Survival;
    playing.player.abilities.instabuild = false;
    run(&mut game, SADDLED);
    let id = game.mobs().iter().next().unwrap().id;
    game.board_mob(player, id);
    hold(&mut game, player, Stack::plain(item, 1));
    game.tick();
    // The teleport onto the seat is accepted.
    accept(&mut game, player);
    game.tick();
    game.take_out(player);
    (game, player, id)
}

fn hold(game: &mut Game, player: i32, stack: Stack) {
    let playing = game.players.get_mut(&player).unwrap();
    let slot = playing.hand_slot(false);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(stack);
}

fn held(game: &Game, player: i32) -> Stack {
    let playing = &game.players[&player];
    match &playing.player.inventory().slots[playing.hand_slot(false)] {
        Slot::Stack(stack) => stack.clone(),
        other => panic!("{other:?}"),
    }
}

fn strider(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).unwrap()
}

fn used(game: &mut Game, player: i32) {
    let used = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [0.0; 2],
    };
    game.input(player, used).unwrap();
}

fn moved(game: &mut Game, player: i32, position: [f64; 3]) {
    let moved = Input::MoveVehicle {
        position,
        rotation: [90.0, 0.0],
        on_ground: true,
    };
    game.input(player, moved).unwrap();
}

#[test]
fn the_client_of_who_holds_the_stick_moves_the_strider() {
    let (mut game, player, id) = riding(Item::WARPED_FUNGUS_ON_A_STICK);
    assert!(strider(&game, id).steering.steered);
    moved(&mut game, player, [3.0, -60.0, 0.5]);
    assert_eq!(strider(&game, id).position, [3.0, -60.0, 0.5]);
    assert_eq!(strider(&game, id).yaw, 90.0);
    // It goes nowhere by itself.
    for _ in 0..40 {
        game.tick();
    }
    assert_eq!(strider(&game, id).position, [3.0, -60.0, 0.5]);
    assert!((game.players[&player].player.position[0] - 3.0).abs() < 1.0e-9);
    // Into the ground, and too far at once, are refused.
    for wrong in [[3.0, -62.0, 0.5], [40.0, -60.0, 0.5]] {
        moved(&mut game, player, wrong);
        assert_eq!(strider(&game, id).position, [3.0, -60.0, 0.5], "{wrong:?}");
    }
}

#[test]
fn who_holds_something_else_does_not_steer() {
    let (mut game, player, id) = riding(Item::STICK);
    assert!(!strider(&game, id).steering.steered);
    let at = strider(&game, id).position;
    moved(&mut game, player, [4.0, -60.0, 0.5]);
    assert_eq!(strider(&game, id).position, at);
}

#[test]
fn a_boost_wears_the_stick_and_ends_by_itself() {
    let (mut game, player, id) = riding(Item::WARPED_FUNGUS_ON_A_STICK);
    used(&mut game, player);
    let total = strider(&game, id).steering.boost_total;
    assert!((140..=700).contains(&total), "{total}");
    let told = super::data(strider(&game, id));
    assert!(told.contains(&(18, EntityValue::Int(total))), "{told:?}");
    let damage = |game: &Game| {
        let entry = held(game, player).entry();
        match entry.get("components") {
            Some(Tag::Compound(set)) => set.get("minecraft:damage").and_then(Tag::as_int),
            _ => None,
        }
    };
    assert_eq!(damage(&game), Some(1));
    // No second one meanwhile.
    used(&mut game, player);
    assert_eq!(damage(&game), Some(1));
    let saved = strider(&game, id).save();
    let read = Mob::load(99, &saved, 5).unwrap();
    assert_eq!(read.steering.boost_total, total);
    for _ in 0..total + 2 {
        game.tick();
    }
    assert_eq!(strider(&game, id).steering.boost_total, 0);
}

#[test]
fn the_stick_which_breaks_leaves_a_fishing_rod() {
    let (mut game, player, _) = riding(Item::WARPED_FUNGUS_ON_A_STICK);
    let mut entry = held(&game, player).entry();
    let mut components = blazerod_nbt::Compound::new();
    components.insert("minecraft:damage", Tag::Int(99));
    entry.insert("components", Tag::Compound(components));
    let worn = Stack::new(Item::WARPED_FUNGUS_ON_A_STICK, 1, entry);
    hold(&mut game, player, worn);
    used(&mut game, player);
    assert_eq!(held(&game, player).kind.item, Item::FISHING_ROD);
}

#[test]
fn a_strider_held_in_the_air_is_taken_to_float() {
    let (mut game, player, id) = riding(Item::WARPED_FUNGUS_ON_A_STICK);
    let floats = |game: &Game| game.players[&player].watch.vehicle_floating;
    moved(&mut game, player, [2.5, -60.0, 0.5]);
    assert!(!floats(&game));
    moved(&mut game, player, [2.5, -58.0, 0.5]);
    assert_eq!(strider(&game, id).position, [2.5, -58.0, 0.5]);
    assert!(floats(&game));
    // Put away, the stick moves nothing.
    hold(&mut game, player, Stack::plain(Item::STICK, 1));
    game.tick();
    assert!(!floats(&game));
}

#[test]
fn a_refused_move_sends_the_client_back() {
    let (mut game, player, _) = riding(Item::WARPED_FUNGUS_ON_A_STICK);
    moved(&mut game, player, [40.0, -60.0, 0.5]);
    let told = game.take_out(player);
    let back = told.iter().filter(|out| match out {
        Out::Packet(body) => matches!(
            Clientbound::decode(body),
            Ok(Clientbound::MoveVehicle(sent)) if sent.x == 2.5
        ),
        _ => false,
    });
    assert_eq!(back.count(), 1);
}

#[test]
fn what_would_carry_a_steered_strider_along_does_not() {
    let (mut game, _, id) = riding(Item::WARPED_FUNGUS_ON_A_STICK);
    let at = strider(&game, id).position;
    game.entities.store.get_mut::<Mob>(id).unwrap().velocity = [0.5, 0.0, 0.0];
    game.tick();
    assert_eq!(strider(&game, id).position, at);
}

#[test]
fn neither_one_without_a_saddle_nor_a_second_rider_steers() {
    let (mut game, player, id) = riding(Item::WARPED_FUNGUS_ON_A_STICK);
    assert_eq!(game.steered_mob(player), Some(id));
    let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
    mob.riders.insert(0, 999);
    assert_eq!(game.steered_mob(player), None);
    let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
    mob.riders.remove(0);
    mob.set_equipped("saddle", None);
    assert_eq!(game.steered_mob(player), None);
}

/// A player on a saddled pig, holding `item`.
fn on_a_pig(item: Item) -> (Game, i32, i32) {
    let (mut game, player, _) = riding(Item::STICK);
    game.input(player, Input::Sneak(true)).unwrap();
    game.tick();
    game.input(player, Input::Sneak(false)).unwrap();
    run(&mut game, "kill @e[type=strider]");
    accept(&mut game, player);
    let pig = "summon pig 2.5 -60 0.5 {equipment:{saddle:{id:\"minecraft:saddle\",count:1}}}";
    run(&mut game, pig);
    let pigs = game.mobs().iter();
    let mut pigs = pigs.filter(|mob| mob.species.kind == EntityType::PIG);
    let id = pigs.next().unwrap().id;
    drop(pigs);
    game.board_mob(player, id);
    hold(&mut game, player, Stack::plain(item, 1));
    game.tick();
    accept(&mut game, player);
    game.tick();
    (game, player, id)
}

#[test]
fn a_pig_is_ridden_with_a_carrot_on_a_stick_and_boosted_for_seven_points() {
    let (mut game, player, id) = on_a_pig(Item::CARROT_ON_A_STICK);
    let over = game.players[&player].player.position[1] + 60.0;
    assert!((over - (0.868_75 - 0.6)).abs() < 1.0e-5, "{over}");
    assert!(strider(&game, id).steering.steered);
    moved(&mut game, player, [3.0, -60.0, 0.5]);
    assert_eq!(strider(&game, id).position, [3.0, -60.0, 0.5]);
    used(&mut game, player);
    assert!(strider(&game, id).steering.boost_total >= 140);
    // Told to clients and saved, as a strider's.
    let total = strider(&game, id).steering.boost_total;
    let told = super::data(strider(&game, id));
    assert!(told.contains(&(18, EntityValue::Int(total))), "{told:?}");
    let read = Mob::load(99, &strider(&game, id).save(), 5).unwrap();
    assert_eq!(read.steering.boost_total, total);
    let entry = held(&game, player).entry();
    let Some(Tag::Compound(set)) = entry.get("components") else {
        panic!("{entry:?}");
    };
    assert_eq!(set.get("minecraft:damage").and_then(Tag::as_int), Some(7));
}

#[test]
fn a_pig_takes_no_other_stick() {
    let (game, _, id) = on_a_pig(Item::WARPED_FUNGUS_ON_A_STICK);
    assert!(!strider(&game, id).steering.steered);
}
