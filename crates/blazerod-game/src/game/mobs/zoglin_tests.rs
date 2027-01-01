use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{EntityType, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::game::Game;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::mob::{Mob, ZOGLIN};

const Y: f64 = FLOOR;

fn hard(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    game.game_rules.values.spawn_mobs = false;
    game.run_console("difficulty hard", true);
    packets(&mut game, id);
    (game, id)
}

fn summon(game: &mut Game, line: &str) -> i32 {
    let before: Vec<i32> = game.mobs().iter().map(|mob| mob.id).collect();
    game.run_console(&format!("summon {line}"), true);
    let mut made = game.mobs().iter().map(|mob| mob.id);
    made.find(|id| !before.contains(id)).expect("summoned")
}

fn mob(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).expect("there")
}

#[test]
fn it_is_big_and_a_young_one_small_and_weak() {
    let (mut game, _) = hard(GameType::Creative);
    // A tag keeps `finalizeSpawn`, which draws a young one, away.
    let grown = summon(&mut game, &format!("zoglin 5.5 {Y} 0.5 {{IsBaby:0b}}"));
    let young = summon(&mut game, &format!("zoglin 8.5 {Y} 0.5 {{IsBaby:1b}}"));
    let (grown, young) = (mob(&game, grown), mob(&game, young));
    assert_eq!(grown.species.kind, EntityType::ZOGLIN);
    assert_eq!(grown.max_health(), 40.0);
    assert_eq!(grown.attack_damage(), 6.0);
    assert!(young.baby());
    assert_eq!(young.attack_damage(), 0.5);
    assert_eq!(grown.knockback_resistance(), f64::from(0.6_f32));
    assert!(grown.species.fire_immune());
    assert!(std::ptr::eq(grown.species, &ZOGLIN));
}

#[test]
fn it_goes_for_creatures_but_not_for_its_kind_or_creepers() {
    for (other, hunted) in [("cow", true), ("creeper", false), ("zoglin", false)] {
        let (mut game, _) = hard(GameType::Creative);
        let zoglin = summon(&mut game, &format!("zoglin 5.5 {Y} 0.5 {{IsBaby:0b}}"));
        let line = format!("{other} 8.5 {Y} 0.5 {{NoAI:1b,IsBaby:0b}}");
        let other_id = summon(&mut game, &line);
        let mut wanted = false;
        for _ in 0..200 {
            game.tick();
            wanted |= mob(&game, zoglin).hunt.target == Some(other_id);
        }
        assert_eq!(wanted, hunted, "{other}");
    }
}

/// The motions the player `id` is told of in the tick at which a zoglin beside them strikes.
fn struck(tags: &str) -> (Vec<[f64; 3]>, Vec<Clientbound<'static>>, f32) {
    let (mut game, id) = hard(GameType::Survival);
    game.entities.random = LegacyRandom::new(7);
    let at = game.players[&id].player.position;
    let line = format!("zoglin {} {Y} {} {tags}", at[0] + 1.5, at[2]);
    summon(&mut game, &line);
    for _ in 0..100 {
        game.tick();
        let told = packets(&mut game, id);
        let health = game.players[&id].player.health;
        if health < 20.0 {
            let motions = told.iter().filter_map(|packet| match packet {
                Clientbound::SetEntityMotion(motion) if motion.entity_id.0 == id => {
                    let v = motion.movement;
                    Some([v.x, v.y, v.z])
                }
                _ => None,
            });
            let motions: Vec<_> = motions.collect();
            return (motions, told, 20.0 - health);
        }
    }
    panic!("no blow");
}

#[test]
fn a_blow_tosses_a_player_up_in_one_motion_with_the_knockback() {
    let (motions, told, taken) = struck("{IsBaby:0b}");
    assert!(taken >= 3.0, "{taken}");
    // One motion, which a second at the end of the tick does not undo.
    assert_eq!(motions.len(), 1, "{motions:?}");
    // The knockback of a blow lifts by 0.4: the rest is the toss.
    assert!(motions[0][1] > 0.41, "{motions:?}");
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::EntityEvent(event) if event.event == 4)));
    let sound = i32::from(SoundEvent::ENTITY_ZOGLIN_ATTACK.id());
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::SoundEntity(heard) if heard.sound.registered() == Some(sound))));

    let (motions, _, _) = struck("{IsBaby:1b}");
    assert_eq!(motions.len(), 1, "{motions:?}");
    assert!(motions[0][1] <= 0.41, "{motions:?}");
}

