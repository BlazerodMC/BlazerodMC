use blazerod_data::synced::ENCHANTMENT;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::clientbound::GameEventKind;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;

use super::*;
use crate::game::Input;
use crate::game::breaking::tests::hold;
use crate::game::movement::tests::{FLOOR, advance, arrive, packets, world};
use crate::inventory::Inventory;

/// An archer with a bow and `arrows` arrows, looking down at `pitch`.
fn archer(mode: GameType, arrows: i32, pitch: f32) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    advance(&mut game, &[]);
    let mut file = Compound::new();
    let entry = |slot: i8, item: &str, count| {
        let mut entry = Compound::new();
        entry.insert("Slot", Tag::Byte(slot));
        entry.insert("id", Tag::String(item.into()));
        entry.insert("count", Tag::Int(count));
        Tag::Compound(entry)
    };
    let mut list = vec![entry(0, "minecraft:bow", 1)];
    if arrows > 0 {
        list.push(entry(9, "minecraft:arrow", arrows));
    }
    file.insert("Inventory", Tag::List(list));
    let playing = game.players.get_mut(&id).unwrap();
    *playing.player.inventory_mut() = Inventory::read(&file);
    playing.loading = 0;
    playing.player.pitch = pitch;
    packets(&mut game, id);
    (game, id)
}

fn draw(game: &mut Game, id: i32) {
    let pitch = game.players[&id].player.pitch;
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [0.0, pitch],
    };
    game.input(id, input).unwrap();
}

fn let_go(game: &mut Game, id: i32) {
    let input = Input::Action {
        action: Kind::ReleaseUseItem,
        position: BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    };
    game.input(id, input).unwrap();
}

fn run(game: &mut Game, ticks: usize) {
    for _ in 0..ticks {
        advance(game, &[]);
    }
}

fn shoot(game: &mut Game, id: i32, ticks: usize) {
    draw(game, id);
    run(game, ticks);
    let_go(game, id);
}

/// The count of the `Inventory` slot, 0 if empty.
fn count(game: &mut Game, id: i32, slot: usize) -> i32 {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    match &player.inventory_mut().slots[slot] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

fn wear_of(game: &mut Game, id: i32) -> i32 {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    match &player.inventory_mut().slots[0] {
        Slot::Stack(stack) => stack.durability().unwrap().0,
        _ => -1,
    }
}

#[test]
fn a_drawn_bow_spends_an_arrow_wears_and_shoots() {
    let (mut game, id) = archer(GameType::Survival, 3, 0.0);
    shoot(&mut game, id, 25);
    assert_eq!((count(&mut game, id, 9), wear_of(&mut game, id)), (2, 1));
    let arrow = game.arrows().iter().next().unwrap().clone();
    assert!(arrow.critical);
    assert_eq!((arrow.pickup, arrow.owner), (Pickup::Allowed, Some(1)));
    // Towards the south, at three times the power, from a tenth below the eyes.
    assert!(
        (arrow.velocity[2] - 3.0).abs() < 0.1,
        "{:?}",
        arrow.velocity
    );
    let eyes = FLOOR + f64::from(1.62_f32);
    assert_eq!(arrow.position[1], eyes - f64::from(0.1_f32));
    let sent = packets(&mut game, id);
    let added = sent.iter().find_map(|p| match p {
        Clientbound::AddEntity(add) => Some((add.kind.0.name(), add.data.0)),
        _ => None,
    });
    assert_eq!(added, Some(("minecraft:arrow", id)));
}

#[test]
fn a_tap_shoots_nothing_and_a_hundred_releases_shoot_once() {
    let (mut game, id) = archer(GameType::Survival, 3, 0.0);
    for _ in 0..100 {
        draw(&mut game, id);
        let_go(&mut game, id);
    }
    assert_eq!((game.arrows().len(), count(&mut game, id, 9)), (0, 3));
    draw(&mut game, id);
    run(&mut game, 5);
    for _ in 0..100 {
        let_go(&mut game, id);
    }
    assert_eq!((game.arrows().len(), count(&mut game, id, 9)), (1, 2));
    assert!(!game.arrows().iter().next().unwrap().critical);
}

#[test]
fn without_arrows_only_creative_draws_and_nothing_is_to_be_had_back() {
    let (mut game, id) = archer(GameType::Survival, 0, 0.0);
    shoot(&mut game, id, 25);
    assert_eq!(game.arrows().len(), 0);
    let (mut game, id) = archer(GameType::Creative, 0, 0.0);
    shoot(&mut game, id, 25);
    let arrow = game.arrows().iter().next().unwrap();
    assert_eq!(arrow.pickup, Pickup::CreativeOnly);
    assert_eq!(wear_of(&mut game, id), 0);
}

#[test]
fn infinity_keeps_the_arrow() {
    assert!(ENCHANTMENT.registry.id("minecraft:infinity").is_some());
    let (mut game, id) = archer(GameType::Survival, 1, 0.0);
    let mut levels = Compound::new();
    levels.insert("minecraft:infinity", Tag::Int(1));
    let mut components = Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(levels));
    let arrows = match &game
        .players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[9]
    {
        Slot::Stack(stack) => stack.clone(),
        _ => unreachable!(),
    };
    hold(&mut game, id, 0, "minecraft:bow", Some(components));
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[9] = Slot::Stack(arrows);
    shoot(&mut game, id, 25);
    assert_eq!(count(&mut game, id, 9), 1);
    assert_eq!(game.arrows().len(), 1);
}

