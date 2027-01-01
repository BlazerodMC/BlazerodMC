//! The endermite: its two minutes, the pearls which leave it, and the endermen which go for it.

use blazerod_data::EntityType;
use blazerod_nbt::Tag;
use blazerod_worldgen::random::LegacyRandom;

use super::enderman_tests::{mob, ready, run, summon};
use super::*;

fn endermites(game: &Game) -> Vec<i32> {
    let all = game.mobs().iter();
    all.filter(|one| one.species.kind == EntityType::ENDERMITE)
        .map(|one| one.id)
        .collect()
}

fn mite(game: &mut Game, [x, y, z]: [f64; 3], data: &str) -> i32 {
    run(
        game,
        format!("summon endermite {x} {y} {z} {data}").trim_end(),
    );
    *endermites(game).last().unwrap()
}

#[test]
fn it_is_gone_after_two_minutes_unless_something_keeps_it() {
    for (data, stays) in [
        ("{Lifetime:2390}", false),
        ("{Lifetime:2390,PersistenceRequired:1b}", true),
    ] {
        let (mut game, _, [x, y, z]) = ready();
        let one = mite(&mut game, [x, y, z + 3.0], data);
        for _ in 0..9 {
            game.tick();
        }
        assert!(game.mobs().get(one).is_some(), "{data}");
        for _ in 0..2 {
            game.tick();
        }
        assert_eq!(game.mobs().get(one).is_some(), stays, "{data}");
    }
    let (mut game, _, [x, y, z]) = ready();
    let one = mite(&mut game, [x, y, z + 3.0], "");
    for _ in 0..5 {
        game.tick();
    }
    let saved = mob(&game, one).save();
    assert_eq!(saved.get("Lifetime").and_then(Tag::as_int), Some(5));
    assert_eq!(Mob::load(one, &saved, 1).unwrap().lifetime, 5);
}

#[test]
fn a_pearl_leaves_one_now_and_then_where_the_thrower_stood() {
    for (command, some) in [
        ("gamerule spawn_monsters true", true),
        ("gamerule spawn_monsters false", false),
        ("difficulty peaceful", false),
    ] {
        let (mut game, player, [x, y, z]) = ready();
        run(&mut game, command);
        let uuid = game.players[&player].uuid;
        for _ in 0..200 {
            let playing = game.players.get_mut(&player).unwrap();
            playing.player.health = 20.0;
            playing.player.position = [x, y, z];
            game.bring_thrower(Some(uuid), [x + 5.0, y, z], false);
        }
        let made = endermites(&game);
        // One time in twenty of two hundred.
        assert_eq!(!made.is_empty(), some, "{command}: {}", made.len());
        assert!(made.len() < 30, "{command}: {}", made.len());
        for one in made {
            assert_eq!(mob(&game, one).position, [x, y, z], "{command}");
        }
    }
}

#[test]
fn an_enderman_goes_for_one_it_sees_high_or_low() {
    for (up, south, wall, hunted) in [
        (0.0, 5.0, false, true),
        (9.0, 5.0, false, true),
        (70.0, 5.0, false, false),
        (0.0, 5.0, true, false),
    ] {
        let (mut game, _, at) = ready();
        run(&mut game, "gamemode creative @a");
        let one = summon(&mut game, at, 8.0);
        let [x, y, z] = mob(&game, one).position;
        let prey = mite(&mut game, [x, y + up, z + south], "{NoAI:1b}");
        if wall {
            let [bx, by, bz] = [x, y, z].map(|c| c.floor() as i32);
            run(
                &mut game,
                &format!(
                    "fill {} {by} {} {} {} {} stone",
                    bx - 8,
                    bz + 3,
                    bx + 8,
                    by + 6,
                    bz + 3
                ),
            );
        }
        let went = (0..100).any(|_| {
            game.entities.store.get_mut::<Mob>(one).unwrap().position = [x, y, z];
            game.tick();
            mob(&game, one).hunt.target == Some(prey)
        });
        assert_eq!(went, hunted, "{up} {south} {wall}");
    }
}

#[test]
fn it_kills_the_one_it_went_for_and_is_worth_three() {
    let (mut game, _, at) = ready();
    run(&mut game, "gamemode creative @a");
    let one = summon(&mut game, at, 8.0);
    let [x, y, z] = mob(&game, one).position;
    let prey = mite(&mut game, [x, y, z + 5.0], "{NoAI:1b}");
    let dead = (0..600).any(|_| {
        game.tick();
        game.mobs().get(prey).is_none_or(Mob::dead)
    });
    assert!(dead, "{:?}", mob(&game, one).position);
    let (mut game, player, at) = ready();
    let prey = mite(&mut game, [at[0], at[1], at[2] + 5.0], "{NoAI:1b}");
    let generic = blazerod_data::synced::DAMAGE_TYPE
        .registry
        .id("minecraft:player_attack")
        .unwrap();
    assert!(game.hurt_mob(prey, generic, 100.0, Some(player)));
    let worth: i32 = game.orbs().iter().map(|orb| orb.value).sum();
    assert_eq!(worth, 3);
}

#[test]
fn a_pearl_which_fetches_its_thrower_leaves_one_in_its_own_dimension() {
    let (mut game, player, [x, y, z]) = ready();
    run(&mut game, "gamerule spawn_monsters true");
    assert!(game.open_dimension("minecraft:the_nether"));
    let uuid = game.players[&player].uuid;
    // The pearl lands in the other dimension, its thrower in this one.
    game.in_dimension("minecraft:the_nether", |level| {
        level.entities.random = LegacyRandom::new(7);
    });
    let mut made = 0;
    for _ in 0..200 {
        game.in_dimension("minecraft:the_nether", |level| {
            level.bring_thrower(Some(uuid), [x, y, z], false);
        });
        game.travels.clear();
    }
    assert!(endermites(&game).is_empty());
    game.in_dimension("minecraft:the_nether", |level| {
        made = endermites(level).len();
        for one in endermites(level) {
            assert_eq!(mob(level, one).position, [x, y, z]);
        }
    });
    assert!((1..30).contains(&made), "{made}");
}
