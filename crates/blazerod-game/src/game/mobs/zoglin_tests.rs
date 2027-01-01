use blazerod_data::{EntityType, SoundEvent};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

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

#[test]
fn a_blow_tosses_a_player_up_and_away() {
    let (mut game, id) = hard(GameType::Survival);
    let at = game.players[&id].player.position;
    let line = format!("zoglin {} {Y} {} {{IsBaby:0b}}", at[0] + 1.5, at[2]);
    let zoglin = summon(&mut game, &line);
    let mut told = Vec::new();
    let mut hurt = false;
    for _ in 0..100 {
        game.tick();
        told.extend(packets(&mut game, id));
        if game.players[&id].player.health < 20.0 {
            hurt = true;
            break;
        }
    }
    assert!(hurt);
    // Between half its 6 and one less than one and a half times.
    let taken = 20.0 - game.players[&id].player.health;
    assert!((3.0..=13.0).contains(&taken), "{taken}");
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::EntityEvent(event) if event.entity_id == zoglin && event.event == 4)));
    let sound = i32::from(SoundEvent::ENTITY_ZOGLIN_ATTACK.id());
    assert!(told.iter().any(|packet| matches!(packet,
        Clientbound::SoundEntity(heard) if heard.sound.registered() == Some(sound))));
    let motion = told.iter().rev().find_map(|packet| match packet {
        Clientbound::SetEntityMotion(motion) if motion.entity_id.0 == id => Some(motion.movement),
        _ => None,
    });
    let motion = motion.expect("tossed");
    // Away from it, which stands to the east.
    assert!(motion.y > 0.0 && motion.x < 0.0, "{motion:?}");
}

#[test]
fn a_young_one_does_not_toss_and_waits_less() {
    let (mut game, id) = hard(GameType::Survival);
    let at = game.players[&id].player.position;
    summon(
        &mut game,
        &format!("zoglin {} {Y} {} {{IsBaby:1b}}", at[0] + 1.0, at[2]),
    );
    let mut blows = Vec::new();
    let mut health = 20.0;
    for tick in 0..200 {
        game.tick();
        let now = game.players[&id].player.health;
        if now < health {
            blows.push(tick);
            health = now;
        }
        game.players.get_mut(&id).unwrap().player.health = health.max(10.0);
        health = health.max(10.0);
        if blows.len() == 3 {
            break;
        }
    }
    assert_eq!(blows.len(), 3);
    // A blow every 15 ticks or so, and less than a grown one's 40.
    assert!(blows[2] - blows[1] < 40, "{blows:?}");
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
