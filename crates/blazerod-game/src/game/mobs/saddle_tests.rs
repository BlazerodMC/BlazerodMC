//! The saddle of a strider: put on, sat on, sheared off and left by the dead.

use blazerod_data::{CustomStat, Item, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::SoundHolder;
use blazerod_protocol::play::entity::EquipmentSlot;
use blazerod_world::save::GameType;

use super::tests::{ready, run};
use crate::game::{Game, Input, Out};
use crate::inventory::{Slot, Stack};
use crate::mob::Mob;

const STRIDER: &str = "summon strider 2.5 -60 0.5 {NoAI:1b}";

/// A player in survival beside a strider of `line`, and the strider's id.
fn beside(line: &str) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.game_mode = GameType::Survival;
    playing.player.abilities.instabuild = false;
    run(&mut game, line);
    let strider = game.mobs().iter().next().unwrap().id;
    game.take_out(player);
    (game, player, strider)
}

fn hold(game: &mut Game, player: i32, item: Item) {
    let playing = game.players.get_mut(&player).unwrap();
    let slot = playing.hand_slot(false);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(item, 1));
}

fn held(game: &Game, player: i32) -> Option<Stack> {
    let playing = &game.players[&player];
    match &playing.player.inventory().slots[playing.hand_slot(false)] {
        Slot::Stack(stack) => Some(stack.clone()),
        _ => None,
    }
}

fn used(game: &mut Game, player: i32, target: i32) {
    let interact = Input::Interact {
        target,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(player, interact).unwrap();
}

fn strider(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).unwrap()
}

/// What the player was sent of the saddle slot of `target` and of who sits on it, and the
/// sounds.
fn sent(game: &mut Game, player: i32, target: i32) -> (Vec<bool>, Vec<usize>, Vec<i32>) {
    let (mut saddles, mut riders, mut sounds) = (Vec::new(), Vec::new(), Vec::new());
    for out in game.take_out(player) {
        let Out::Packet(body) = out else {
            continue;
        };
        match Clientbound::decode(&body) {
            Ok(Clientbound::SetEquipment(set)) if set.entity_id.0 == target => {
                let worn = set.slots.iter();
                let worn = worn.filter(|(slot, _)| *slot == EquipmentSlot::Saddle);
                saddles.extend(worn.map(|(_, stack)| stack.count > 0));
            }
            Ok(Clientbound::SetPassengers(set)) if set.vehicle.0 == target => {
                riders.push(set.passengers.0.len());
            }
            Ok(Clientbound::Sound(sound)) => {
                if let SoundHolder::Registered(id) = sound.sound {
                    sounds.push(id);
                }
            }
            _ => {}
        }
    }
    (saddles, riders, sounds)
}

fn saddled(extra: &str) -> (Game, i32, i32) {
    beside(&format!(
        "summon strider 2.5 -60 0.5 {{NoAI:1b,equipment:{{saddle:{{id:\"minecraft:saddle\",count:1}}}},drop_chances:{{saddle:2.0f}}{extra}}}"
    ))
}

#[test]
fn a_saddle_is_put_on_a_grown_strider_once() {
    let (mut game, player, id) = beside(STRIDER);
    hold(&mut game, player, Item::SADDLE);
    used(&mut game, player, id);
    assert!(strider(&game, id).saddled());
    assert!(held(&game, player).is_none());
    let (saddles, riders, _) = sent(&mut game, player, id);
    assert_eq!((saddles, riders), (vec![true], vec![]));
    let chances = format!("{:?}", strider(&game, id).tag("drop_chances"));
    assert!(chances.contains("Float(2.0)"), "{chances}");
    // A young one takes none.
    let (mut game, player, id) = beside("summon strider 2.5 -60 0.5 {NoAI:1b,Age:-24000}");
    hold(&mut game, player, Item::SADDLE);
    used(&mut game, player, id);
    assert!(!strider(&game, id).saddled());
    assert!(held(&game, player).is_some());
}

#[test]
fn a_saddled_strider_is_sat_on_and_left_by_who_sneaks() {
    let (mut game, player, id) = saddled("");
    used(&mut game, player, id);
    assert_eq!(strider(&game, id).riders, [player]);
    assert_eq!(game.players[&player].vehicle, Some(id));
    game.tick();
    let over = game.players[&player].player.position[1] + 60.0;
    assert!((over - (1.7 - 0.6)).abs() < 1.0e-5, "{over}");
    assert_eq!(sent(&mut game, player, id).1.last(), Some(&1));
    game.input(player, Input::Sneak(true)).unwrap();
    game.tick();
    assert_eq!(game.players[&player].vehicle, None);
    assert!(strider(&game, id).riders.is_empty());
    assert_eq!(sent(&mut game, player, id).1.last(), Some(&0));
    // On the floor beside it, and nobody gets on while sneaking.
    let at = game.players[&player].player.position;
    assert_eq!(at[1], -60.0);
    assert!((at[0] - 2.5).hypot(at[2] - 0.5) > 0.7, "{at:?}");
    used(&mut game, player, id);
    assert_eq!(game.players[&player].vehicle, None);
}

