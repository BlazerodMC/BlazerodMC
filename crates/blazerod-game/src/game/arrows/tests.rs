use blazerod_data::MobEffect;
use blazerod_data::synced::ENCHANTMENT;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::clientbound::GameEventKind;
use blazerod_protocol::play::entity::{EntityValue, Pose, SetEntityData};
use blazerod_protocol::play::serverbound::PlayerActionKind as Kind;

use super::*;
use crate::collision::Collider;
use crate::entity_data::ARROW_COUNT;
use crate::game::Input;
use crate::game::breaking::tests::hold;
use crate::game::movement::tests::{
    FLOOR, advance, advance_biome, arrive, entered, go, packets, world,
};
use crate::inventory::Inventory;
use crate::item_entity::ItemEntity;
use crate::mob::Mob;
use blazerod_worldgen::random::LegacyRandom;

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
    // Without the spread of the shot, which can add a point of damage.
    let at = game.arrows().iter().next().unwrap().position;
    place(&mut game, at, [0.0, 0.0, 3.0]);
    // The shooter is behind them by the time it lands.
    game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, 10.5];
    run(&mut game, 2);
    // Six from its speed, up to four more for a full draw.
    let left = health(&game, other);
    assert!((10.0..=14.0).contains(&left), "{left}");
    assert_eq!(game.arrows().len(), 0);
    assert_eq!(game.players[&other].damage.arrows, 1);
    // Thrown the way the arrow flew.
    assert!(game.players[&other].body.velocity[2] > 0.0);
    run(&mut game, 1);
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
    let stuck = (ARROW_COUNT, EntityValue::Int(1));
    assert!(sent.iter().any(|p| matches!(p,
        Clientbound::SetEntityData(data) if data.entity_id == other && data.values.contains(&stuck))));
    // The last one drops out after 29 times 20 ticks.
    run(&mut game, 560);
    assert_eq!(game.players[&other].damage.arrows, 1);
    run(&mut game, 20);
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

/// Puts the player in `mode`, with the abilities which go with it.
fn switch(game: &mut Game, id: i32, mode: GameType) {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.game_mode = mode;
    player.abilities.instabuild = mode == GameType::Creative;
}

#[test]
fn the_dead_and_spectators_take_no_arrow() {
    let (mut game, id) = archer(GameType::Survival, 1, 80.0);
    shoot(&mut game, id, 25);
    run(&mut game, 1);
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    run(&mut game, 10);
    assert_eq!(game.arrows().len(), 1);
    game.players.get_mut(&id).unwrap().player.health = 20.0;
    switch(&mut game, id, GameType::Spectator);
    run(&mut game, 10);
    assert_eq!(game.arrows().len(), 1);
    switch(&mut game, id, GameType::Survival);
    run(&mut game, 1);
    assert_eq!(game.arrows().len(), 0);
}

#[test]
fn an_arrow_of_creative_is_not_to_be_had_in_survival() {
    let (mut game, id) = archer(GameType::Creative, 0, 80.0);
    shoot(&mut game, id, 25);
    run(&mut game, 1);
    switch(&mut game, id, GameType::Survival);
    run(&mut game, 20);
    assert!(game.arrows().iter().next().unwrap().in_ground);
    assert_eq!(count(&mut game, id, 1), 0);
}

#[test]
fn another_slot_ends_the_draw() {
    let (mut game, id) = archer(GameType::Survival, 3, 0.0);
    draw(&mut game, id);
    run(&mut game, 10);
    game.input(id, Input::HeldSlot(1)).unwrap();
    game.input(id, Input::HeldSlot(0)).unwrap();
    run(&mut game, 10);
    let_go(&mut game, id);
    assert_eq!((game.arrows().len(), count(&mut game, id, 9)), (0, 3));
}

#[test]
fn those_who_see_an_arrow_are_told_how_it_turns() {
    let (mut game, id) = archer(GameType::Survival, 1, -30.0);
    shoot(&mut game, id, 25);
    packets(&mut game, id);
    // Slowed to a crawl, so that it moves and turns in a step which a move packet can say.
    let arrow = game.arrows().iter().next().unwrap().id;
    let flying = game.entities.store.get_mut::<Arrow>(arrow).unwrap();
    assert!(flying.pitch > 25.0, "{}", flying.pitch);
    (flying.velocity, flying.needs_sync) = ([0.0, 0.0, 0.3], true);
    run(&mut game, 1);
    let pitch = packets(&mut game, id).iter().find_map(|p| match p {
        Clientbound::MoveEntityPosRot(told) if told.entity_id == arrow => Some(told.x_rot.0),
        _ => None,
    });
    // It was told 30 degrees up, 21 as a byte: it now levels off.
    assert!(pitch.is_some_and(|pitch| pitch < 20), "{pitch:?}");
    // It says its angles even when it moves without turning.
    let flying = game.entities.store.get_mut::<Arrow>(arrow).unwrap();
    (flying.yaw, flying.pitch) = (0.0, 0.0);
    for _ in 0..2 {
        let flying = game.entities.store.get_mut::<Arrow>(arrow).unwrap();
        (flying.velocity, flying.needs_sync) = ([0.0, 0.0, 0.3], true);
        packets(&mut game, id);
        run(&mut game, 1);
    }
    let straight = packets(&mut game, id).iter().any(|p| {
        matches!(p, Clientbound::MoveEntityPosRot(told) if told.entity_id == arrow && told.x_rot.0 == 0)
    });
    assert!(straight);
}

/// Puts the arrow just shot somewhere else, flying at `velocity`.
fn place(game: &mut Game, position: [f64; 3], velocity: [f64; 3]) {
    let id = game.arrows().iter().next().unwrap().id;
    let arrow = game.entities.store.get_mut::<Arrow>(id).unwrap();
    (arrow.position, arrow.velocity) = (position, velocity);
}

#[test]
fn a_bounced_arrow_flies_away_and_is_not_met_again() {
    let (mut game, id, _) = duel(GameType::Creative);
    shoot(&mut game, id, 25);
    run(&mut game, 2);
    let z = |game: &Game| game.arrows().iter().next().unwrap().position[2];
    let mut last = z(&game);
    for _ in 0..5 {
        run(&mut game, 1);
        assert!(z(&game) < last, "{} {last}", z(&game));
        last = z(&game);
    }
}

#[test]
fn a_spent_arrow_is_an_item_only_if_it_can_be_had() {
    for (mode, left) in [(GameType::Survival, 1), (GameType::Creative, 0)] {
        let (mut game, id, other) = duel(GameType::Creative);
        switch(&mut game, id, mode);
        shoot(&mut game, id, 25);
        // Against the face of the box, with hardly any speed.
        let face = game.players[&other].player.position[2] - f64::from(0.6_f32 / 2.0);
        place(
            &mut game,
            [0.5, FLOOR + 1.0, face - 0.001],
            [0.0, 0.0, 0.002],
        );
        run(&mut game, 1);
        assert_eq!(game.arrows().len(), 0);
        assert_eq!(game.items().iter().count(), left);
    }
}

#[test]
fn arrows_fly_through_spectators_and_with_pvp_off_through_players() {
    for (mode, pvp) in [(GameType::Spectator, true), (GameType::Survival, false)] {
        let (mut game, id, other) = duel(mode);
        game.game_rules.values.pvp = pvp;
        shoot(&mut game, id, 25);
        run(&mut game, 3);
        let arrow = game.arrows().iter().next().unwrap();
        assert!(arrow.position[2] > 6.0 && arrow.velocity[2] > 0.0);
        assert_eq!(health(&game, other), 20.0);
    }
}

#[test]
fn ones_own_arrow_hurts_without_a_ding() {
    let (mut game, id) = archer(GameType::Survival, 1, 0.0);
    shoot(&mut game, id, 25);
    let [x, y, z] = game.players[&id].player.position;
    place(&mut game, [x, y + 6.0, z], [0.0, -2.0, 0.0]);
    packets(&mut game, id);
    run(&mut game, 4);
    assert!(health(&game, id) < 20.0);
    let ding = |p: &Clientbound| matches!(p, Clientbound::GameEvent(e) if e.event == GameEventKind::PlayArrowHitSound);
    assert!(!packets(&mut game, id).iter().any(ding));
}

#[test]
fn a_death_by_the_arrow_of_nobody_names_the_arrow() {
    let (mut game, id, other) = duel(GameType::Survival);
    shoot(&mut game, id, 25);
    let arrow = game.arrows().iter().next().unwrap().id;
    let flying = game.entities.store.get_mut::<Arrow>(arrow).unwrap();
    flying.owner = Some(999);
    game.players.get_mut(&other).unwrap().player.health = 1.0;
    run(&mut game, 2);
    let said = packets(&mut game, other).iter().find_map(|p| match p {
        Clientbound::PlayerCombatKill(kill) => {
            let mut bytes = Vec::new();
            blazerod_protocol::Encode::encode(&kill.message, &mut bytes).unwrap();
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        _ => None,
    });
    let said = said.expect("a death");
    assert!(said.contains("death.attack.arrow"), "{said}");
    assert!(said.contains("entity.minecraft.arrow"), "{said}");
}

/// The other raises a shield, looking at `yaw`; the archer goes behind them once the arrow flies.
fn shielded(yaw: f32) -> (f32, [f64; 3]) {
    let (mut game, id, other) = duel(GameType::Survival);
    hold(&mut game, other, 0, "minecraft:shield", None);
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [yaw, 0.0],
    };
    game.input(other, input).unwrap();
    run(&mut game, 10);
    shoot(&mut game, id, 25);
    game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, 10.5];
    run(&mut game, 2);
    let velocity = game.arrows().iter().next().map_or([0.0; 3], |a| a.velocity);
    (health(&game, other), velocity)
}

#[test]
fn a_shield_stops_an_arrow_which_comes_from_the_front() {
    // The arrow comes from the north, whoever shot it being to the south by now.
    let (health, velocity) = shielded(180.0);
    assert_eq!(health, 20.0);
    assert!(velocity[2] < 0.0, "{velocity:?}");
    let (health, _) = shielded(0.0);
    assert!(health < 20.0);
}

