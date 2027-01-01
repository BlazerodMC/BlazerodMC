//! The enderman: who rouses it, where it teleports to, and what it will not stand.

use blazerod_data::Item;
use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::game::Input;
use crate::game::tests::{advance, game, join};
use crate::game::weather::tests::land;
use crate::inventory::{Slot, Stack};

fn run(game: &mut Game, line: &str) {
    game.run_console(line, true);
}

/// A survival player at night on the flat world.
fn ready() -> (Game, i32, [f64; 3]) {
    let mut game = game();
    // Every draw of a test comes from one seed.
    game.entities.random = LegacyRandom::new(7);
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    run(&mut game, "gamemode survival @a");
    run(&mut game, "time set midnight");
    let at = game.players[&player].player.position;
    (game, player, at)
}

fn summon(game: &mut Game, [x, y, z]: [f64; 3], south: f64) -> i32 {
    run(game, &format!("summon enderman {x} {y} {}", z + south));
    game.mobs().iter().last().unwrap().id
}

fn mob(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).unwrap()
}

/// Turns the player towards the eyes of the creature, so many degrees off.
fn look(game: &mut Game, player: i32, id: i32, [off_yaw, off_pitch]: [f32; 2]) {
    let one = mob(game, id);
    let theirs = one.position[1] + one.eye_height();
    let to = one.position;
    let playing = &game.players[&player];
    let from = playing.player.position;
    let eyes = from[1] + f64::from(playing.size().eye);
    let [dx, dy, dz] = [to[0] - from[0], theirs - eyes, to[2] - from[2]];
    let yaw = (-dx).atan2(dz).to_degrees() as f32;
    let pitch = -dy.atan2(dx.hypot(dz)).to_degrees() as f32;
    let player = &mut game.players.get_mut(&player).unwrap().player;
    (player.yaw, player.pitch) = (yaw + off_yaw, pitch + off_pitch);
}

/// Ticks with the creature held where it is and looked at so, until it turns on the player.
fn stare(game: &mut Game, player: i32, id: i32, off: [f32; 2]) -> Option<u32> {
    let at = mob(game, id).position;
    (0..40).find(|_| {
        game.entities.store.get_mut::<Mob>(id).unwrap().position = at;
        look(game, player, id, off);
        game.players.get_mut(&player).unwrap().player.health = 20.0;
        game.tick();
        mob(game, id).hunt.target == Some(player)
    })
}

fn kind(name: &str) -> u16 {
    DAMAGE_TYPE.registry.id(name).unwrap()
}

fn packets(game: &mut Game, player: i32) -> Vec<String> {
    let out = game.take_out(player).into_iter();
    out.filter_map(|out| match out {
        crate::game::Out::Packet(body) => Some(format!("{:?}", Packet::decode(&body).unwrap())),
        _ => None,
    })
    .collect()
}

#[test]
fn one_who_looks_at_its_eyes_is_turned_on_after_a_moment() {
    let (mut game, player, at) = ready();
    let one = summon(&mut game, at, 8.0);
    assert_eq!(mob(&game, one).body.step, 1.0);
    let ticks = stare(&mut game, player, one, [0.0, 0.0]);
    assert!(
        ticks.is_some_and(|ticks| (4..=12).contains(&ticks)),
        "{ticks:?}"
    );
    assert!(mob(&game, one).enderman.stared_at);
    assert!(
        mob(&game, one)
            .anger_boost()
            .is_some_and(|boost| boost.2 > 0.1)
    );
    // Within the cone on every side: 4.5 degrees at eight blocks.
    for off in [[3.0, 0.0], [-3.0, 0.0], [0.0, 3.0], [0.0, -3.0]] {
        let (mut game, player, at) = ready();
        let one = summon(&mut game, at, 8.0);
        assert!(stare(&mut game, player, one, off).is_some(), "{off:?}");
    }
}

