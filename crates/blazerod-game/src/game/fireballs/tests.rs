use blazerod_data::{Block, EntityType, Item};
use blazerod_nbt::Compound;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::fireball::Fireball;
use crate::game::Game;
use crate::game::movement::View;
use crate::game::movement::tests::{FLOOR, advance, packets, world};
use crate::inventory::Stack;

/// A player on the floor in survival, and their position.
fn target() -> (Game, i32, [f64; 3]) {
    let (mut game, id) = world(GameType::Survival, &[]);
    advance(&mut game, &[]);
    let playing = game.players.get_mut(&id).unwrap();
    playing.loading = 0;
    // Too hungry to heal, which would blur the harm.
    (playing.player.food, playing.player.saturation) = (10, 0.0);
    let at = game.players[&id].player.position;
    packets(&mut game, id);
    (game, id, at)
}

/// A creature which shoots, far from everything.
fn shooter(game: &mut Game, [x, y, z]: [f64; 3]) -> i32 {
    let line = format!("summon pig {x:?} {y:?} {:?} {{NoAI:1b}}", z - 20.0);
    game.run_console(&line, false);
    game.mobs().iter().last().unwrap().id
}

fn flying(game: &Game) -> Vec<&Fireball> {
    game.entities.store.of::<Fireball>().iter().collect()
}

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        advance(game, &[]);
    }
}

/// Until the fireball which flies has met something.
fn run_to_the_hit(game: &mut Game) {
    for _ in 0..40 {
        run(game, 1);
        if flying(game).is_empty() {
            return;
        }
    }
    panic!("still flying");
}

fn block(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    View::new(&game.chunks)
        .block_state(x, y, z)
        .unwrap()
        .block()
}

#[test]
fn a_fireball_gathers_speed_the_way_it_goes_and_loses_a_part_of_it() {
    let (mut game, _, [x, y, z]) = target();
    let pig = shooter(&mut game, [x, y, z]);
    game.shoot_small_fireball(pig, [x, y + 20.0, z], [0.0, 0.0, 7.0]);
    let mut speed = 0.1;
    for _ in 0..5 {
        run(&mut game, 1);
        speed = (speed + 0.1) * f64::from(0.95_f32);
        let now = flying(&game)[0].velocity;
        assert!((now[2] - speed).abs() < 1e-9 && now[0] == 0.0, "{now:?}");
    }
}

#[test]
fn a_small_fireball_hurts_and_sets_alight_who_it_flies_into() {
    let (mut game, id, [x, y, z]) = target();
    let pig = shooter(&mut game, [x, y, z]);
    game.shoot_small_fireball(pig, [x, y + 1.0, z + 5.0], [0.0, 0.0, -1.0]);
    run_to_the_hit(&mut game);
    let player = &game.players[&id].player;
    // Five, which the difficulty of the tests makes less of a creature's.
    assert_eq!(player.health, 16.5);
    assert!(player.fire_ticks > 0);
}

#[test]
fn a_small_fireball_lights_what_it_lands_on_unless_creatures_may_not() {
    for (griefing, lit) in [(true, true), (false, false)] {
        let (mut game, _, [x, y, z]) = target();
        let pig = shooter(&mut game, [x, y, z]);
        let rule = format!("gamerule mob_griefing {griefing}");
        game.run_console(&rule, false);
        game.shoot_small_fireball(pig, [x, y + 3.0, z + 6.0], [0.0, -1.0, 0.0]);
        run(&mut game, 20);
        let cell = [x.floor() as i32, FLOOR as i32, (z + 6.0).floor() as i32];
        assert_eq!(block(&game, cell) == Block::FIRE, lit, "{griefing}");
        assert!(flying(&game).is_empty());
    }
}

#[test]
fn a_large_fireball_explodes_where_it_stops() {
    for (griefing, broken) in [(true, true), (false, false)] {
        let (mut game, _, [x, y, z]) = target();
        let pig = shooter(&mut game, [x, y, z]);
        game.run_console(&format!("gamerule mob_griefing {griefing}"), false);
        let cell = [x.floor() as i32, y as i32, z.floor() as i32 + 2];
        let [a, b, c] = cell;
        game.run_console(&format!("setblock {a} {b} {c} dirt"), false);
        game.shoot_large_fireball(pig, [x, y + 0.5, z + 7.0], [0.0, 0.0, -1.0], 1);
        run(&mut game, 20);
        assert!(flying(&game).is_empty());
        assert_eq!(block(&game, cell) != Block::DIRT, broken, "{griefing}");
    }
}

#[test]
fn a_large_fireball_does_six_to_who_it_flies_into() {
    let (mut game, id, [x, y, z]) = target();
    // Away from a creature, so that neither is the difficulty's.
    game.run_console("gamerule mob_griefing false", false);
    let pig = shooter(&mut game, [x, y, z]);
    game.shoot_large_fireball(pig, [x, y + 0.5, z + 5.0], [0.0, 0.0, -1.0], 0);
    run_to_the_hit(&mut game);
    // 6 is 4 on easy.
    assert_eq!(game.players[&id].player.health, 16.0);
}

#[test]
fn a_fireball_is_kept_with_its_chunk() {
    let (mut game, _, [x, y, z]) = target();
    let pig = shooter(&mut game, [x, y, z]);
    game.shoot_large_fireball(pig, [x, y + 10.0, z], [1.0, 0.0, 0.0], 3);
    run(&mut game, 1);
    let ball = flying(&game)[0];
    let saved = ball.save();
    let back = Fireball::load(ball.id, &saved, 7).unwrap();
    assert_eq!(
        (back.position, back.velocity, back.owner, back.uuid),
        (ball.position, ball.velocity, ball.owner, ball.uuid)
    );
    assert_eq!((back.power, back.kind), (3, EntityType::FIREBALL));
}

#[test]
fn a_dispenser_shoots_a_fire_charge() {
    let (mut game, _, [x, y, z]) = target();
    let (a, b, c) = (x.floor() as i32, y as i32 + 5, z.floor() as i32);
    let items = "{Items:[{Slot:0b,id:\"minecraft:fire_charge\",count:2}]}";
    game.run_console(
        &format!("setblock {a} {b} {c} dispenser[facing=east]{items}"),
        false,
    );
    game.run_console(&format!("setblock {} {b} {c} redstone_block", a - 1), false);
    run(&mut game, 6);
    let shot = flying(&game);
    assert_eq!(shot.len(), 1);
    assert_eq!(
        (shot[0].kind, shot[0].owner),
        (EntityType::SMALL_FIREBALL, None)
    );
    let [dx, dy, dz] = shot[0].velocity;
    assert!(
        dx > 0.2 && dy.abs() < dx / 4.0 && dz.abs() < dx / 4.0,
        "{dx} {dy} {dz}"
    );
    let stack = Stack::new(Item::FIRE_CHARGE, 1, Compound::new());
    game.let_go([x, y + 12.0, z], stack);
    assert!(flying(&game)[1].velocity[1] < -0.05);
}