#[test]
fn an_arrow_hurts_a_creature_throws_it_and_kills_it() {
    let (mut game, id) = archer(GameType::Survival, 8, 0.0);
    game.run_console(&format!("summon cow 0.5 {FLOOR} 5.5"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    packets(&mut game, id);
    // A cow strolls by chance: still but for the ticks in which it is thrown.
    let still = |game: &mut Game, no_ai: bool| {
        game.entities.store.get_mut::<Mob>(cow).unwrap().no_ai = no_ai;
    };
    still(&mut game, true);
    // Half drawn: 1.25 blocks a tick, 3 points, no critical draw.
    shoot(&mut game, id, 10);
    // Thrown the way the arrow flies, though its shooter is beyond the cow by then.
    game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, 10.5];
    run(&mut game, 2);
    still(&mut game, false);
    run(&mut game, 4);
    let mob = game.mobs().iter().next().unwrap();
    assert_eq!(mob.health, 7.0);
    assert!(mob.position[2] > 5.5, "{:?}", mob.position);
    assert_eq!(game.arrows().len(), 0);
    let sent = packets(&mut game, id);
    let hit = sent.iter().find_map(|p| match p {
        Clientbound::DamageEvent(event) => Some((event.source_cause.0, event.source_direct.0)),
        _ => None,
    });
    let (cause, direct) = hit.unwrap();
    assert_eq!(cause, id + 1);
    assert!(direct > cow + 1);
    // No ding for a creature.
    let ding = |p: &Clientbound| matches!(p, Clientbound::GameEvent(e) if e.event == GameEventKind::PlayArrowHitSound);
    assert!(!sent.iter().any(ding));
    // Still again: each of the next arrows is to hit.
    still(&mut game, true);
    for _ in 0..7 {
        let Some(mob) = game.mobs().iter().next() else {
            break;
        };
        if !mob.dead() {
            let [x, _, z] = mob.position;
            game.players.get_mut(&id).unwrap().player.position = [x, FLOOR, z - 5.0];
            shoot(&mut game, id, 10);
        }
        run(&mut game, 30);
    }
    assert!(game.mobs().is_empty());
    assert!(!game.items().is_empty(), "beef");
    // For its shooter: the orbs lie there, or have already come.
    assert!(!game.orbs().is_empty() || game.players[&id].player.xp_total > 0);
}

#[test]
fn an_arrow_flies_through_a_dead_creature() {
    let (mut game, id) = archer(GameType::Survival, 1, 0.0);
    game.run_console(&format!("summon cow 0.5 {FLOOR} 5.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    game.entities.store.get_mut::<Mob>(cow).unwrap().health = 0.0;
    shoot(&mut game, id, 10);
    run(&mut game, 6);
    let arrow = game.arrows().iter().next().unwrap();
    assert!(arrow.position[2] > 6.0 && arrow.velocity[2] > 0.0);
}

#[test]
fn an_arrow_flies_through_a_dead_player() {
    let (mut game, id, other) = duel(GameType::Survival);
    game.players.get_mut(&other).unwrap().player.health = 0.0;
    shoot(&mut game, id, 25);
    run(&mut game, 3);
    let arrow = game.arrows().iter().next().unwrap();
    assert!(arrow.position[2] > 6.0 && arrow.velocity[2] > 0.0);
}

/// `blockUsingItem` is not for a projectile, whatever its shooter holds by the time it lands.
#[test]
fn a_blocked_arrow_does_not_disable_the_shield() {
    let (mut game, id, other) = duel(GameType::Survival);
    hold(&mut game, other, 0, "minecraft:shield", None);
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [180.0, 0.0],
    };
    game.input(other, input).unwrap();
    run(&mut game, 10);
    shoot(&mut game, id, 25);
    hold(&mut game, id, 0, "minecraft:iron_axe", None);
    run(&mut game, 2);
    assert_eq!(health(&game, other), 20.0);
    assert!(game.players[&other].is_using());
}

/// An archer and a cow five blocks ahead, summoned with `data`.
fn cow(data: &str) -> (Game, i32, i32) {
    let (mut game, id) = archer(GameType::Survival, 3, 0.0);
    // Still: a cow which strolls could leave the flight.
    let data = data.strip_prefix('{').map_or_else(
        || "{NoAI:1b}".to_string(),
        |rest| format!("{{NoAI:1b,{rest}"),
    );
    game.run_console(&format!("summon cow 0.5 {FLOOR} 5.5 {data}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    (game, id, cow)
}

#[test]
fn an_arrow_bounces_off_a_creature_which_refuses_it() {
    let (mut game, id, cow) = cow("{Invulnerable:1b}");
    shoot(&mut game, id, 10);
    run(&mut game, 6);
    let arrow = game.arrows().iter().next().expect("not used up");
    assert!(arrow.velocity[2] < 0.0, "{:?}", arrow.velocity);
    assert_eq!(game.entities.store.get::<Mob>(cow).unwrap().health, 10.0);
}

#[test]
fn pvp_off_spares_no_creature() {
    let (mut game, id, cow) = cow("");
    game.game_rules.values.pvp = false;
    shoot(&mut game, id, 10);
    run(&mut game, 6);
    assert_eq!(game.entities.store.get::<Mob>(cow).unwrap().health, 7.0);
}

/// `EntityEquipmentPredicate` of the direct attacker: an arrow holds nothing.
#[test]
fn what_the_shooter_holds_does_not_cook_the_beef() {
    let (mut game, id, cow) = cow("");
    game.entities.store.get_mut::<Mob>(cow).unwrap().health = 1.0;
    shoot(&mut game, id, 10);
    let mut levels = Compound::new();
    levels.insert("minecraft:fire_aspect", Tag::Int(2));
    let mut components = Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(levels));
    hold(&mut game, id, 0, "minecraft:iron_sword", Some(components));
    run(&mut game, 6);
    let items: Vec<Item> = game
        .items()
        .iter()
        .map(|item| item.stack.kind.item)
        .collect();
    assert!(items.contains(&Item::BEEF), "{items:?}");
    assert!(!items.contains(&Item::COOKED_BEEF), "{items:?}");
}

#[test]
fn only_the_creatures_around_a_flight_are_looked_at() {
    let (mut game, id) = archer(GameType::Survival, 3, 0.0);
    game.run_console(&format!("summon cow 0.5 {FLOOR} 3.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let near = game.mobs().iter().next().unwrap().id;
    game.run_console(&format!("summon cow 0.5 {FLOOR} 40.5 {{NoAI:1b}}"), true);
    game.run_console(&format!("summon cow 30.5 {FLOOR} 3.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    assert_eq!(game.mobs().iter().count(), 3);
    shoot(&mut game, id, 25);
    let arrow = game.arrows().iter().next().unwrap().id;
    let targets = game.targets();
    let looked: Vec<i32> = targets.of(arrow).iter().map(|target| target.id).collect();
    assert_eq!(looked, [id, near]);
    // Nor were the far ones even asked for.
    assert_eq!(targets.looked, 1);
}

/// Summons a still cow at `cow` and throws an arrow from `from`, and says its health.
fn cow_hit_from(cow: [f64; 3], from: [f64; 3], velocity: [f64; 3]) -> f32 {
    let (mut game, id) = archer(GameType::Survival, 3, 0.0);
    let [x, y, z] = cow;
    game.run_console(&format!("summon cow {x} {y} {z} {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    shoot(&mut game, id, 10);
    place(&mut game, from, velocity);
    run(&mut game, 1);
    game.entities.store.get::<Mob>(cow).unwrap().health
}

/// The box searched is stretched along the movement, whichever way it goes.
#[test]
fn an_arrow_hits_a_creature_north_west_and_below() {
    let cow = [0.5, FLOOR, 8.5];
    let north = cow_hit_from(cow, [0.5, FLOOR + 1.0, 11.5], [0.0, 0.0, -3.0]);
    let west = cow_hit_from(cow, [3.5, FLOOR + 1.0, 8.5], [-3.0, 0.0, 0.0]);
    let down = cow_hit_from(cow, [0.5, FLOOR + 4.0, 8.5], [0.0, -3.0, 0.0]);
    assert!(
        north < 10.0 && west < 10.0 && down < 10.0,
        "{north} {west} {down}"
    );
}

/// Its feet are in the next section, its box reaches into the flight.
#[test]
fn a_creature_filed_in_the_next_section_is_found() {
    let (mut game, id) = archer(GameType::Survival, 3, 0.0);
    game.run_console(&format!("summon cow 0.5 {FLOOR} 16.3 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    shoot(&mut game, id, 10);
    // The searched box ends at 15.95: the cow begins at 15.85, its feet are past 16.
    place(&mut game, [0.5, FLOOR + 1.0, 14.2], [0.0, 0.0, 0.5]);
    let arrow = game.arrows().iter().next().unwrap().id;
    assert!(game.targets().of(arrow).iter().any(|one| one.id == cow));
}

/// Vanilla reads Looting from what the shooter holds when the arrow lands.
#[test]
fn looting_in_the_hand_counts_for_a_kill_by_arrow() {
    let (mut game, id) = archer(GameType::Survival, 3, 0.0);
    let mut levels = Compound::new();
    levels.insert("minecraft:looting", Tag::Int(255));
    let mut components = Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(levels));
    // Two cows: without Looting they give 10 at most, with it about 500.
    for x in [0.5, 4.5] {
        game.run_console(&format!("summon cow {x} {FLOOR} 8.5 {{NoAI:1b}}"), true);
        advance(&mut game, &[]);
        let cow = game.mobs().iter().find(|mob| !mob.dead()).unwrap().id;
        game.entities.store.get_mut::<Mob>(cow).unwrap().health = 1.0;
        let playing = game.players.get_mut(&id).unwrap();
        let bow = Stack::plain(Item::BOW, 1);
        playing.player.inventory_mut().slots[0] = Slot::Stack(bow);
        shoot(&mut game, id, 10);
        place(&mut game, [x, FLOOR + 1.0, 5.5], [0.0, 0.0, 3.0]);
        hold(
            &mut game,
            id,
            0,
            "minecraft:iron_sword",
            Some(components.clone()),
        );
        run(&mut game, 1);
        let playing = game.players.get_mut(&id).unwrap();
        let arrows = Stack::plain(Item::ARROW, 3);
        playing.player.inventory_mut().slots[9] = Slot::Stack(arrows);
    }
    let dropped: i32 = game.items().iter().map(|item| item.stack.count).sum();
    assert!(dropped > 10, "{dropped}");
}

/// Shoots the other player with arrows of `item` with these components.
fn shoot_with(item: &str, components: Compound) -> (Game, i32) {
    let (mut game, id, other) = duel(GameType::Survival);
    quiver(&mut game, id, item, components);
    shoot(&mut game, id, 10);
    run(&mut game, 8);
    assert!(health(&game, other) < 20.0);
    (game, other)
}

/// Three of `item` with `components` to shoot from.
fn quiver(game: &mut Game, id: i32, item: &str, components: Compound) {
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(9));
    entry.insert("id", Tag::String(item.into()));
    entry.insert("count", Tag::Int(3));
    entry.insert("components", Tag::Compound(components));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    let Slot::Stack(arrows) = Inventory::read(&file).slots[9].clone() else {
        panic!("no arrows")
    };
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[9] = Slot::Stack(arrows);
}

fn lasting(game: &Game, id: i32, effect: MobEffect) -> Option<i32> {
    let held = game.players[&id].player.effects.get(effect)?;
    Some(held.duration)
}

#[test]
fn a_spectral_arrow_makes_its_target_glow() {
    let (game, other) = shoot_with("minecraft:spectral_arrow", Compound::new());
    let left = lasting(&game, other, MobEffect::GLOWING).unwrap();
    assert!((190..=200).contains(&left), "{left}");
}

/// An eighth of the duration of the potion (`potion_duration_scale` of the item).
#[test]
fn a_tipped_arrow_gives_an_eighth_of_its_effects() {
    let mut poison = Compound::new();
    poison.insert("id", Tag::String("minecraft:poison".into()));
    poison.insert("duration", Tag::Int(800));
    let mut contents = Compound::new();
    contents.insert("custom_effects", Tag::List(vec![Tag::Compound(poison)]));
    let mut components = Compound::new();
    components.insert("minecraft:potion_contents", Tag::Compound(contents));
    let (game, other) = shoot_with("minecraft:tipped_arrow", components);
    let left = lasting(&game, other, MobEffect::POISON).unwrap();
    assert!((90..=100).contains(&left), "{left}");
}

/// A tipped arrow which has stuck 600 ticks is a plain one: a puff, its colour gone.
#[test]
fn a_tipped_arrow_in_the_ground_washes_out() {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    game.players.get_mut(&id).unwrap().loading = 0;
    let line = format!(
        "summon arrow 8.5 {} 0.5 {{Motion:[0.0d,-1.0d,0.0d],item:{{id:\"minecraft:tipped_arrow\",count:1,components:{{\"minecraft:potion_contents\":\"minecraft:swiftness\"}}}}}}",
        FLOOR + 1.0
    );
    packets(&mut game, id);
    game.run_console(&line, true);
    let color = potions::potion_contents(&game.arrows().iter().next().unwrap().stack).color();
    let told = |packets: Vec<Clientbound<'static>>, value: i32| {
        packets.iter().any(|packet| {
            matches!(packet, Clientbound::SetEntityData(data)
                if data.values.contains(&(11, EntityValue::Int(value))))
        })
    };
    assert!(told(packets(&mut game, id), color));
    run(&mut game, 599);
    let one = game.arrows().iter().next().unwrap();
    assert!(one.in_ground && one.stack.kind.item == Item::TIPPED_ARROW);
    packets(&mut game, id);
    run(&mut game, 5);
    let one = game.arrows().iter().next().unwrap();
    assert_eq!(one.stack.kind.item, Item::ARROW);
    let sent = packets(&mut game, id);
    let puffs = sent
        .iter()
        .filter(|packet| matches!(packet, Clientbound::EntityEvent(event) if event.event == 0))
        .count();
    assert_eq!(puffs, 1);
    assert!(told(sent, -1));
}

#[test]
fn a_spectral_arrow_keeps_how_long_it_makes_glow() {
    let (mut game, _, other) = duel(GameType::Survival);
    let stack = Stack::plain(Item::SPECTRAL_ARROW, 1);
    let mut one = Arrow::new(99, 5, [0.0, FLOOR, 0.0], stack);
    one.kind = EntityType::SPECTRAL_ARROW;
    assert_eq!(one.save().get("Duration"), Some(&Tag::Int(200)));
    let mut data = one.save();
    data.insert("Duration", Tag::Int(40));
    let read = Arrow::load(99, &data, 1).unwrap();
    assert_eq!(read.glow, 40);
    let at = game.players[&other].player.position;
    let line = format!(
        "summon spectral_arrow {} {} {} {{Motion:[0.0d,-1.0d,0.0d],Duration:40}}",
        at[0],
        at[1] + 2.5,
        at[2]
    );
    game.run_console(&line, true);
    run(&mut game, 3);
    let left = lasting(&game, other, MobEffect::GLOWING).unwrap();
    assert!((35..=40).contains(&left), "{left}");
}

/// Creatures have no timed effects, but an instant one acts.
#[test]
fn a_tipped_arrow_of_healing_heals_a_creature_it_hurts() {
    let (mut game, _, _) = duel(GameType::Survival);
    game.run_console(&format!("summon cow 8.5 {FLOOR} 8.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    let health = |game: &Game| game.entities.store.get::<Mob>(cow).unwrap().health;
    for (potion, expected) in [("healing", 10.0), ("harming", 4.0)] {
        game.entities
            .store
            .get_mut::<Mob>(cow)
            .unwrap()
            .set_health(10.0);
        let line = format!(
            "summon arrow 8.5 {} 8.5 {{Motion:[0.0d,-1.0d,0.0d],damage:2.0d,item:{{id:\"minecraft:tipped_arrow\",count:1,components:{{\"minecraft:potion_contents\":\"minecraft:{potion}\"}}}}}}",
            FLOOR + 2.5
        );
        game.run_console(&line, true);
        run(&mut game, 3);
        assert_eq!(health(&game), expected, "{potion}");
        run(&mut game, 30);
    }
}

#[test]
fn a_plain_arrow_has_no_colour() {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    game.players.get_mut(&id).unwrap().loading = 0;
    packets(&mut game, id);
    game.run_console(&format!("summon arrow 8.5 {} 0.5", FLOOR + 1.0), true);
    let sent = packets(&mut game, id);
    assert!(
        !sent
            .iter()
            .any(|packet| matches!(packet, Clientbound::SetEntityData(data)
        if data.values.iter().any(|value| value.0 == 11)))
    );
}

/// Only a potion washes out, and only a plain arrow tells a colour.
#[test]
fn a_spectral_arrow_stays_itself_in_the_ground() {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    game.players.get_mut(&id).unwrap().loading = 0;
    packets(&mut game, id);
    for extra in [
        "",
        ",item:{id:\"minecraft:tipped_arrow\",count:1,components:{\"minecraft:potion_contents\":\"minecraft:swiftness\"}}",
    ] {
        let line = format!(
            "summon spectral_arrow 8.5 {} 0.5 {{Motion:[0.0d,-1.0d,0.0d]{extra}}}",
            FLOOR + 1.0
        );
        game.run_console(&line, true);
    }
    run(&mut game, 610);
    let kept: Vec<Item> = game.arrows().iter().map(|a| a.stack.kind.item).collect();
    assert_eq!(kept, [Item::SPECTRAL_ARROW, Item::TIPPED_ARROW]);
    assert!(!packets(&mut game, id).iter().any(|packet| {
        matches!(packet, Clientbound::SetEntityData(data)
            if data.values.iter().any(|value| value.0 == 11))
            || matches!(packet, Clientbound::EntityEvent(event) if event.event == 0)
    }));
    let plain = Arrow::new(99, 5, [0.0, FLOOR, 0.0], Stack::plain(Item::ARROW, 1));
    assert_eq!(plain.save().get("Duration"), None);
}

/// The count starts over when it falls.
#[test]
fn an_arrow_which_falls_again_has_not_stuck() {
    let mut arrow = Arrow::new(99, 5, [8.5, FLOOR + 3.0, 0.5], Stack::plain(Item::ARROW, 1));
    let (game, _) = world(GameType::Survival, &[]);
    arrow.ground_time = 400;
    let (mut collider, mut random) = (Collider::default(), LegacyRandom::new(1));
    arrow.tick(&game.chunks, &mut collider, &mut random, -64, &[]);
    assert_eq!(arrow.ground_time, 0);
}

/// A tipped arrow of poison at one who `guard` has made safe from it.
fn poisons(mode: GameType, guard: impl FnOnce(&mut Game, i32, i32)) -> bool {
    let (mut game, id, other) = duel(mode);
    let mut contents = Compound::new();
    contents.insert(
        "minecraft:potion_contents",
        Tag::String("minecraft:poison".into()),
    );
    quiver(&mut game, id, "minecraft:tipped_arrow", contents);
    guard(&mut game, id, other);
    run(&mut game, 8);
    lasting(&game, other, MobEffect::POISON).is_some()
}

#[test]
fn a_hit_which_does_not_hurt_gives_nothing() {
    let survival = GameType::Survival;
    assert!(poisons(survival, |game, id, _| shoot(game, id, 10)));
    assert!(!poisons(GameType::Creative, |game, id, _| shoot(
        game, id, 10
    )));
    assert!(!poisons(survival, |game, id, _| {
        game.game_rules.values.pvp = false;
        shoot(game, id, 10);
    }));
    assert!(!poisons(survival, |game, id, other| {
        hold(game, other, 0, "minecraft:shield", None);
        let input = Input::UseItem {
            sequence: 1,
            offhand: false,
            rotation: [180.0, 0.0],
        };
        game.input(other, input).unwrap();
        run(game, 10);
        shoot(game, id, 10);
    }));
    assert!(!poisons(survival, |game, id, other| {
        shoot(game, id, 10);
        game.hurt(other, "minecraft:generic", 15.0);
    }));
}

/// The item of a summoned arrow of `kind`, its potion contents as written.
fn summoned(game: &mut Game, kind: &str, height: f64, at: [f64; 2], item: &str) {
    let line = format!(
        "summon {kind} {} {height} {} {{Motion:[0.0d,-1.0d,0.0d],item:{item}}}",
        at[0], at[1]
    );
    game.run_console(&line, true);
}

fn tipped(contents: &str) -> String {
    format!(
        "{{id:\"minecraft:tipped_arrow\",count:1,components:{{\"minecraft:potion_contents\":{contents}}}}}"
    )
}

/// What an arrow gives goes by the entity, not by the item it carries.
#[test]
fn the_entity_says_what_an_arrow_gives() {
    let swiftness = tipped("\"minecraft:swiftness\"");
    let spectral = "{id:\"minecraft:spectral_arrow\",count:1}".to_owned();
    for (kind, item, glows) in [
        ("spectral_arrow", &swiftness, true),
        ("arrow", &spectral, false),
    ] {
        let (mut game, _, other) = duel(GameType::Survival);
        let at = game.players[&other].player.position;
        summoned(&mut game, kind, at[1] + 2.5, [at[0], at[2]], item);
        run(&mut game, 3);
        assert!(health(&game, other) < 20.0, "{kind}");
        assert_eq!(
            lasting(&game, other, MobEffect::GLOWING).is_some(),
            glows,
            "{kind}"
        );
        assert_eq!(lasting(&game, other, MobEffect::SPEED), None, "{kind}");
    }
}

/// A colour of its own or effects of its own are a potion too.
#[test]
fn a_custom_potion_has_its_colour() {
    let (mut game, _) = world(GameType::Survival, &[]);
    for contents in [
        "{custom_color:1193046}",
        "{custom_effects:[{id:\"minecraft:speed\",duration:100}]}",
    ] {
        summoned(
            &mut game,
            "arrow",
            FLOOR + 1.0,
            [8.5, 0.5],
            &tipped(contents),
        );
    }
    let colors: Vec<i32> = game.arrows().iter().map(|arrow| arrow.color).collect();
    assert_eq!(colors.len(), 2);
    assert!(colors.iter().all(|&color| color != -1), "{colors:?}");
}

/// Without a duration, an instant effect of its own does nothing.
#[test]
fn an_instant_effect_of_no_duration_heals_no_creature() {
    let (mut game, _, _) = duel(GameType::Survival);
    game.run_console(&format!("summon cow 8.5 {FLOOR} 8.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    let cow = game.mobs().iter().next().unwrap().id;
    game.entities
        .store
        .get_mut::<Mob>(cow)
        .unwrap()
        .set_health(10.0);
    let item = tipped("{custom_effects:[{id:\"minecraft:instant_health\"}]}");
    summoned(&mut game, "arrow", FLOOR + 2.5, [8.5, 8.5], &item);
    run(&mut game, 3);
    assert!(game.entities.store.get::<Mob>(cow).unwrap().health < 10.0);
}

#[test]
fn an_arrow_meets_the_head_of_a_large_player() {
    for (scale, hurt) in [("1", false), ("2", true)] {
        let (mut game, id, other) = duel(GameType::Survival);
        game.run_console(&format!("attribute p2 scale base set {scale}"), true);
        game.players.get_mut(&other).unwrap().player.position = [0.5, FLOOR - 2.0, 5.5];
        shoot(&mut game, id, 25);
        run(&mut game, 3);
        // One which met nobody is well past them, still flying.
        let past = |arrow: &Arrow| arrow.position[2] > 6.0 && arrow.velocity[2] > 0.0;
        assert_eq!(!game.arrows().iter().any(past), hurt, "{scale}");
    }
}

/// A trident in hand, drawn for `ticks`.
fn trident(mode: GameType, ticks: usize) -> (Game, i32, i32) {
    let (mut game, id, other) = duel(GameType::Survival);
    switch(&mut game, id, mode);
    hold(&mut game, id, 0, "minecraft:trident", None);
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [0.0, 0.0],
    };
    game.input(id, input).unwrap();
    run(&mut game, ticks);
    let release = Input::Action {
        sequence: 2,
        action: Kind::ReleaseUseItem,
        position: BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
    };
    packets(&mut game, id);
    game.input(id, release).unwrap();
    (game, id, other)
}

fn in_hand(game: &mut Game, id: i32) -> Option<Stack> {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    match &player.inventory_mut().slots[0] {
        Slot::Stack(stack) => Some(stack.clone()),
        _ => None,
    }
}

#[test]
fn a_trident_let_go_after_ten_ticks_is_thrown_worn_by_one() {
    let (mut game, id, _) = trident(GameType::Survival, 9);
    assert!(game.arrows().is_empty());
    assert!(in_hand(&mut game, id).is_some());

    let (mut game, id, _) = trident(GameType::Survival, 10);
    assert!(in_hand(&mut game, id).is_none());
    let one = game.arrows().iter().next().unwrap();
    assert_eq!(
        (one.kind, one.pickup),
        (EntityType::TRIDENT, Pickup::Allowed)
    );
    assert_eq!(one.stack.durability(), Some((1, 250)));
    assert!((one.velocity[2] - 2.5).abs() < 0.1, "{:?}", one.velocity);
    assert_eq!(one.owner_id, id);
    let thrown = one.id;
    let sound = i32::from(SoundEvent::ITEM_TRIDENT_THROW.id());
    let sent = packets(&mut game, id);
    // It goes with the trident, not from where the thrower stood.
    assert!(
        sent.iter()
            .any(|packet| matches!(packet, Clientbound::SoundEntity(heard)
        if heard.sound.registered().unwrap() == sound && heard.entity_id.0 == thrown))
    );

    // Creative keeps it, unworn, and the thrown one is for creative only.
    let (mut game, id, _) = trident(GameType::Creative, 10);
    let kept = in_hand(&mut game, id).unwrap();
    assert_eq!(kept.durability(), Some((0, 250)));
    let one = game.arrows().iter().next().unwrap();
    assert_eq!(one.pickup, Pickup::CreativeOnly);
}

#[test]
fn a_trident_about_to_break_or_with_riptide_is_not_drawn() {
    let worn = |damage: i32| {
        let mut components = Compound::new();
        components.insert("minecraft:damage", Tag::Int(damage));
        components
    };
    let mut riptide = Compound::new();
    let mut levels = Compound::new();
    levels.insert("minecraft:riptide", Tag::Int(1));
    riptide.insert("minecraft:enchantments", Tag::Compound(levels));
    for (components, drawn) in [(worn(248), true), (worn(249), false), (riptide, false)] {
        let (mut game, id, _) = duel(GameType::Survival);
        hold(&mut game, id, 0, "minecraft:trident", Some(components));
        let input = Input::UseItem {
            sequence: 1,
            offhand: false,
            rotation: [0.0, 0.0],
        };
        game.input(id, input).unwrap();
        assert_eq!(game.players[&id].is_using(), drawn);
    }
}

/// Eight of harm, once: then it turns off and falls, harmless, and stays in the world.
#[test]
fn a_trident_hurts_once_turns_off_and_stays() {
    let (mut game, id, other) = trident(GameType::Survival, 10);
    packets(&mut game, id);
    run(&mut game, 2);
    assert_eq!(health(&game, other), 12.0);
    let one = game.arrows().iter().next().unwrap();
    assert!(
        one.dealt && one.velocity[2] < 0.0 && one.velocity[2] > -0.1,
        "{:?}",
        one.velocity
    );
    let sound = i32::from(SoundEvent::ITEM_TRIDENT_HIT.id());
    let sent = packets(&mut game, id);
    assert!(
        sent.iter()
            .any(|packet| matches!(packet, Clientbound::Sound(heard)
        if heard.sound.registered().unwrap() == sound))
    );
    assert_eq!(game.players[&other].damage.arrows, 0);
    game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, -20.0];
    run(&mut game, 40);
    // No second hit: they only heal since.
    assert!(health(&game, other) >= 12.0);
    let one = game.arrows().iter().next().unwrap();
    assert!(one.in_ground);
    assert_eq!(one.stack.kind.item, Item::TRIDENT);
}

#[test]
fn a_trident_lands_with_its_own_sound_and_only_its_thrower_takes_it() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    advance(&mut game, &[]);
    for one in [id, other] {
        game.players.get_mut(&one).unwrap().loading = 0;
    }
    game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, 12.5];
    game.players.get_mut(&other).unwrap().player.position = [8.5, FLOOR, 12.5];
    let line = format!(
        "summon trident 0.5 {} 5.5 {{Motion:[0.0d,-1.0d,0.0d]}}",
        FLOOR + 1.0
    );
    packets(&mut game, id);
    game.run_console(&line, true);
    let arrow = game.arrows().iter().next().unwrap().id;
    let owner = game.players[&id].uuid;
    let flying = game.entities.store.get_mut::<Arrow>(arrow).unwrap();
    (flying.owner, flying.pickup) = (Some(owner), Pickup::Allowed);
    run(&mut game, 12);
    let sound = i32::from(SoundEvent::ITEM_TRIDENT_HIT_GROUND.id());
    let heard = packets(&mut game, id).iter().any(|packet| {
        matches!(packet, Clientbound::Sound(heard)
        if heard.sound.registered().unwrap() == sound)
    });
    assert!(heard);
    let at = game.arrows().iter().next().unwrap().position;
    game.players.get_mut(&other).unwrap().player.position = [at[0], FLOOR, at[2]];
    run(&mut game, 2);
    assert_eq!(game.arrows().iter().count(), 1);
    game.players.get_mut(&other).unwrap().player.position = [8.5, FLOOR, 12.5];
    game.players.get_mut(&id).unwrap().player.position = [at[0], FLOOR, at[2]];
    run(&mut game, 2);
    assert!(game.arrows().is_empty());
}

#[test]
fn a_saved_trident_remembers_its_hit_and_glints_if_enchanted() {
    let mut one = Arrow::new(9, 5, [0.5, FLOOR, 0.5], Stack::plain(Item::TRIDENT, 1));
    assert_eq!(one.kind, EntityType::TRIDENT);
    one.dealt = true;
    let data = one.save();
    assert_eq!(
        data.get("id"),
        Some(&Tag::String("minecraft:trident".into()))
    );
    assert!(Arrow::load(9, &data, 1).unwrap().dealt);
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    game.players.get_mut(&id).unwrap().loading = 0;
    for (components, glints) in [
        ("", false),
        (
            ",components:{\"minecraft:enchantments\":{\"minecraft:impaling\":1}}",
            true,
        ),
    ] {
        packets(&mut game, id);
        let line = format!(
            "summon trident 8.5 {} 0.5 {{item:{{id:\"minecraft:trident\",count:1{components}}}}}",
            FLOOR + 1.0
        );
        game.run_console(&line, true);
        let told = packets(&mut game, id).iter().any(|packet| {
            matches!(packet, Clientbound::SetEntityData(data)
            if data.values.contains(&(12, EntityValue::Boolean(true))))
        });
        assert_eq!(told, glints);
    }
}

/// Four ticks in a block and it hurts no more; water hardly slows it.
#[test]
fn a_trident_in_a_block_becomes_harmless_and_water_hardly_slows_one() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let line = format!(
        "summon trident 0.5 {} 5.5 {{Motion:[0.0d,-1.0d,0.0d]}}",
        FLOOR + 0.5
    );
    game.run_console(&line, true);
    let dealt = |game: &Game| game.arrows().iter().next().unwrap().dealt;
    run(&mut game, 4);
    assert!(game.arrows().iter().next().unwrap().in_ground && !dealt(&game));
    run(&mut game, 6);
    assert!(dealt(&game));

    let y = FLOOR as i32 + 5;
    let water = blazerod_data::Block::WATER;
    let pool = [
        ([0, y, 5], water),
        ([0, y, 6], water),
        ([0, y - 1, 5], water),
    ];
    let (mut game, _) = world(GameType::Survival, &pool);
    let line = format!(
        "summon trident 0.5 {} 5.5 {{Motion:[0.0d,0.0d,0.5d]}}",
        f64::from(y) + 0.3
    );
    game.run_console(&line, true);
    run(&mut game, 2);
    // The second tick starts in the water.
    let speed = game.arrows().iter().next().unwrap().velocity[2];
    assert!(speed > 0.48, "{speed}");
}

/// A thing may say that it does not glint; a trident nobody threw is anybody's.
#[test]
fn a_trident_without_glint_or_owner() {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    game.players.get_mut(&id).unwrap().loading = 0;
    packets(&mut game, id);
    let line = format!(
        "summon trident 0.5 {} 5.5 {{pickup:1b,Motion:[0.0d,-1.0d,0.0d],item:{{id:\"minecraft:trident\",count:1,components:{{\"minecraft:enchantments\":{{\"minecraft:impaling\":1}},\"minecraft:enchantment_glint_override\":0b}}}}}}",
        FLOOR + 1.0
    );
    game.run_console(&line, true);
    assert!(!packets(&mut game, id).iter().any(|packet| {
        matches!(packet, Clientbound::SetEntityData(data)
        if data.values.contains(&(12, EntityValue::Boolean(true))))
    }));
    run(&mut game, 12);
    let at = game.arrows().iter().next().unwrap().position;
    game.players.get_mut(&id).unwrap().player.position = [at[0], FLOOR, at[2]];
    run(&mut game, 2);
    assert!(game.arrows().is_empty());
}

/// What has had its hit passes through; what wore out while drawn is not thrown.
#[test]
fn a_spent_trident_meets_nobody_and_a_worn_out_one_stays_in_hand() {
    let (mut game, _, other) = duel(GameType::Survival);
    let line = format!(
        "summon trident 0.5 {} 3.5 {{DealtDamage:1b,Motion:[0.0d,0.0d,2.0d]}}",
        FLOOR + 1.0
    );
    game.run_console(&line, true);
    run(&mut game, 3);
    assert_eq!(health(&game, other), 20.0);
    assert!(game.arrows().iter().next().unwrap().position[2] > 6.0);

    let (mut game, id, _) = duel(GameType::Survival);
    hold(&mut game, id, 0, "minecraft:trident", None);
    draw(&mut game, id);
    run(&mut game, 10);
    let mut components = Compound::new();
    components.insert("minecraft:damage", Tag::Int(249));
    hold(&mut game, id, 0, "minecraft:trident", Some(components));
    let_go(&mut game, id);
    run(&mut game, 1);
    assert!(game.arrows().is_empty() && in_hand(&mut game, id).is_some());
}

/// A target at the floor with a lamp beside it, and something summoned to fall on it: the ticks
/// for which it gives a signal, with that signal, and whether the lamp was lit.
fn on_a_target(what: &str, x: f64) -> (usize, u8, bool) {
    use crate::collision::BlockView;
    let (mut game, _) = archer(GameType::Creative, 0, 0.0);
    let (at, lamp) = ([8, FLOOR as i32, 8], [9, FLOOR as i32, 8]);
    for (pos, block) in [
        (at, blazerod_data::Block::TARGET),
        (lamp, blazerod_data::Block::REDSTONE_LAMP),
    ] {
        let state = block.default_state();
        game.chunks
            .change_block(pos, state, crate::world_change::UPDATE_ALL);
    }
    let line = format!(
        "summon {what} {x} {} 8.5 {{Motion:[0.0d,-1.0d,0.0d]}}",
        FLOOR + 3.0
    );
    game.run_console(&line, true);
    let (mut lasted, mut most, mut lit) = (0, 0, false);
    let [x, y, z] = at;
    for _ in 0..60 {
        game.tick();
        let state = game.chunks.block_state(x, y, z).expect("loaded");
        let power = state
            .get(blazerod_data::properties::POWER)
            .expect("a target");
        lasted += usize::from(power > 0);
        most = most.max(power);
        let [x, y, z] = lamp;
        let state = game.chunks.block_state(x, y, z).expect("loaded");
        lit |= state.get(blazerod_data::properties::LIT) == Some(true);
    }
    (lasted, most, lit)
}

#[test]
fn a_target_gives_a_signal_20_ticks_after_an_arrow_and_8_after_a_snowball() {
    assert_eq!(on_a_target("arrow", 8.5), (20, 15, true));
    assert_eq!(on_a_target("snowball", 8.5), (8, 15, true));
    // A trident is an arrow to it.
    assert_eq!(on_a_target("trident", 8.5), (20, 15, true));
    assert_eq!(on_a_target("arrow", 8.75), (20, 8, true));
}

#[test]
fn a_target_set_down_with_a_signal_and_no_tick_loses_it() {
    use crate::collision::BlockView;
    let (mut game, _) = archer(GameType::Creative, 0, 0.0);
    let at = [8, FLOOR as i32, 8];
    let powered = blazerod_data::Block::TARGET.default_state();
    let powered = powered
        .set(blazerod_data::properties::POWER, 9)
        .expect("a target");
    game.chunks
        .change_block(at, powered, crate::world_change::UPDATE_ALL);
    let [x, y, z] = at;
    let state = game.chunks.block_state(x, y, z).expect("loaded");
    assert_eq!(state.get(blazerod_data::properties::POWER), Some(0));
}

/// Changes the block at `pos` as a command does.
fn put(game: &mut Game, pos: [i32; 3], state: blazerod_data::BlockState) {
    game.chunks
        .change_block(pos, state, crate::world_change::UPDATE_ALL);
}

fn there(game: &Game, [x, y, z]: [i32; 3]) -> blazerod_data::BlockState {
    use crate::collision::BlockView;
    game.chunks.block_state(x, y, z).expect("loaded")
}

#[test]
fn a_target_hit_again_keeps_its_signal_and_only_a_target_takes_one() {
    use blazerod_data::{Block, properties};

    use crate::block::Direction;
    let mut game = archer(GameType::Creative, 0, 0.0).0;
    let (at, other) = ([8, FLOOR as i32, 8], [6, FLOOR as i32, 8]);
    put(&mut game, at, Block::TARGET.default_state());
    put(&mut game, other, Block::DAYLIGHT_DETECTOR.default_state());
    let middle = [8.5, FLOOR + 1.0, 8.5];
    game.chunks.hit_target(at, middle, Direction::Up, 20);
    let edge = [8.0, FLOOR + 1.0, 8.5];
    game.chunks.hit_target(at, edge, Direction::Up, 20);
    assert_eq!(there(&game, at).get(properties::POWER), Some(15));
    game.chunks.hit_target(other, middle, Direction::Up, 20);
    assert_eq!(
        there(&game, other),
        Block::DAYLIGHT_DETECTOR.default_state()
    );
}

#[test]
fn a_target_is_a_known_source_and_keeps_its_signal_while_its_tick_waits() {
    use blazerod_data::{Block, properties};

    use crate::block::Direction;
    let mut game = archer(GameType::Creative, 0, 0.0).0;
    let [at, stone, trapdoor, beside] = [8, 9, 10, 11].map(|x| [x, FLOOR as i32, 8]);
    put(&mut game, at, Block::TARGET.default_state());
    put(&mut game, stone, Block::STONE.default_state());
    put(&mut game, trapdoor, Block::OAK_TRAPDOOR.default_state());
    game.chunks
        .hit_target(at, [8.5, FLOOR + 1.0, 8.5], Direction::Up, 200);
    let powered = there(&game, at);
    // Its signal does not go through the stone, and a trapdoor closes as beside any stone.
    put(&mut game, beside, Block::REDSTONE_BLOCK.default_state());
    put(&mut game, beside, Block::AIR.default_state());
    run(&mut game, 10);
    assert_eq!(there(&game, trapdoor).get(properties::POWERED), Some(false));
    put(&mut game, at, Block::AIR.default_state());
    put(&mut game, at, powered);
    assert_eq!(there(&game, at), powered);
}

/// What Loyalty would bring back is never lost; the trident of one who left is anybody's.
#[test]
fn a_trident_with_loyalty_stays_and_one_left_behind_is_anybodys() {
    let stuck = |loyalty: i32| {
        let (mut game, _) = world(GameType::Survival, &[]);
        let line = format!(
            "summon trident 0.5 {} 5.5 {{pickup:1b,Motion:[0.0d,-1.0d,0.0d],item:{{id:\"minecraft:trident\",count:1,components:{{\"minecraft:enchantments\":{{\"minecraft:loyalty\":{loyalty}}}}}}}}}",
            FLOOR + 1.0
        );
        game.run_console(&line, true);
        run(&mut game, 1300);
        // What is left of it has not aged.
        let aged = |arrow: &Arrow| arrow.save().get("life") != Some(&Tag::Short(0));
        (game.arrows().len(), game.arrows().iter().any(aged))
    };
    assert_eq!((stuck(0), stuck(1)), ((0, false), (1, false)));

    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    game.players.get_mut(&id).unwrap().loading = 0;
    let line = format!("summon trident 0.5 {} 5.5 {{pickup:1b}}", FLOOR + 1.0);
    game.run_console(&line, true);
    let arrow = game.arrows().iter().next().unwrap().id;
    let gone = game.entities.store.get_mut::<Arrow>(arrow).unwrap();
    gone.owner = Some(123_456);
    run(&mut game, 12);
    let at = game.arrows().iter().next().unwrap().position;
    game.players.get_mut(&id).unwrap().player.position = [at[0], FLOOR, at[2]];
    run(&mut game, 2);
    assert!(game.arrows().is_empty());
}

#[test]
fn whoever_sees_a_new_enchanted_trident_is_told_twice_that_it_glints() {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    game.players.get_mut(&id).unwrap().loading = 0;
    packets(&mut game, id);
    let line = format!(
        "summon trident 8.5 {} 0.5 {{item:{{id:\"minecraft:trident\",count:1,components:{{\"minecraft:enchantments\":{{\"minecraft:loyalty\":3}}}}}}}}",
        FLOOR + 1.0
    );
    game.run_console(&line, true);
    run(&mut game, 45);
    let told: Vec<_> = packets(&mut game, id)
        .into_iter()
        .filter(|packet| {
            matches!(packet, Clientbound::SetEntityData(data)
            if data.values.contains(&(12, EntityValue::Boolean(true))))
        })
        .collect();
    assert_eq!(told.len(), 2);
    // With its level of Loyalty.
    let loyalty = |data: &SetEntityData| data.values.contains(&(11, EntityValue::Byte(3)));
    assert!(
        told.iter()
            .all(|packet| matches!(packet, Clientbound::SetEntityData(data) if loyalty(data)))
    );
}

/// A trident with `level` of Loyalty in the hand of a survival player, thrown at the floor before
/// their feet.
fn thrown_down(level: i32) -> (Game, i32) {
    let (mut game, id) = archer(GameType::Survival, 0, 60.0);
    let mut levels = Compound::new();
    levels.insert("minecraft:loyalty", Tag::Int(level));
    let mut components = Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(levels));
    hold(&mut game, id, 0, "minecraft:trident", Some(components));
    draw(&mut game, id);
    run(&mut game, 10);
    let_go(&mut game, id);
    assert!(in_hand(&mut game, id).is_none());
    packets(&mut game, id);
    (game, id)
}

#[test]
fn loyalty_brings_a_trident_back_to_the_hand() {
    let (mut game, id) = thrown_down(1);
    let (mut flags, mut sounds) = (0, 0);
    let sound = i32::from(SoundEvent::ITEM_TRIDENT_RETURN.id());
    for _ in 0..100 {
        run(&mut game, 1);
        for packet in packets(&mut game, id) {
            match packet {
                Clientbound::SetEntityData(data) => {
                    flags += usize::from(data.values.contains(&(8, EntityValue::Byte(2))));
                }
                Clientbound::Sound(heard) if heard.sound.registered().unwrap() == sound => {
                    assert_eq!(heard.volume, 10.0);
                    sounds += 1;
                }
                _ => {}
            }
        }
    }
    assert!(game.arrows().is_empty());
    let back = in_hand(&mut game, id).unwrap();
    assert_eq!(
        (back.kind.item, back.durability()),
        (Item::TRIDENT, Some((1, 250)))
    );
    assert_eq!((flags, sounds), (1, 1));

    // Without Loyalty it stays in the floor.
    let (mut game, id) = thrown_down(0);
    // Out of reach of where it lands.
    game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, -30.0];
    run(&mut game, 100);
    assert!(in_hand(&mut game, id).is_none());
    assert!(game.arrows().iter().next().unwrap().in_ground);
}

/// The stronger, the sooner.
#[test]
fn more_loyalty_brings_it_back_sooner() {
    let ticks = |level| {
        let (mut game, id) = thrown_down(level);
        run(&mut game, 5);
        // Far off, so that the way takes a while.
        game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, -30.0];
        let mut ticks = 0;
        while game.arrows().iter().any(|arrow| arrow.position[2] > -20.0) {
            run(&mut game, 1);
            ticks += 1;
            assert!(ticks < 500);
        }
        ticks
    };
    assert!(ticks(3) < ticks(1));
}

/// Who cannot take it gets an item where it was; while nobody is there it waits.
#[test]
fn a_loyal_trident_falls_for_the_dead_and_spectators_and_waits_for_the_absent() {
    for dead in [true, false] {
        let (mut game, id) = thrown_down(1);
        let player = &mut game.players.get_mut(&id).unwrap().player;
        match dead {
            true => player.health = 0.0,
            false => player.game_mode = GameType::Spectator,
        }
        player.position = [0.5, FLOOR, -30.0];
        // Before the dead are taken away, and their chunks with them.
        run(&mut game, 15);
        assert!(game.arrows().is_empty());
        let item = game.items().iter().next().unwrap();
        assert_eq!(item.stack.kind.item, Item::TRIDENT);
    }
    let (mut game, id) = thrown_down(1);
    run(&mut game, 1);
    // Out of reach: what nobody's owner is there for is anybody's.
    game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, -30.0];
    let arrow = game.arrows().iter().next().unwrap().id;
    game.entities.store.get_mut::<Arrow>(arrow).unwrap().owner = Some(123_456);
    run(&mut game, 100);
    assert!(game.arrows().iter().next().unwrap().in_ground);
}

/// One tick of the way back, through whatever is in it, by the numbers of the game.
#[test]
fn a_returning_trident_is_lifted_and_pulled_through_walls() {
    let (mut game, id) = thrown_down(3);
    run(&mut game, 1);
    game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, 0.5];
    let from = [0.5, FLOOR + 4.0, 10.5];
    place(&mut game, from, [0.2, 0.0, 0.0]);
    let arrow = game.arrows().iter().next().unwrap().id;
    game.entities.store.get_mut::<Arrow>(arrow).unwrap().dealt = true;
    // A block where it is: without physics it does not care.
    let cell = [0, FLOOR as i32 + 4, 10];
    let stone = blazerod_data::Block::STONE.default_state();
    game.chunks
        .change_block(cell, stone, crate::world_change::UPDATE_ALL);
    run(&mut game, 1);
    let way = [0.0, f64::from(1.62_f32) - 4.0, -10.0];
    let length = f64::hypot(way[1], way[2]);
    let pull = 0.05 * 3.0 / length;
    let speed = [0.2 * 0.95, way[1] * pull, way[2] * pull];
    let one = game.arrows().iter().next().unwrap();
    let at = [
        from[0] + speed[0],
        from[1] + way[1] * 0.015 * 3.0 + speed[1],
        from[2] + speed[2],
    ];
    for a in 0..3 {
        assert!(
            (one.position[a] - at[a]).abs() < 1.0e-9,
            "{:?} {at:?}",
            one.position
        );
        let left = speed[a] * f64::from(0.99_f32);
        assert!(
            (one.velocity[a] - left).abs() < 1.0e-9,
            "{:?}",
            one.velocity
        );
    }
    assert!(one.returning && one.pitch < 0.0 && !one.removed);
    // Its yaw turns away from where it goes, a fifth of the way at a time.
    assert!(one.yaw.abs() > 1.0, "{}", one.yaw);
}

/// Water slows it a hundredth a tick.
#[test]
fn water_slows_a_returning_trident_and_its_owner_takes_it_in_flight() {
    let (mut game, id) = thrown_down(1);
    run(&mut game, 1);
    let owner = &mut game.players.get_mut(&id).unwrap().player;
    owner.position = [0.5, FLOOR, -30.0];
    place(&mut game, [0.5, FLOOR + 4.0, 10.5], [0.0; 3]);
    let arrow = game.arrows().iter().next().unwrap().id;
    let one = game.entities.store.get_mut::<Arrow>(arrow).unwrap();
    (one.dealt, one.in_water, one.velocity) = (true, true, [1.0, 0.0, 0.0]);
    run(&mut game, 1);
    let one = game.arrows().iter().next().unwrap();
    // The pull is along -z: across, it keeps 0.95, then the water takes its part.
    let left = 0.95 * f64::from(0.99_f32);
    assert!(
        (one.velocity[0] - left).abs() < 1.0e-9,
        "{}",
        one.velocity[0]
    );

    // Met on its way, in the air, it is taken.
    let at = one.position;
    game.players.get_mut(&id).unwrap().player.position = [at[0], at[1] - 1.0, at[2]];
    // Done shaking from the floor.
    game.entities.store.get_mut::<Arrow>(arrow).unwrap().shake = 0;
    run(&mut game, 1);
    assert!(game.arrows().is_empty());
    assert!(in_hand(&mut game, id).is_some());
}

/// Out of a block it starts back on the tick after its fifth there, and is told at the pace of a
/// trident, not on every tick.
#[test]
fn a_loyal_trident_starts_back_in_time_and_is_told_now_and_then() {
    let (mut game, id) = thrown_down(1);
    let mut lain = 0;
    loop {
        let arrow = game.arrows().iter().next().unwrap();
        if arrow.returning {
            break;
        }
        lain = arrow.ground_time;
        run(&mut game, 1);
    }
    assert_eq!(lain, 5);

    game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, -30.0];
    packets(&mut game, id);
    let mut telling = 0;
    for _ in 0..40 {
        run(&mut game, 1);
        telling += usize::from(packets(&mut game, id).iter().any(|packet| {
            matches!(
                packet,
                Clientbound::SetEntityMotion(_) | Clientbound::EntityPositionSync(_)
            )
        }));
    }
    assert!(game.arrows().iter().next().unwrap().returning);
    assert!(telling <= 3, "{telling}");
}

/// What nobody may pick up, or only in creative, still comes back to its thrower's inventory.
#[test]
fn any_returning_trident_goes_to_its_thrower() {
    for pickup in [Pickup::Disallowed, Pickup::CreativeOnly] {
        let (mut game, id) = thrown_down(1);
        let arrow = game.arrows().iter().next().unwrap().id;
        game.entities.store.get_mut::<Arrow>(arrow).unwrap().pickup = pickup;
        run(&mut game, 100);
        assert!(game.arrows().is_empty(), "{pickup:?}");
        assert!(in_hand(&mut game, id).is_some(), "{pickup:?}");
    }
}

/// Water at the feet of who stands at the origin, or nothing.
fn pour(game: &mut Game, wet: bool) {
    let block = match wet {
        true => blazerod_data::Block::WATER,
        false => blazerod_data::Block::AIR,
    };
    let cell = [0, FLOOR as i32, 0];
    game.chunks
        .change_block(cell, block.default_state(), crate::world_change::UPDATE_ALL);
}

/// A player who holds a trident with `level` of Riptide, `wet` or not.
fn rider(level: i32, wet: bool) -> (Game, i32, i32) {
    let (mut game, id, other) = duel(GameType::Survival);
    let mut levels = Compound::new();
    levels.insert("minecraft:riptide", Tag::Int(level));
    let mut components = Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(levels));
    hold(&mut game, id, 0, "minecraft:trident", Some(components));
    pour(&mut game, wet);
    run(&mut game, 2);
    packets(&mut game, id);
    (game, id, other)
}

