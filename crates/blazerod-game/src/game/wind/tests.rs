use blazerod_data::{EntityType, Item, SoundEvent};
use blazerod_nbt::Compound;
use blazerod_protocol::VarInt;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityKind;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::entities::Entity;
use crate::game::movement::View;
use crate::game::movement::tests::{FLOOR, SPAWN, advance, arrive, go, packets, world};
use crate::game::{Game, Input};
use crate::inventory::{Slot, Stack};
use crate::wind_charge::WindCharge;

/// A player on the floor, four charges in hand, looking `pitch` degrees down.
fn holder(mode: GameType, pitch: f32) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    advance(&mut game, &[]);
    let playing = game.players.get_mut(&id).unwrap();
    let slot = playing.hand_slot(false);
    let four = Stack::new(Item::WIND_CHARGE, 4, Compound::new());
    playing.player.inventory_mut().slots[slot] = Slot::Stack(four);
    playing.loading = 0;
    playing.player.pitch = pitch;
    packets(&mut game, id);
    (game, id)
}

fn throw(game: &mut Game, id: i32) {
    let pitch = game.players[&id].player.pitch;
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [0.0, pitch],
    };
    game.input(id, input).unwrap();
    advance(game, &[]);
}

fn flying(game: &Game) -> Vec<&WindCharge> {
    game.entities.store.of::<WindCharge>().iter().collect()
}

fn count(game: &mut Game, id: i32) -> i32 {
    let playing = game.players.get_mut(&id).unwrap();
    playing.held(false).map_or(0, |one| one.count)
}

#[test]
fn a_charge_thrown_flies_straight_and_cools_the_hand_down() {
    let (mut game, id) = holder(GameType::Survival, -60.0);
    packets(&mut game, id);
    throw(&mut game, id);
    assert_eq!(count(&mut game, id), 3);
    let first = flying(&game)[0].velocity;
    let speed = first.iter().map(|v| v * v).sum::<f64>().sqrt();
    assert!((speed - 1.5).abs() < 0.2, "{speed}");
    assert!(first[1] > 1.0 && first[2] > 0.6, "{first:?}");
    let sent = packets(&mut game, id);
    assert!(sent.iter().any(|packet| matches!(packet,
        Clientbound::AddEntity(add) if add.kind == EntityKind(EntityType::WIND_CHARGE))));
    // Within the half second, nothing more leaves the hand.
    throw(&mut game, id);
    assert_eq!((count(&mut game, id), flying(&game).len()), (3, 1));
    // No gravity and no drag.
    assert_eq!(flying(&game)[0].velocity, first);
    for _ in 0..10 {
        advance(&mut game, &[]);
    }
    throw(&mut game, id);
    assert_eq!(count(&mut game, id), 2);
}

#[test]
fn a_charge_thrown_at_the_feet_lifts_the_thrower_without_harm_and_forgives_the_fall() {
    let (mut game, id) = holder(GameType::Survival, 90.0);
    let health = game.players[&id].player.health;
    throw(&mut game, id);
    // From the eyes to the floor in its second tick.
    advance(&mut game, &[]);
    let sent = packets(&mut game, id);
    assert!(flying(&game).is_empty());
    let playing = &game.players[&id];
    assert_eq!(playing.player.health, health);
    assert_eq!(playing.damage.impulse, Some(playing.player.position));
    assert!(playing.damage.grace > 30, "{}", playing.damage.grace);
    let lift = sent.iter().find_map(|packet| match packet {
        Clientbound::AddEntityMotion(motion) if motion.entity_id == VarInt(id) => {
            Some(format!("{:?}", motion.impulse))
        }
        _ => None,
    });
    assert!(lift.is_some(), "{sent:?}");
    assert!(
        playing.body.velocity[1] > 0.5,
        "{:?}",
        playing.body.velocity
    );
    let burst = sent.iter().find_map(|packet| match packet {
        Clientbound::Explode(burst) => Some(burst),
        _ => None,
    });
    let burst = burst.unwrap();
    assert_eq!(burst.radius, 1.2);
    // A quarter of a block off the face it met.
    assert!(
        (burst.center.y - FLOOR - 0.25).abs() < 1e-9,
        "{}",
        burst.center.y
    );
    let sound = i32::from(SoundEvent::ENTITY_WIND_CHARGE_WIND_BURST.id());
    assert!(format!("{:?}", burst.sound).contains(&sound.to_string()));
    // The floor stands.
    let below = [SPAWN[0] as i32, FLOOR as i32 - 1, SPAWN[2] as i32];
    let [x, y, z] = below;
    assert!(!View::new(&game.chunks).block_state(x, y, z).unwrap().air());
}

