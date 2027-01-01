//! The ghast: how it floats, when it shoots, and what ends it.

use blazerod_data::{EntityType, Item};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::fireball::Fireball;
use crate::game::Input;
use crate::game::tests::{advance, game, join};
use crate::item_entity::ItemEntity;

fn run(game: &mut Game, line: &str) {
    game.run_console(line, true);
}

fn ready() -> (Game, i32, [i32; 3]) {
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
    let at = game.players[&player].player.position;
    (game, player, at.map(|c| c.floor() as i32))
}

fn ghast(game: &mut Game, [x, y, z]: [i32; 3], up: i32, south: i32, data: &str) -> i32 {
    let line = format!("summon ghast {x}.5 {} {}.5 {data}", y + up, z + south);
    run(game, line.trim_end());
    game.mobs().iter().last().unwrap().id
}

fn mob(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).unwrap()
}

/// The level events of a ghast which the player was sent: warnings, then shots.
fn cries(game: &mut Game, player: i32) -> [usize; 2] {
    let mut found = [0; 2];
    for out in game.take_out(player) {
        let crate::game::Out::Packet(body) = out else {
            continue;
        };
        if let Packet::LevelEvent(event) = Packet::decode(&body).unwrap() {
            found[0] += usize::from(event.event == 1015);
            found[1] += usize::from(event.event == 1016);
        }
    }
    found
}

#[test]
fn it_warns_after_half_a_second_and_shoots_half_a_second_later() {
    let (mut game, player, feet) = ready();
    let one = ghast(&mut game, feet, 1, 20, "{ExplosionPower:3,NoGravity:1b}");
    let (mut warned, mut shot, mut charging) = (Vec::new(), Vec::new(), Vec::new());
    for tick in 0..200 {
        game.players.get_mut(&player).unwrap().player.health = 20.0;
        game.tick();
        let [warns, shoots] = cries(&mut game, player);
        if warns > 0 {
            warned.push(tick);
        }
        if shoots > 0 {
            shot.push(tick);
            let balls = game.entities.store.of::<Fireball>();
            let ball = balls.iter().last().unwrap();
            assert_eq!(
                (ball.kind, ball.owner_id, ball.power),
                (EntityType::FIREBALL, one, 3)
            );
        }
        charging.push(mob(&game, one).ghast.charging);
    }
    assert_eq!(shot[0] - warned[0], 10);
    // Forty ticks of rest, then the twenty of a charge.
    assert_eq!(shot[1] - shot[0], 60);
    assert!(charging[shot[0] - 1]);
    assert!(!charging[shot[0]]);
}

#[test]
fn one_far_over_or_under_a_player_is_not_seen_to_want_them() {
    let (mut game, player, feet) = ready();
    // Far enough up that it does not float down to them while one would have charged.
    ghast(&mut game, feet, 30, 30, "");
    for _ in 0..30 {
        game.players.get_mut(&player).unwrap().player.health = 20.0;
        game.tick();
        assert_eq!(cries(&mut game, player), [0, 0]);
    }
}

#[test]
fn it_floats_about_without_falling() {
    let (mut game, _, feet) = ready();
    run(&mut game, "gamemode creative @a");
    let one = ghast(&mut game, feet, 30, 10, "");
    let start = mob(&game, one).position;
    let mut farthest: f64 = 0.0;
    for _ in 0..200 {
        game.tick();
        let mob = mob(&game, one);
        farthest = farthest.max((mob.position[0] - start[0]).hypot(mob.position[2] - start[2]));
        assert!(!mob.on_ground);
    }
    assert!(farthest > 4.0, "{farthest}");
}

#[test]
fn a_wall_keeps_it_from_a_push() {
    let (mut game, _, feet) = ready();
    run(&mut game, "gamemode creative @a");
    // A box of stone around the air it has.
    let [x, y, z] = [feet[0], feet[1] + 30, feet[2] + 10];
    run(
        &mut game,
        &format!(
            "fill {} {} {} {} {} {} stone hollow",
            x - 4,
            y - 2,
            z - 4,
            x + 4,
            y + 7,
            z + 4
        ),
    );
    let one = ghast(&mut game, [x, y, z], 0, 0, "");
    for _ in 0..200 {
        game.tick();
        let at = mob(&game, one).position;
        assert!((at[0] - f64::from(x) - 0.5).abs() < 1.01);
        assert!((at[2] - f64::from(z) - 0.5).abs() < 1.01);
    }
}

#[test]
fn its_own_kind_of_fireball_sent_back_ends_it_and_it_keeps_its_power() {
    let (mut game, player, feet) = ready();
    run(&mut game, "gamemode creative @a");
    let one = ghast(&mut game, feet, 3, 10, "{ExplosionPower:4,NoAI:1b}");
    let saved = mob(&game, one).save();
    assert_eq!(
        saved.get("ExplosionPower"),
        Some(&blazerod_nbt::Tag::Byte(4))
    );
    let at = mob(&game, one).position;
    let from = [at[0], at[1] + 2.0, at[2] - 5.0];
    game.shoot_large_fireball(player, from, [0.0, 0.0, 1.0], 0);
    for _ in 0..40 {
        game.tick();
    }
    assert!(game.mobs().get(one).is_none_or(Mob::dead));
    let items = game.entities.store.of::<ItemEntity>();
    assert!(
        items
            .iter()
            .any(|item| item.stack.kind.item == Item::MUSIC_DISC_TEARS)
    );
}