fn flags(game: &Game, id: i32) -> u8 {
    game.players[&id]
        .body
        .data
        .byte(crate::entity_data::LIVING_FLAGS)
}

#[test]
fn riptide_throws_the_wet_player_and_keeps_the_trident() {
    for level in 1..=3 {
        let (mut game, id, _) = rider(level, true);
        game.players.get_mut(&id).unwrap().player.on_ground = true;
        draw(&mut game, id);
        run(&mut game, 10);
        let before = game.players[&id].body.velocity;
        let from = game.players[&id].player.position;
        packets(&mut game, id);
        let_go(&mut game, id);
        let playing = &game.players[&id];
        // Level ahead, along the look, on top of the speed there was.
        let strength = f64::from(1.5 + 0.75 * (level - 1) as f32);
        assert!((playing.body.velocity[2] - before[2] - strength).abs() < 1.0e-3);
        // Off the ground.
        let up = playing.player.position[1] - from[1];
        assert!((up - f64::from(1.199_999_9_f32)).abs() < 1.0e-6, "{up}");
        assert!(!playing.player.on_ground);
        assert_eq!(flags(&game, id) & 4, 4);
        assert!(game.arrows().is_empty());
        let trident = in_hand(&mut game, id).unwrap();
        assert_eq!(trident.durability(), Some((1, 250)));
        let sound = [
            SoundEvent::ITEM_TRIDENT_RIPTIDE_1,
            SoundEvent::ITEM_TRIDENT_RIPTIDE_2,
            SoundEvent::ITEM_TRIDENT_RIPTIDE_3,
        ][level as usize - 1];
        let heard = packets(&mut game, id).into_iter().any(|packet| {
            // It goes with the thrower (`sound_entity`).
            matches!(packet, Clientbound::SoundEntity(heard)
                if heard.entity_id.0 == id
                    && heard.sound.registered().unwrap() == i32::from(sound.id()))
        });
        assert!(heard);
        run(&mut game, 1);
        let playing = &game.players[&id];
        assert_eq!(playing.body.pose, Pose::SpinAttack);
        run(&mut game, 17);
        assert_eq!(flags(&game, id) & 4, 4);
        packets(&mut game, id);
        run(&mut game, 3);
        assert_eq!(flags(&game, id) & 4, 0);
        assert_eq!(game.players[&id].body.pose, Pose::Standing);
        // The flag and the pose end the spin in one packet.
        let told: Vec<_> = packets(&mut game, id)
            .into_iter()
            .filter_map(|packet| match packet {
                Clientbound::SetEntityData(data) if data.entity_id == id => Some(data.values),
                _ => None,
            })
            .collect();
        let fields: Vec<Vec<u8>> = told
            .iter()
            .map(|values| values.iter().map(|field| field.0).collect())
            .collect();
        assert_eq!(fields, [[6, 8]]);
    }
}

