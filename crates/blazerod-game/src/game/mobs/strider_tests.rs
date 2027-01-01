//! A strider in the game: what its viewers are told, the rain, and where one appears.

use blazerod_nbt::Tag;
use blazerod_protocol::play::entity::EntityValue;
use blazerod_worldgen::random::LegacyRandom;

use super::tests::{only, ready, run};
use crate::game::weather::tests::land;
use crate::game::{EntityJob, Game, Input};
use crate::mob::{Mob, STRIDER, Species};

#[test]
fn a_strider_out_of_the_warm_is_told_as_shivering() {
    let (mut game, _) = ready();
    run(&mut game, "summon strider 2.5 -60 2.5 {}");
    game.tick();
    let told = super::data(only(&game));
    assert!(told.contains(&(19, EntityValue::Boolean(true))), "{told:?}");
}

/// The test world is too hot for rain: this one is in the plains.
#[test]
fn the_rain_hurts_a_strider() {
    let (mut game, player) = land("minecraft:plains", false);
    game.input(player, Input::Loaded).unwrap();
    run(&mut game, "weather rain");
    for _ in 0..40 {
        game.tick();
    }
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("summon strider {x} {y} {} {{}}", z + 4.0),
    );
    for _ in 0..30 {
        game.tick();
    }
    let mob = only(&game);
    assert!(mob.health < mob.max_health(), "{}", mob.health);
}

#[test]
fn a_strider_appears_in_lava_with_air_on_it() {
    let (mut game, _) = ready();
    let species: &Species = &STRIDER;
    run(&mut game, "fill 2 -60 2 2 -59 2 lava");
    assert!(game.on_ground(species, [2, -60, 2]));
    // Not on the floor beside it, nor in lava under a stone.
    assert!(!game.on_ground(species, [5, -60, 5]));
    run(&mut game, "setblock 2 -58 2 stone");
    assert!(!game.on_ground(species, [2, -60, 2]));
}

fn named<'a>(game: &'a Game, name: &str) -> Vec<&'a Mob> {
    let mobs = game.mobs().iter();
    mobs.filter(|mob| mob.species.kind.name() == name).collect()
}

const PIGLIN: &str = "minecraft:zombified_piglin";
const STRIDERS: &str = "minecraft:strider";

#[test]
fn a_strider_carries_who_it_is_summoned_with() {
    let (mut game, _) = ready();
    run(
        &mut game,
        r#"summon strider 2.5 -60 2.5 {Passengers:[{id:"minecraft:zombified_piglin"}]}"#,
    );
    for _ in 0..5 {
        game.tick();
    }
    let [strider] = named(&game, STRIDERS)[..] else {
        panic!("one strider");
    };
    let [rider] = named(&game, PIGLIN)[..] else {
        panic!("one rider");
    };
    assert_eq!(strider.riders, [rider.id]);
    assert_eq!(rider.vehicle, Some(strider.id));
    let over = rider.position[1] - strider.position[1];
    assert!((over - 1.0).abs() < 0.1, "{over}");
    // The rider is written within it, not beside it.
    game.release_entities();
    let jobs = game.take_entity_jobs().into_iter();
    let written: Vec<_> = jobs
        .flat_map(|job| match job {
            EntityJob::Write { entities, .. } => entities,
            EntityJob::Read { .. } => Vec::new(),
        })
        .collect();
    let [entry] = &written[..] else {
        panic!("{written:?}");
    };
    assert!(matches!(entry.get("Passengers"), Some(Tag::List(list)) if list.len() == 1));
    let (mut game, _) = ready();
    run(
        &mut game,
        r#"summon strider 2.5 -60 2.5 {Passengers:[{id:"minecraft:zombified_piglin"}]}"#,
    );
    let [rider] = named(&game, PIGLIN)[..] else {
        panic!("one rider");
    };
    assert!(rider.vehicle.is_some());
    run(&mut game, "kill @e[type=strider]");
    for _ in 0..30 {
        game.tick();
    }
    let [rider] = named(&game, PIGLIN)[..] else {
        panic!("the rider stays");
    };
    assert_eq!(rider.vehicle, None);
}

#[test]
fn a_young_strider_on_a_warm_one_is_warm() {
    let (mut game, _) = ready();
    run(&mut game, "fill 0 -61 0 5 -61 5 lava");
    run(
        &mut game,
        r#"summon strider 2.5 -60 2.5 {NoAI:1b,Passengers:[{id:"minecraft:strider",Age:-24000}]}"#,
    );
    for _ in 0..5 {
        game.tick();
    }
    let young = game.mobs().iter().find(|mob| mob.baby()).unwrap();
    assert!(!young.strider.cold);
}

/// The striders which `count` calls of `finalizeSpawn` make.
fn drawn(game: &mut Game, count: u32) -> Vec<Mob> {
    // The same draws at every run.
    game.entities.random = LegacyRandom::new(7);
    let made = (0..count).map(|_| game.new_mob(&STRIDER, [2.5, -60.0, 2.5]));
    made.collect()
}