#[test]
fn a_look_beside_it_disguised_or_through_a_wall_rouses_nothing() {
    for off in [
        [7.0, 0.0],
        [-7.0, 0.0],
        [0.0, 7.0],
        [0.0, -7.0],
        [180.0, 0.0],
    ] {
        let (mut game, player, at) = ready();
        let one = summon(&mut game, at, 8.0);
        assert!(stare(&mut game, player, one, off).is_none(), "{off:?}");
        assert!(!mob(&game, one).enderman.stared_at);
    }
    let (mut game, player, at) = ready();
    let one = summon(&mut game, at, 8.0);
    let slots = &mut game.players.get_mut(&player).unwrap().player;
    slots.inventory_mut().slots[39] = Slot::Stack(Stack::plain(Item::CARVED_PUMPKIN, 1));
    assert!(stare(&mut game, player, one, [0.0, 0.0]).is_none());
    let (mut game, player, at) = ready();
    let one = summon(&mut game, at, 8.0);
    run(&mut game, "gamemode creative @a");
    assert!(stare(&mut game, player, one, [0.0, 0.0]).is_none());
    let (mut game, player, at) = ready();
    let one = summon(&mut game, at, 8.0);
    let [x, y, z] = at.map(|c| c.floor() as i32);
    run(
        &mut game,
        &format!(
            "fill {} {y} {} {} {} {} stone",
            x - 3,
            z + 4,
            x + 3,
            y + 4,
            z + 4
        ),
    );
    assert!(stare(&mut game, player, one, [0.0, 0.0]).is_none());
}

#[test]
fn watched_it_stands_and_leaves_one_too_close_but_comes_to_one_far_off() {
    let (mut game, player, at) = ready();
    let one = summon(&mut game, at, 8.0);
    stare(&mut game, player, one, [0.0, 0.0]).unwrap();
    // Looked at from between four and sixteen blocks: it does not walk.
    let before = mob(&game, one).position;
    for _ in 0..30 {
        look(&mut game, player, one, [0.0, 0.0]);
        game.tick();
    }
    assert_eq!(mob(&game, one).position, before);
    // From under four, it leaves at once.
    game.entities.store.get_mut::<Mob>(one).unwrap().position = [at[0], at[1], at[2] + 3.0];
    packets(&mut game, player);
    // A try may find nowhere: it tries again while watched.
    let gone = (0..40).any(|_| {
        look(&mut game, player, one, [0.0, 0.0]);
        game.tick();
        let [x, _, z] = mob(&game, one).position;
        (x - at[0]).hypot(z - at[2] - 3.0) > 1.0
    });
    assert!(gone);
    let sent = packets(&mut game, player);
    let named = |wanted: &str| sent.iter().any(|p| p.starts_with(wanted));
    assert!(
        named("EntityEvent") && named("LevelEvent") && named("Sound"),
        "{sent:?}"
    );
    // Looked away from and far off, it comes nearer after a second and a half.
    let far = [at[0], at[1], at[2] + 40.0];
    let held = game.entities.store.get_mut::<Mob>(one).unwrap();
    held.set_down_at(far);
    let mut nearer = None;
    for tick in 0..200 {
        look(&mut game, player, one, [180.0, 0.0]);
        game.tick();
        let [x, _, z] = mob(&game, one).position;
        let from = (x - at[0]).hypot(z - at[2]);
        assert_eq!(mob(&game, one).hunt.target, Some(player));
        if from < 30.0 {
            nearer = Some(tick);
            break;
        }
    }
    assert!(nearer.is_some(), "{:?}", mob(&game, one).position);
}

#[test]
fn a_projectile_never_reaches_it() {
    for name in ["minecraft:arrow", "minecraft:thrown"] {
        let (mut game, player, at) = ready();
        let one = summon(&mut game, at, 8.0);
        let before = mob(&game, one).position;
        assert!(!game.hurt_mob(one, kind(name), 5.0, Some(player)));
        assert_eq!(mob(&game, one).health, 40.0);
        assert_ne!(mob(&game, one).position, before, "{name}");
    }
}

#[test]
fn what_no_creature_did_sends_it_off_most_times_but_a_player_does_not() {
    let (mut game, player, at) = ready();
    let one = summon(&mut game, at, 8.0);
    let mut moved = [0, 0];
    for round in 0..80 {
        let by = (round % 2 == 0).then_some(player);
        let held = game.entities.store.get_mut::<Mob>(one).unwrap();
        held.set_down_at([at[0], at[1], at[2] + 8.0]);
        held.health = 40.0;
        let before = held.position;
        let source = match by {
            Some(_) => kind("minecraft:player_attack"),
            None => kind("minecraft:generic"),
        };
        for _ in 0..25 {
            game.tick();
        }
        game.entities
            .store
            .get_mut::<Mob>(one)
            .unwrap()
            .set_down_at(before);
        assert!(game.hurt_mob(one, source, 1.0, by), "{round}");
        let [x, _, z] = mob(&game, one).position;
        moved[round % 2] += usize::from((x - before[0]).hypot(z - before[2]) > 1.5);
    }
    assert_eq!(moved[0], 0);
    // Nine times in ten it tries, and about one try in two finds ground.
    assert!((10..30).contains(&moved[1]), "{moved:?}");
}