/// Dry, it is not even drawn; dried while drawn, it does not leave.
#[test]
fn riptide_asks_for_water_or_rain() {
    let (mut game, id, _) = rider(1, false);
    draw(&mut game, id);
    assert!(game.players[&id].using.is_none());

    let (mut game, id, _) = rider(1, true);
    draw(&mut game, id);
    pour(&mut game, false);
    run(&mut game, 10);
    let_go(&mut game, id);
    assert!(game.players[&id].spin.is_none());
    assert_eq!(in_hand(&mut game, id).unwrap().durability(), Some((0, 250)));

    let (mut game, id) = in_the_rain(1);
    draw(&mut game, id);
    run(&mut game, 10);
    let_go(&mut game, id);
    assert!(game.players[&id].spin.is_some());
}

#[test]
fn a_spin_ends_what_a_burst_forgave() {
    let (mut game, id) = in_the_rain(3);
    let mut at = [0.5, FLOOR + 20.0, 0.5];
    game.players.get_mut(&id).unwrap().place(at);
    draw(&mut game, id);
    for _ in 0..12 {
        at[1] += 0.3;
        go(&mut game, id, at, false);
        run(&mut game, 1);
    }
    let_go(&mut game, id);
    let playing = game.players.get_mut(&id).unwrap();
    assert!(playing.spin.is_some());
    (playing.damage.impulse, playing.damage.grace) = (Some(at), 0);
    at[1] += 0.3;
    go(&mut game, id, at, false);
    assert_eq!(game.players[&id].damage.impulse, None);
}