#[test]
fn some_new_striders_carry_a_piglin_with_the_stick_and_some_a_young_one() {
    let (mut game, _) = ready();
    game.game_rules.values.spawn_monsters = true;
    let made = drawn(&mut game, 900);
    assert!(made.iter().all(|mob| !mob.baby()));
    let riders = |name: &str| {
        let carry = made.iter().filter(|mob| {
            mob.jockey
                .as_ref()
                .is_some_and(|one| one.species.kind.name() == name)
        });
        carry.collect::<Vec<_>>()
    };
    let (piglins, young) = (riders(PIGLIN), riders(STRIDERS));
    // One in thirty, and one in ten of the others.
    assert!((15..50).contains(&piglins.len()), "{}", piglins.len());
    assert!((60..120).contains(&young.len()), "{}", young.len());
    let held = |mob: &Mob, slot: &str| match mob.tag("equipment") {
        Some(Tag::Compound(equipment)) => equipment.get(slot).is_some(),
        _ => false,
    };
    for mob in &piglins {
        assert!(held(mob, "saddle") && mob.tag("drop_chances").is_some());
        let rider = mob.jockey.as_ref().unwrap();
        let Some(Tag::Compound(equipment)) = rider.tag("equipment") else {
            panic!("no equipment");
        };
        let Some(Tag::Compound(hand)) = equipment.get("mainhand") else {
            panic!("{equipment:?}");
        };
        let Some(Tag::String(item)) = hand.get("id") else {
            panic!("{hand:?}");
        };
        assert_eq!(item.to_string_lossy(), "minecraft:warped_fungus_on_a_stick");
    }
    for mob in &young {
        let rider = mob.jockey.as_ref().unwrap();
        assert!(rider.baby() && rider.jockey.is_none() && !held(mob, "saddle"));
    }
    // Both are in the world once the first is.
    let mut made = made;
    let at = made.iter().position(|mob| mob.jockey.is_some()).unwrap();
    let carrier = made.swap_remove(at);
    let id = carrier.id;
    let (mut other, _) = ready();
    other.last_entity_id = carrier.jockey.as_ref().unwrap().id;
    other.add_entity(carrier);
    assert_eq!(other.mobs().iter().count(), 2);
    assert_eq!(other.mobs().get(id).unwrap().riders.len(), 1);
}

#[test]
fn no_piglin_rides_where_no_monster_appears() {
    let (mut game, _) = ready();
    game.game_rules.values.spawn_monsters = false;
    let made = drawn(&mut game, 600);
    assert!(made.iter().all(|mob| {
        let rider = mob.jockey.as_ref();
        rider.is_none_or(|one| one.species.kind.name() == STRIDERS)
    }));
}

#[test]
fn a_strider_of_a_pack_is_not_young_by_itself() {
    let (mut game, _) = ready();
    game.entities.random = LegacyRandom::new(7);
    for _ in 0..300 {
        let mut pack = crate::mob::Pack::default();
        let mob = game.new_mob_of_pack(&STRIDER, [2.5, -60.0, 2.5], 3, &mut pack);
        assert!(!mob.baby());
    }
}

/// How far over its vehicle the rider of the summoned `line` sits.
fn over(line: &str) -> f64 {
    let (mut game, _) = ready();
    run(&mut game, line);
    game.tick();
    let rider = game.mobs().iter().find(|mob| mob.vehicle.is_some());
    let rider = rider.expect("a rider");
    let vehicle = game.mobs().get(rider.vehicle.unwrap()).unwrap();
    rider.position[1] - vehicle.position[1]
}

#[test]
fn a_young_strider_and_a_young_zombie_have_seats_of_their_own() {
    let on_young = over(
        r#"summon strider 2.5 -60 2.5 {Age:-24000,NoAI:1b,Passengers:[{id:"minecraft:villager"}]}"#,
    );
    assert!((on_young - 0.656_25).abs() < 1.0e-6, "{on_young}");
    let zombie = over(
        r#"summon strider 2.5 -60 2.5 {NoAI:1b,Passengers:[{id:"minecraft:zombie",IsBaby:1b}]}"#,
    );
    let top = f64::from(1.7_f32);
    assert!((zombie - (top - 0.1875)).abs() < 1.0e-6, "{zombie}");
}

#[test]
fn a_rider_goes_where_the_strider_goes_and_is_cold_with_it() {
    let (mut game, _) = ready();
    run(
        &mut game,
        r#"summon strider 2.5 -60 2.5 {Passengers:[{id:"minecraft:strider",Age:-24000}]}"#,
    );
    run(
        &mut game,
        "tp @e[type=strider,limit=1,sort=arbitrary] 8.5 -60 8.5",
    );
    for _ in 0..3 {
        game.tick();
    }
    let young = game.mobs().iter().find(|mob| mob.baby()).unwrap();
    let carrier = game.mobs().get(young.vehicle.unwrap()).unwrap();
    assert!((young.position[0] - carrier.position[0]).abs() < 0.5);
    assert!(carrier.position[0] > 7.0, "{:?}", carrier.position);
    // On stone both shiver: a cold one warms nobody.
    assert!(carrier.strider.cold && young.strider.cold);
}