#[test]
fn the_toss_goes_away_from_it_turned_by_the_angle_drawn() {
    let (mut game, _) = hard(GameType::Creative);
    let zoglin = summon(
        &mut game,
        &format!("zoglin 5.5 {Y} 0.5 {{IsBaby:0b,NoAI:1b}}"),
    );
    let line = format!("cow 7.5 {Y} 0.5 {{NoAI:1b,IsBaby:0b}}");
    let cow = summon(&mut game, &line);
    game.entities.random = LegacyRandom::new(3);
    let mut drawn = LegacyRandom::new(3);
    let angle = f64::from(drawn.next_int_bounded(21) - 10);
    let scale = f64::from(drawn.next_float() * 0.5 + 0.2);
    let up = f64::from(drawn.next_float()) * 0.5;
    game.throw_target(zoglin, cow, [0.0; 3]);
    let velocity = mob(&game, cow).velocity;
    // East of it: along x before it is turned.
    let expected = [angle.cos() * scale, up, -angle.sin() * scale];
    for (got, want) in velocity.iter().zip(expected) {
        assert!((got - want).abs() < 1.0e-9, "{velocity:?} {expected:?}");
    }
}

/// The ticks between the blows of a zoglin on a player who stays.
fn waits(kind: &str, tags: &str) -> Vec<usize> {
    let (mut game, id) = hard(GameType::Survival);
    let at = game.players[&id].player.position;
    let line = format!("{kind} {} {Y} {} {tags}", at[0] + 1.0, at[2]);
    let zoglin = summon(&mut game, &line);
    let mut blows = Vec::new();
    for tick in 0..400 {
        game.tick();
        let player = &mut game.players.get_mut(&id).unwrap().player;
        if player.health < 20.0 {
            blows.push(tick);
            player.health = 20.0;
            // It is held beside them.
            let mob = game.entities.store.get_mut::<Mob>(zoglin).unwrap();
            mob.position = [at[0] + 1.0, Y, at[2]];
        }
        if blows.len() == 4 {
            break;
        }
    }
    blows.windows(2).map(|pair| pair[1] - pair[0]).collect()
}

#[test]
fn a_grown_one_waits_40_ticks_between_blows_and_a_young_one_15() {
    let grown = waits("zoglin", "{IsBaby:0b}");
    assert_eq!(grown.len(), 3);
    assert!(grown.iter().all(|&wait| wait >= 40), "{grown:?}");
    // A player hurt is not hurt again for 10 ticks, less than its 15.
    let young = waits("zoglin", "{IsBaby:1b}");
    assert_eq!(young.len(), 3);
    assert!(
        young.iter().all(|&wait| (15..40).contains(&wait)),
        "{young:?}"
    );
    // A zombie rests as before: a goal of 20 ticks.
    let zombie = waits("zombie", "{IsBaby:0b}");
    assert_eq!(zombie.len(), 3);
    assert!(
        zombie.iter().all(|&wait| (20..40).contains(&wait)),
        "{zombie:?}"
    );
}

#[test]
fn a_young_one_has_no_zombie_s_speed_and_gives_no_more_experience() {
    let (mut game, id) = hard(GameType::Creative);
    let young = summon(
        &mut game,
        &format!("zoglin 5.5 {Y} 0.5 {{IsBaby:1b,NoAI:1b}}"),
    );
    assert!(mob(&game, young).young_boost().is_none());
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack");
    game.hurt_mob(young, kind.expect("a kind"), 1000.0, Some(id));
    let given: i32 = game.orbs().iter().map(|orb| orb.value * orb.count).sum();
    assert_eq!(given, 5);
    let pigman = format!("zombified_piglin 9.5 {Y} 0.5 {{IsBaby:1b,NoAI:1b}}");
    let pigman = summon(&mut game, &pigman);
    assert!(mob(&game, pigman).young_boost().is_some());
}

#[test]
fn one_in_five_of_those_made_is_young() {
    let (mut game, _) = hard(GameType::Creative);
    game.entities.random = LegacyRandom::new(11);
    let mut young = 0;
    for _ in 0..100 {
        let id = summon(&mut game, &format!("zoglin 5.5 {Y} 0.5"));
        young += u32::from(mob(&game, id).baby());
        game.run_console("kill @e[type=zoglin]", true);
        for _ in 0..21 {
            game.tick();
        }
    }
    assert!((8..=36).contains(&young), "{young}");
}

#[test]
fn it_takes_the_nearest_whether_player_or_creature() {
    for (cow, first) in [(1.5, true), (9.0, false)] {
        let (mut game, id) = hard(GameType::Survival);
        let at = game.players[&id].player.position;
        let line = format!("zoglin {} {Y} {} {{IsBaby:0b}}", at[0] + 6.0, at[2]);
        let zoglin = summon(&mut game, &line);
        // East of the zoglin by `cow - 6`, or beyond.
        let line = format!(
            "cow {} {Y} {} {{NoAI:1b,IsBaby:0b}}",
            at[0] + 6.0 + cow,
            at[2]
        );
        let cow_id = summon(&mut game, &line);
        let mut wanted = None;
        for _ in 0..200 {
            game.tick();
            wanted = mob(&game, zoglin).hunt.target;
            if wanted.is_some() {
                break;
            }
        }
        assert_eq!(wanted, Some(if first { cow_id } else { id }), "{cow}");
    }
}