/// The first one met is hit for eight, and the spin bounces off them.
#[test]
fn a_spin_attack_strikes_the_first_it_meets() {
    let (mut game, id, other) = rider(1, true);
    draw(&mut game, id);
    run(&mut game, 30);
    let_go(&mut game, id);
    let at = game.players[&id].player.position;
    game.players.get_mut(&other).unwrap().player.position = [at[0], at[1], at[2] + 0.4];
    let speed = game.players[&id].body.velocity[2];
    let whole = health(&game, other);
    game.tick_riptide(id);
    assert_eq!(whole - health(&game, other), 8.0);
    let playing = &game.players[&id];
    assert!(playing.spin.is_none());
    assert_eq!(flags(&game, id) & 4, 0);
    assert!(
        (playing.body.velocity[2] + speed * 0.2).abs() < 0.2,
        "{speed}"
    );

    // A spectator is passed through.
    let (mut game, id, other) = rider(1, true);
    switch(&mut game, other, GameType::Spectator);
    draw(&mut game, id);
    run(&mut game, 30);
    let_go(&mut game, id);
    let at = game.players[&id].player.position;
    game.players.get_mut(&other).unwrap().player.position = at;
    game.tick_riptide(id);
    assert!(game.players[&id].spin.is_some());

    // A creature is met too.
    let (mut game, id, _) = rider(1, true);
    draw(&mut game, id);
    run(&mut game, 30);
    let_go(&mut game, id);
    let [x, y, z] = game.players[&id].player.position;
    game.run_console(&format!("summon cow {x} {y} {z}"), true);
    let cow = game.mobs().iter().next().unwrap().id;
    let whole = game.mobs().get(cow).unwrap().health;
    game.tick_riptide(id);
    assert_eq!(whole - game.mobs().get(cow).unwrap().health, 8.0);
}