#[test]
fn water_and_rain_hurt_it() {
    for wet in ["water", "rain"] {
        // The test world is too hot for rain: this one is in the plains.
        let (mut game, at) = match wet {
            "water" => {
                let (game, _, at) = ready();
                (game, at)
            }
            _ => {
                let (mut game, player) = land("minecraft:plains", false);
                game.input(player, Input::Loaded).unwrap();
                run(&mut game, "time set midnight");
                run(&mut game, "weather rain");
                for _ in 0..40 {
                    game.tick();
                }
                let at = game.players[&player].player.position;
                (game, at)
            }
        };
        let one = summon(&mut game, at, 8.0);
        if wet == "water" {
            let [x, y, z] = mob(&game, one).position.map(|c| c.floor() as i32);
            run(&mut game, &format!("setblock {x} {y} {z} water"));
        }
        let health = (0..200).find_map(|_| {
            game.tick();
            let health = mob(&game, one).health;
            (health < 40.0).then_some(health)
        });
        assert_eq!(health, Some(39.0), "{wet}");
    }
}

#[test]
fn it_teleports_only_where_it_may_stand_and_never_into_water() {
    let (mut game, _, at) = ready();
    let one = summon(&mut game, at, 8.0);
    let [x, y, z] = at;
    let [bx, by, bz] = at.map(|c| c.floor() as i32);
    // From high up it comes down to the ground.
    assert!(game.teleport_enderman(one, [x + 3.0, y + 20.0, z]));
    assert_eq!(mob(&game, one).position, [x + 3.0, y, z]);
    assert!(mob(&game, one).walk.done());
    for (name, block) in [(1, "bedrock"), (2, "water"), (3, "lava")] {
        run(
            &mut game,
            &format!("setblock {bx} {} {} {block}", by - 1, bz + name),
        );
        let to = [x, y + 2.0, z + f64::from(name)];
        let went = game.teleport_enderman(one, to);
        let view = crate::game::movement::View::new(&game.chunks);
        let under = view.state([bx, by - 1, bz + name]);
        assert!(
            !went,
            "{block} {:?} {under:?} {at:?}",
            mob(&game, one).position
        );
    }
    // No room under a low ceiling, nor in water which the box reaches.
    run(
        &mut game,
        &format!("setblock {} {} {bz} stone", bx - 3, by + 2),
    );
    assert!(!game.teleport_enderman(one, [x - 3.0, y, z]));
    run(
        &mut game,
        &format!("setblock {} {} {bz} water", bx - 5, by + 1),
    );
    assert!(!game.teleport_enderman(one, [x - 5.0, y, z]));
    // Nowhere which is not loaded, and nowhere without ground.
    assert!(!game.teleport_enderman(one, [x + 100_000.0, y, z]));
    assert!(!game.teleport_enderman(one, [x, -1000.0, z]));
    assert_eq!(mob(&game, one).position, [x + 3.0, y, z]);
}

#[test]
fn by_day_under_the_sky_it_gives_up_and_leaves() {
    for (time, kept) in [("noon", false), ("midnight", true)] {
        let (mut game, player, at) = ready();
        let one = summon(&mut game, at, 8.0);
        stare(&mut game, player, one, [0.0, 0.0]).unwrap();
        run(&mut game, &format!("time set {time}"));
        let held = game.entities.store.get_mut::<Mob>(one).unwrap();
        held.anger.end = 0;
        held.anger.angry = false;
        held.ticks += 1000;
        let mut lost = false;
        for _ in 0..200 {
            look(&mut game, player, one, [180.0, 0.0]);
            game.players.get_mut(&player).unwrap().player.health = 20.0;
            game.tick();
            lost |= mob(&game, one).hunt.target.is_none();
        }
        assert_eq!(!lost, kept, "{time}");
    }
}