#[test]
fn nobody_sits_on_one_without_a_saddle_or_with_somebody_on_it() {
    let (mut game, player, id) = beside(STRIDER);
    used(&mut game, player, id);
    assert_eq!(game.players[&player].vehicle, None);
    let (mut game, player, id) = saddled(",Passengers:[{id:\"minecraft:zombified_piglin\"}]");
    used(&mut game, player, id);
    assert_eq!(game.players[&player].vehicle, None);
}

#[test]
fn shears_take_the_saddle_off_for_who_does_not_sneak() {
    let (mut game, player, id) = saddled("");
    hold(&mut game, player, Item::SHEARS);
    // Nothing for who sneaks.
    game.input(player, Input::Sneak(true)).unwrap();
    used(&mut game, player, id);
    assert!(strider(&game, id).saddled() && game.items().is_empty());
    game.input(player, Input::Sneak(false)).unwrap();
    used(&mut game, player, id);
    assert!(!strider(&game, id).saddled());
    assert_eq!(game.players[&player].vehicle, None);
    let items: Vec<Item> = game.items().iter().map(|one| one.stack.kind.item).collect();
    assert_eq!(items, [Item::SADDLE]);
    let (saddles, _, sounds) = sent(&mut game, player, id);
    assert_eq!(saddles, [false]);
    let unequip = i32::from(SoundEvent::ITEM_SADDLE_UNEQUIP.id());
    assert!(sounds.contains(&unequip), "{sounds:?}");
}

#[test]
fn nobody_is_set_down_in_lava() {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    // One deep, on the floor, and all around the strider.
    run(&mut game, "fill -2 -60 -4 7 -60 5 lava");
    run(
        &mut game,
        r#"summon strider 2.5 -60 0.5 {NoAI:1b,equipment:{saddle:{id:"minecraft:saddle",count:1}}}"#,
    );
    let id = game.mobs().iter().next().unwrap().id;
    used(&mut game, player, id);
    assert_eq!(game.players[&player].vehicle, Some(id));
    game.input(player, Input::Sneak(true)).unwrap();
    game.tick();
    assert_eq!(game.players[&player].vehicle, None);
    let at = game.players[&player].player.position;
    let top = -60.0 + f64::from(1.7_f32);
    assert!((at[1] - top).abs() < 1.0e-5, "{at:?}");
    assert_eq!([at[0], at[2]], [2.5, 0.5]);
}

#[test]
fn one_who_rides_a_strider_which_dies_gets_off_and_the_saddle_falls() {
    let (mut game, player, id) = saddled("");
    used(&mut game, player, id);
    run(&mut game, "kill @e[type=strider]");
    game.tick();
    assert_eq!(game.players[&player].vehicle, None);
    let items: Vec<Item> = game.items().iter().map(|one| one.stack.kind.item).collect();
    assert!(items.contains(&Item::SADDLE), "{items:?}");
}

#[test]
fn a_pig_is_saddled_sat_on_and_sheared_and_its_way_counted_as_a_pigs() {
    let (mut game, player, id) = beside("summon pig 2.5 -60 0.5 {NoAI:1b}");
    hold(&mut game, player, Item::SADDLE);
    used(&mut game, player, id);
    assert!(strider(&game, id).saddled() && held(&game, player).is_none());
    let sounds = sent(&mut game, player, id).2;
    let saddling = i32::from(SoundEvent::ENTITY_PIG_SADDLE.id());
    assert!(sounds.contains(&saddling), "{sounds:?}");
    // Its food is for eating, not for getting on.
    hold(&mut game, player, Item::CARROT);
    used(&mut game, player, id);
    assert_eq!(game.players[&player].vehicle, None);
    // The empty hand gets on.
    let slot = game.players[&player].hand_slot(false);
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.inventory_mut().slots[slot] = Slot::Empty;
    used(&mut game, player, id);
    assert_eq!(game.players[&player].vehicle, Some(id));
    game.tick();
    let counted = |game: &Game, stat| {
        let stat = crate::stats::Stat::custom(stat);
        game.players[&player].player.statistics.get(stat)
    };
    let before = counted(&game, CustomStat::PIG_ONE_CM);
    let other = counted(&game, CustomStat::STRIDER_ONE_CM);
    game.entities
        .store
        .get_mut::<Mob>(id)
        .unwrap()
        .body
        .position = [4.5, -60.0, 0.5];
    game.tick();
    assert_eq!(counted(&game, CustomStat::PIG_ONE_CM) - before, 200);
    assert_eq!(counted(&game, CustomStat::STRIDER_ONE_CM), other);
    game.input(player, Input::Sneak(true)).unwrap();
    game.tick();
    game.input(player, Input::Sneak(false)).unwrap();
    hold(&mut game, player, Item::SHEARS);
    used(&mut game, player, id);
    assert!(!strider(&game, id).saddled());
}

#[test]
fn a_young_pig_has_its_seat_lower() {
    let (game, _, id) = beside("summon pig 2.5 -60 0.5 {NoAI:1b,Age:-24000}");
    assert_eq!(strider(&game, id).seat_height(), 0.5);
}