/// With the thrower gone, another takes only what anybody may.
#[test]
fn a_returning_trident_left_behind_keeps_its_pickup_rule_for_others() {
    for pickup in [Pickup::Disallowed, Pickup::CreativeOnly] {
        let (mut game, id) = thrown_down(1);
        run(&mut game, 1);
        let arrow = game.arrows().iter().next().unwrap().id;
        let one = game.entities.store.get_mut::<Arrow>(arrow).unwrap();
        (one.pickup, one.returning, one.shake) = (pickup, true, 0);
        one.owner = Some(123_456);
        let at = one.position;
        game.players.get_mut(&id).unwrap().player.position = [at[0], at[1], at[2]];
        game.pick_up_arrows();
        assert_eq!(game.arrows().len(), 1, "{pickup:?}");
        assert!(in_hand(&mut game, id).is_none(), "{pickup:?}");
    }
}

/// A player with a trident with `level` of Riptide in the rain of a plain.
fn in_the_rain(level: i32) -> (Game, i32) {
    let plains = blazerod_data::synced::WORLDGEN_BIOME
        .registry
        .entries
        .iter();
    let plains = plains.into_iter().position(|&n| n == "minecraft:plains");
    let plains = u16::try_from(plains.unwrap()).unwrap();
    let (mut game, id) = entered(GameType::Survival);
    advance_biome(&mut game, plains, &[]);
    game.take_out(id);
    let mut levels = Compound::new();
    levels.insert("minecraft:riptide", Tag::Int(level));
    let mut components = Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(levels));
    hold(&mut game, id, 0, "minecraft:trident", Some(components));
    game.set_weather(0, 100_000, true, false);
    run(&mut game, 100);
    (game, id)
}