#[test]
fn a_creative_thrower_keeps_the_charge() {
    let (mut game, id) = holder(GameType::Creative, -60.0);
    throw(&mut game, id);
    assert_eq!((count(&mut game, id), flying(&game).len()), (4, 1));
}

#[test]
fn a_charge_hurts_who_it_flies_into_by_one() {
    let (mut game, id) = holder(GameType::Survival, 0.0);
    let friend = arrive(&mut game, GameType::Survival, 2);
    for _ in 0..3 {
        advance(&mut game, &[]);
    }
    let [x, y, z] = game.players[&id].player.position;
    game.players.get_mut(&friend).unwrap().player.position = [x, y, z + 4.0];
    throw(&mut game, id);
    for _ in 0..4 {
        advance(&mut game, &[]);
    }
    assert!(flying(&game).is_empty());
    assert_eq!(game.players[&friend].player.health, 19.0);
    assert!(game.players[&friend].damage.impulse.is_some());
}

#[test]
fn a_burst_leaves_items_and_charges_where_they_are_and_needs_no_throw() {
    let (mut game, id) = holder(GameType::Survival, -90.0);
    let at = game.players[&id].player.position;
    let near = [at[0] + 0.5, at[1] + 0.5, at[2]];
    let stack = Stack::new(Item::STICK, 1, Compound::new());
    game.spawn_item(near, stack);
    let velocity = item_velocity(&game);
    let before = game.players[&id].body.velocity[1];
    game.wind_burst([at[0], at[1] + 0.2, at[2]]);
    assert_eq!(item_velocity(&game), velocity);
    // 0.2 off the feet, of a radius of 1.2, pushed 1.22 times as far.
    let lift = game.players[&id].body.velocity[1] - before;
    let expected = (1.0 - 0.2 / 2.4) * f64::from(1.22_f32);
    assert!((lift - expected).abs() < 1e-6, "{lift}");
}

fn item_velocity(game: &Game) -> [f64; 3] {
    let found = game.entities.store.entities().find_map(|one| match one {
        Entity::Item(item) => Some(item.velocity),
        _ => None,
    });
    found.unwrap()
}

#[test]
fn a_charge_is_kept_with_its_chunk() {
    let (mut game, id) = holder(GameType::Survival, -60.0);
    throw(&mut game, id);
    let charge = flying(&game)[0];
    let saved = charge.save();
    let back = WindCharge::load(charge.id, &saved, 7).unwrap();
    assert_eq!(
        (back.position, back.velocity, back.owner, back.uuid),
        (charge.position, charge.velocity, charge.owner, charge.uuid)
    );
}

/// Up `height` blocks from where it is, then back to the floor.
fn leap(game: &mut Game, id: i32, height: f64) {
    let [x, y, z] = game.players[&id].player.position;
    go(game, id, [x, y + height, z], false);
    go(game, id, [x, FLOOR, z], true);
    advance(game, &[]);
}

#[test]
fn who_threw_at_the_feet_falls_without_harm_down_to_there() {
    let (mut game, id) = holder(GameType::Survival, 90.0);
    let health = game.players[&id].player.health;
    throw(&mut game, id);
    advance(&mut game, &[]);
    leap(&mut game, id, 8.0);
    assert_eq!(game.players[&id].player.health, health);
    // Without a charge, the same fall hurts.
    for _ in 0..60 {
        advance(&mut game, &[]);
    }
    leap(&mut game, id, 8.0);
    assert!(game.players[&id].player.health < health);
}

#[test]
fn a_charge_takes_the_speed_of_who_throws_it() {
    let (mut game, id) = holder(GameType::Creative, 0.0);
    game.players.get_mut(&id).unwrap().known_movement = [0.5, 0.0, 0.0];
    throw(&mut game, id);
    let along = flying(&game)[0].velocity[0];
    assert!((along - 0.5).abs() < 0.1, "{along}");
}

#[test]
fn a_charge_hurts_a_creature_by_one() {
    let (mut game, id) = holder(GameType::Survival, 15.0);
    let [x, y, z] = game.players[&id].player.position;
    let line = format!("summon pig {x} {y} {} {{NoAI:1b}}", z + 4.0);
    game.run_console(&line, false);
    let pig = game.mobs().iter().last().unwrap();
    let (pig, health) = (pig.id, pig.health);
    throw(&mut game, id);
    for _ in 0..4 {
        advance(&mut game, &[]);
    }
    assert!(flying(&game).is_empty());
    assert_eq!(game.mobs().get(pig).unwrap().health, health - 1.0);
}