#[test]
fn an_arrow_in_the_ground_shakes_thuds_and_is_picked_up_again() {
    let (mut game, id) = archer(GameType::Survival, 1, 80.0);
    shoot(&mut game, id, 25);
    packets(&mut game, id);
    // It strikes the floor at once and shakes there: not yet to be taken.
    run(&mut game, 1);
    let arrow = game.arrows().iter().next().unwrap();
    assert!(arrow.in_ground && !arrow.critical);
    let sent = packets(&mut game, id);
    assert!(sent.iter().any(|p| matches!(p, Clientbound::Sound(_))));
    let told: Vec<_> = sent
        .iter()
        .filter_map(|p| match p {
            Clientbound::SetEntityData(data) => Some(data.values.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(told.contains(&(8, EntityValue::Byte(0))), "{told:?}");
    assert!(told.contains(&(10, EntityValue::Boolean(true))), "{told:?}");
    run(&mut game, 5);
    assert_eq!(game.arrows().len(), 1);
    run(&mut game, 2);
    // Into the first free slot.
    assert_eq!((game.arrows().len(), count(&mut game, id, 1)), (0, 1));
    let sent = packets(&mut game, id);
    assert!(
        sent.iter()
            .any(|p| matches!(p, Clientbound::TakeItemEntity(_)))
    );
    assert!(
        sent.iter()
            .any(|p| matches!(p, Clientbound::RemoveEntities(_)))
    );
}

#[test]
fn the_other_hand_is_taken_from_first_and_its_spectral_arrow_flies_as_one() {
    let (mut game, id) = archer(GameType::Survival, 3, 0.0);
    let spectral = Stack::plain(Item::SPECTRAL_ARROW, 2);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[40] = Slot::Stack(spectral);
    shoot(&mut game, id, 25);
    assert_eq!((count(&mut game, id, 40), count(&mut game, id, 9)), (1, 3));
    let arrow = game.arrows().iter().next().unwrap();
    assert_eq!(arrow.kind.name(), "minecraft:spectral_arrow");
}

/// An archer and another player five blocks ahead, both well.
fn duel(mode: GameType) -> (Game, i32, i32) {
    let (mut game, archer) = archer(GameType::Survival, 3, 0.0);
    let other = arrive(&mut game, mode, 2);
    advance(&mut game, &[]);
    advance(&mut game, &[]);
    let playing = game.players.get_mut(&other).unwrap();
    playing.loading = 0;
    playing.player.position = [0.5, FLOOR, 5.5];
    packets(&mut game, archer);
    packets(&mut game, other);
    (game, archer, other)
}

fn health(game: &Game, id: i32) -> f32 {
    game.players[&id].player.health
}

#[test]
fn an_arrow_hurts_the_player_it_meets_and_stays_in_them_a_while() {
    let (mut game, id, other) = duel(GameType::Survival);
    shoot(&mut game, id, 25);
    run(&mut game, 2);
    // Six from its speed, up to four more for a full draw.
    let left = health(&game, other);
    assert!((10.0..=14.0).contains(&left), "{left}");
    assert_eq!(game.arrows().len(), 0);
    assert_eq!(game.players[&other].damage.arrows, 1);
    // Thrown the way the arrow flew.
    assert!(game.players[&other].body.velocity[2] > 0.0);
    let ding = |p: &Clientbound| matches!(p, Clientbound::GameEvent(e) if e.event == GameEventKind::PlayArrowHitSound);
    assert!(packets(&mut game, id).iter().any(ding));
    let sent = packets(&mut game, other);
    assert!(!sent.iter().any(ding));
    let hit = sent.iter().find_map(|p| match p {
        Clientbound::DamageEvent(event) => Some((event.source_cause.0, event.source_direct.0)),
        _ => None,
    });
    let (cause, direct) = hit.unwrap();
    assert_eq!(cause, id + 1);
    assert!(direct > other + 1);
    // The last one drops out after 29 times 20 ticks.
    run(&mut game, 580);
    assert_eq!(game.players[&other].damage.arrows, 0);
}

#[test]
fn an_arrow_bounces_off_who_cannot_be_hurt() {
    let (mut game, id, other) = duel(GameType::Creative);
    shoot(&mut game, id, 25);
    run(&mut game, 2);
    assert_eq!(health(&game, other), 20.0);
    let arrow = game.arrows().iter().next().unwrap();
    assert!(
        arrow.velocity[2] < 0.0 && !arrow.in_ground,
        "{:?}",
        arrow.velocity
    );
    assert_eq!(game.players[&other].damage.arrows, 0);
}