/// Who climbs from one spin to the next is not floating (`isAutoSpinAttack`).
#[test]
fn riptide_launches_in_a_row_upward_are_not_flying() {
    let (mut game, id) = in_the_rain(3);
    let mut at = [0.5, FLOOR + 20.0, 0.5];
    game.players.get_mut(&id).unwrap().place(at);
    let step = |game: &mut Game, at: &mut [f64; 3]| {
        at[1] += 0.3;
        go(game, id, *at, false);
        run(game, 1);
        assert!(game.take_expelled().is_empty(), "{at:?}");
    };
    for launch in 0..6 {
        draw(&mut game, id);
        for _ in 0..12 {
            step(&mut game, &mut at);
        }
        let_go(&mut game, id);
        assert!(game.players[&id].spin.is_some(), "{launch}");
        for _ in 0..8 {
            step(&mut game, &mut at);
        }
    }
}

#[test]
fn the_hit_of_a_spin_wears_the_trident_and_not_what_is_then_in_hand() {
    let (mut game, id, other) = rider(1, true);
    draw(&mut game, id);
    run(&mut game, 30);
    let_go(&mut game, id);
    // A sword beside the trident, chosen during the spin.
    let slot = |game: &mut Game, at: usize| {
        let player = &mut game.players.get_mut(&id).unwrap().player;
        player.inventory_mut().slots[at].clone()
    };
    let trident = slot(&mut game, 0);
    hold(&mut game, id, 1, "minecraft:iron_sword", None);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[0] = trident;
    player.selected_slot = 1;
    let at = game.players[&id].player.position;
    game.players.get_mut(&other).unwrap().player.position = at;
    game.tick_riptide(id);
    assert!(health(&game, other) < 20.0);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    let wear = |slot: usize, player: &mut crate::player::Player| match &player.inventory_mut().slots
        [slot]
    {
        Slot::Stack(stack) => stack.durability().unwrap().0,
        _ => panic!("nothing in {slot}"),
    };
    assert_eq!((wear(0, player), wear(1, player)), (2, 0));
}

/// In mid air nothing lifts; the spin meets with its low box; another use leaves it be.
#[test]
fn a_spin_is_low_hops_from_the_ground_alone_and_outlasts_another_use() {
    let (mut game, id, other) = rider(1, true);
    draw(&mut game, id);
    run(&mut game, 10);
    game.players.get_mut(&id).unwrap().player.on_ground = false;
    let from = game.players[&id].player.position;
    let_go(&mut game, id);
    assert_eq!(game.players[&id].player.position[1], from[1]);
    run(&mut game, 1);

    // Above the box of a spin, within that of one who stands.
    let at = game.players[&id].player.position;
    game.players.get_mut(&other).unwrap().player.position = [at[0], at[1] + 1.0, at[2]];
    game.tick_riptide(id);
    assert!(game.players[&id].spin.is_some());
    assert_eq!(health(&game, other), 20.0);

    draw(&mut game, id);
    assert!(game.players[&id].using.is_some());
    run(&mut game, 2);
    let_go(&mut game, id);
    assert!(game.players[&id].using.is_none());
    assert_eq!(flags(&game, id) & 4, 4);
}

fn enchanted(levels: &[(&str, i32)]) -> Compound {
    let mut all = Compound::new();
    for &(name, level) in levels {
        all.insert(name, Tag::Int(level));
    }
    let mut components = Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(all));
    components
}

/// A cow hit by an arrow of a bow drawn to the full with `levels`: its health lost, its speed
/// away from the archer and its fire.
fn cow_shot(levels: &[(&str, i32)]) -> (f32, f64, i32) {
    cow_hit("minecraft:bow", levels)
}

fn cow_hit(weapon: &str, levels: &[(&str, i32)]) -> (f32, f64, i32) {
    let (mut game, id, cow) = cow("");
    hold(&mut game, id, 0, weapon, Some(enchanted(levels)));
    quiver(&mut game, id, "minecraft:arrow", Compound::new());
    let whole = game.mobs().get(cow).unwrap().health;
    // Not full drawn, so never critical; then set on an exact flight into the cow.
    shoot(&mut game, id, 18);
    place(&mut game, [0.5, FLOOR + 0.8, 3.0], [0.0, 0.0, 2.6]);
    for _ in 0..20 {
        run(&mut game, 1);
        let mob = game.mobs().get(cow).unwrap();
        if mob.health < whole {
            return (whole - mob.health, mob.velocity[2], mob.fire);
        }
    }
    panic!("never hit");
}

/// Power adds to the base of the arrow before the speed multiplies it: 8 for 6, not full drawn.
#[test]
fn power_makes_an_arrow_hurt_more_and_punch_throw_further() {
    let (plain, pushed, burns) = cow_shot(&[]);
    assert!(burns <= 0, "{burns}");
    let (stronger, _, _) = cow_shot(&[("minecraft:power", 1)]);
    assert_eq!((plain, stronger), (6.0, 8.0));
    let (_, punched, _) = cow_shot(&[("minecraft:punch", 2)]);
    assert!(punched - pushed > 0.6, "{punched} {pushed}");
}

/// The arrow of a bow with Flame burns, is seen and saved burning, and lights whom it hurts;
/// water puts it out.
#[test]
fn a_flaming_arrow_burns_lights_its_target_and_goes_out_in_water() {
    let flame: &[(&str, i32)] = &[("minecraft:flame", 1)];
    let (_, _, burns) = cow_shot(flame);
    assert!((90..=100).contains(&burns), "{burns}");

    let (mut game, id, other) = duel(GameType::Creative);
    hold(&mut game, id, 0, "minecraft:bow", Some(enchanted(flame)));
    quiver(&mut game, id, "minecraft:arrow", Compound::new());
    shoot(&mut game, id, 25);
    let arrow = game.arrows().iter().next().unwrap();
    assert_eq!(arrow.fire, 2000);
    assert_eq!(arrow.save().get("Fire"), Some(&Tag::Short(2000)));
    let burning = (0, EntityValue::Byte(1));
    assert!(super::data(arrow).contains(&burning));
    run(&mut game, 10);
    // Who cannot be hurt is not left burning.
    assert!(game.players[&other].player.fire_ticks <= 0);

    let (mut game, id, _) = duel(GameType::Creative);
    hold(&mut game, id, 0, "minecraft:bow", Some(enchanted(flame)));
    quiver(&mut game, id, "minecraft:arrow", Compound::new());
    shoot(&mut game, id, 25);
    let number = game.arrows().iter().next().unwrap().id;
    pour(&mut game, true);
    place(&mut game, [0.5, FLOOR + 0.2, 0.5], [0.0; 3]);
    run(&mut game, 2);
    let arrow = game.entities.store.get::<Arrow>(number).unwrap();
    assert_eq!(arrow.fire, 0);
}

/// The damage of a thrown trident goes through the same data as a blow with it.
#[test]
fn a_thrown_trident_counts_the_damage_enchantments_of_its_data() {
    let hit = |levels: &[(&str, i32)]| cow_hit("minecraft:trident", levels).0;
    assert_eq!(hit(&[]), 8.0);
    assert_eq!(hit(&[("minecraft:sharpness", 1)]), 9.0);
    // Neither is for a cow, and Power is for arrows alone.
    let nothing = [
        ("minecraft:impaling", 5),
        ("minecraft:smite", 2),
        ("minecraft:power", 5),
    ];
    assert_eq!(hit(&nothing), 8.0);
}

/// `onProjectileHit` of TNT, campfires and candles.
#[test]
fn a_flaming_arrow_lights_tnt_a_campfire_and_a_candle() {
    use crate::collision::BlockView;
    use blazerod_data::{Block, properties};
    for block in ["tnt", "campfire[lit=false]", "candle"] {
        let (mut game, id, _) = duel(GameType::Creative);
        let flame = enchanted(&[("minecraft:flame", 1)]);
        hold(&mut game, id, 0, "minecraft:bow", Some(flame));
        quiver(&mut game, id, "minecraft:arrow", Compound::new());
        game.run_console(&format!("setblock 0 {FLOOR} 3 {block}"), true);
        shoot(&mut game, id, 25);
        place(&mut game, [0.5, FLOOR + 0.2, 1.5], [0.0, 0.0, 2.5]);
        run(&mut game, 3);
        let left = game.chunks.block_state(0, FLOOR as i32, 3).expect("loaded");
        match block {
            "tnt" => assert_eq!(left.block(), Block::AIR),
            _ => assert_eq!(left.get(properties::LIT), Some(true), "{block}"),
        }
    }
}

/// `doKnockback` on a player and on who resists: 0.6 a point along the flight, less the
/// resistance, and 0.1 up.
#[test]
fn punch_pushes_a_player_and_less_who_resists() {
    let (mut game, _, other) = duel(GameType::Survival);
    for (resistance, wanted) in [(0.0, 1.2), (0.5, 0.6), (1.0, 0.0)] {
        game.run_console(
            &format!("attribute p2 minecraft:knockback_resistance base set {resistance:?}"),
            true,
        );
        game.players.get_mut(&other).unwrap().body.velocity = [0.0; 3];
        game.punch_back(other, [0.0, 0.3, 1.5], 2.0);
        let [x, y, z] = game.players[&other].body.velocity;
        assert!((z - wanted).abs() < 1.0e-6 && x == 0.0, "{resistance} {z}");
        assert_eq!(y > 0.0, wanted > 0.0, "{resistance}");
    }
}

/// What the client of a player hit is told last, in the tick of the hit, holds the push.
#[test]
fn punch_reaches_the_client_of_the_player_hit() {
    let pushed = |levels: &[(&str, i32)]| {
        let (mut game, id, other) = duel(GameType::Survival);
        hold(&mut game, id, 0, "minecraft:bow", Some(enchanted(levels)));
        quiver(&mut game, id, "minecraft:arrow", Compound::new());
        shoot(&mut game, id, 18);
        place(&mut game, [0.5, FLOOR + 1.0, 3.0], [0.0, 0.0, 2.6]);
        packets(&mut game, other);
        for _ in 0..5 {
            run(&mut game, 1);
            if health(&game, other) < 20.0 {
                let told = packets(&mut game, other);
                let mut motions = told.iter().filter_map(|packet| match packet {
                    Clientbound::SetEntityMotion(motion) if motion.entity_id.0 == other => {
                        Some(motion.movement.z)
                    }
                    _ => None,
                });
                return motions.next_back().expect("a motion");
            }
        }
        panic!("never hit");
    };
    let (plain, punched) = (pushed(&[]), pushed(&[("minecraft:punch", 2)]));
    assert!(punched - plain > 0.9, "{punched} {plain}");
}

/// The archer loads a crossbow of `levels` and shoots it.
fn crossbow_shot(game: &mut Game, id: i32, levels: &[(&str, i32)]) {
    hold(game, id, 0, "minecraft:crossbow", Some(enchanted(levels)));
    quiver(game, id, "minecraft:arrow", Compound::new());
    shoot(game, id, 30);
    draw(game, id);
}

/// `stepMoveAndHit`: it goes on through one body more than its level, and the one after stops
/// it unhurt.
#[test]
fn a_piercing_arrow_goes_through_and_stops_in_one_more() {
    for (level, struck, left) in [(1, 2, 0), (4, 3, 1)] {
        let (mut game, id, other) = duel(GameType::Creative);
        // Out of the way: a player who cannot be hurt turns an arrow back.
        game.players.get_mut(&other).unwrap().player.position = [8.5, FLOOR, 8.5];
        for z in [3.0, 4.2, 6.5] {
            game.run_console(&format!("summon cow 0.5 {FLOOR} {z:?} {{NoAI:1b}}"), true);
        }
        let cows: Vec<i32> = game.mobs().iter().map(|mob| mob.id).collect();
        assert_eq!(cows.len(), 3);
        crossbow_shot(&mut game, id, &[("minecraft:piercing", level)]);
        let arrow = game.arrows().iter().next().expect("shot");
        let told = (9, EntityValue::Byte(level as i8));
        assert!(super::data(arrow).contains(&told));
        assert_eq!(
            arrow.save().get("PierceLevel"),
            Some(&Tag::Byte(level as i8))
        );
        place(&mut game, [0.5, FLOOR + 0.8, 1.0], [0.0, 0.0, 3.0]);
        run(&mut game, 4);
        let hurt = cows.iter().filter(|&&cow| {
            let cow = game.mobs().get(cow);
            cow.is_none_or(|cow| cow.health < 10.0)
        });
        assert_eq!(
            (hurt.count(), game.arrows().len()),
            (struck, left),
            "{level}"
        );
    }
}

#[test]
fn a_shield_does_not_stop_a_piercing_arrow() {
    let (mut game, id, other) = duel(GameType::Survival);
    hold(&mut game, other, 0, "minecraft:shield", None);
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [180.0, 0.0],
    };
    game.input(other, input).unwrap();
    run(&mut game, 10);
    crossbow_shot(&mut game, id, &[("minecraft:piercing", 1)]);
    run(&mut game, 5);
    assert!(health(&game, other) < 20.0);
}

/// The level is read back with a saved arrow, and a block takes it away.
#[test]
fn a_piercing_arrow_keeps_its_level_in_its_file_until_it_strikes_a_block() {
    let (mut game, id, _) = duel(GameType::Creative);
    crossbow_shot(&mut game, id, &[("minecraft:piercing", 3)]);
    let arrow = game.arrows().iter().next().expect("shot");
    let loaded = Arrow::load(900_000, &arrow.save(), 7).expect("an arrow");
    assert_eq!(loaded.pierce, 3);
    let number = arrow.id;
    place(&mut game, [0.5, FLOOR + 0.5, 1.0], [0.0, -2.0, 0.0]);
    run(&mut game, 2);
    let arrow = game.entities.store.get::<Arrow>(number).unwrap();
    assert!(arrow.in_ground);
    assert_eq!(arrow.pierce, 0);
}

/// Past who it goes through, it ends the tick at the end of its way, and it is not counted as
/// stuck in them.
#[test]
fn a_piercing_arrow_goes_on_in_the_same_tick_and_stays_in_nobody() {
    let (mut game, id, other) = duel(GameType::Survival);
    crossbow_shot(&mut game, id, &[("minecraft:piercing", 1)]);
    place(&mut game, [0.5, FLOOR + 1.0, 4.0], [0.0, 0.0, 3.0]);
    run(&mut game, 1);
    assert!(health(&game, other) < 20.0);
    let arrow = game.arrows().iter().next().expect("flies on");
    assert!(
        (arrow.position[2] - 7.0).abs() < 1.0e-6,
        "{:?}",
        arrow.position
    );
    assert_eq!(game.players[&other].damage.arrows, 0);
}

/// What it has gone through it does not meet again, even if that comes in its way once more.
#[test]
fn a_piercing_arrow_does_not_meet_again_what_it_went_through() {
    let (mut game, id, other) = duel(GameType::Creative);
    game.players.get_mut(&other).unwrap().player.position = [8.5, FLOOR, 8.5];
    game.run_console(&format!("summon cow 0.5 {FLOOR} 3.0 {{NoAI:1b}}"), true);
    let cow = game.mobs().iter().next().unwrap().id;
    crossbow_shot(&mut game, id, &[("minecraft:piercing", 1)]);
    let number = game.arrows().iter().next().unwrap().id;
    place(&mut game, [0.5, FLOOR + 0.8, 2.0], [0.0, 0.0, 1.5]);
    run(&mut game, 1);
    game.entities.store.get_mut::<Mob>(cow).unwrap().position[2] = 4.5;
    run(&mut game, 1);
    let arrow = game.entities.store.get::<Arrow>(number).unwrap();
    assert_eq!(arrow.pierced, [cow]);
    assert!(arrow.velocity[2] > 0.0, "{:?}", arrow.velocity);
}

#[test]
fn a_tipped_arrow_of_healing_harms_the_undead() {
    let (mut game, _, _) = duel(GameType::Survival);
    game.run_console(&format!("summon zombie 8.5 {FLOOR} 8.5 {{NoAI:1b}}"), true);
    // By night, or the sun burns it.
    game.run_console("time set midnight", true);
    advance(&mut game, &[]);
    let zombie = game.mobs().iter().next().unwrap().id;
    let health = |game: &Game| game.entities.store.get::<Mob>(zombie).unwrap().health;
    for (potion, expected) in [("healing", 4.0), ("harming", 14.0)] {
        let mob = game.entities.store.get_mut::<Mob>(zombie).unwrap();
        mob.set_health(10.0);
        let line = format!(
            "summon arrow 8.5 {} 8.5 {{Motion:[0.0d,-1.0d,0.0d],damage:0.0d,item:{{id:\"minecraft:tipped_arrow\",count:1,components:{{\"minecraft:potion_contents\":\"minecraft:{potion}\"}}}}}}",
            FLOOR + 2.5
        );
        game.run_console(&line, true);
        run(&mut game, 3);
        assert_eq!(health(&game), expected, "{potion}");
        run(&mut game, 30);
    }
}

#[test]
fn nothing_is_walked_for_targets_while_nothing_is_in_flight() {
    let (mut game, _) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    for _ in 0..10_000 {
        game.last_entity_id += 1;
        let item = ItemEntity::new(
            game.last_entity_id,
            u128::from(game.last_entity_id.unsigned_abs()),
            [0.5, 100.0, 0.5],
            [0.0; 3],
            Stack::plain(Item::STONE, 1),
        );
        game.add_entity(item);
    }
    assert_eq!(game.targets().walked, 0);
    for _ in 0..100 {
        game.last_entity_id += 1;
        let arrow = Arrow::new(
            game.last_entity_id,
            u128::from(game.last_entity_id.unsigned_abs()),
            [0.5, 100.0, 0.5],
            Stack::plain(Item::ARROW, 1),
        );
        game.add_entity(arrow);
    }
    assert_eq!(game.targets().walked, 10_100);
}
