use blazerod_data::SoundEvent;
use blazerod_data::{Block, BlockState, EntityType, Item, properties};
use blazerod_nbt::Compound;
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use crate::bobber::Bobber;
use crate::collision::BlockView;
use crate::fireball::Fireball;
use crate::game::movement::View;
use crate::game::movement::tests::{FLOOR, advance, packets, world};
use crate::game::{Game, Input};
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

fn fires_around(game: &Game, [x, y, z]: [i32; 3]) -> usize {
    let cells = (x - 3..=x + 3).flat_map(|x| (z - 3..=z + 3).map(move |z| [x, y, z]));
    cells
        .filter(|&cell| block(game, cell) == Block::FIRE)
        .count()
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
        game.entities.random = LegacyRandom::new(7);
        let pig = shooter(&mut game, [x, y, z]);
        game.run_console(&format!("gamerule mob_griefing {griefing}"), false);
        let cell = [x.floor() as i32, y as i32, z.floor() as i32 + 2];
        let [a, b, c] = cell;
        game.run_console(&format!("setblock {a} {b} {c} dirt"), false);
        game.shoot_large_fireball(pig, [x, y + 0.5, z + 7.0], [0.0, 0.0, -1.0], 2);
        run(&mut game, 12);
        assert!(flying(&game).is_empty());
        assert_eq!(block(&game, cell) != Block::DIRT, broken, "{griefing}");
        assert_eq!(fires_around(&game, cell) > 0, broken, "{griefing}");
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
    // Not straight along the way it faces.
    assert!(dy != 0.0 && dz != 0.0, "{dy} {dz}");
    let stack = Stack::new(Item::FIRE_CHARGE, 1, Compound::new());
    game.let_go([x, y + 12.0, z], stack);
    assert!(flying(&game)[1].velocity[1] < -0.05);
}

/// A small fireball of a pig, dropped on `block` six blocks from the player.
fn dropped_on(line: &str, griefing: bool) -> (Game, [i32; 3]) {
    let (mut game, _, [x, y, z]) = target();
    let pig = shooter(&mut game, [x, y, z]);
    let [a, b, c] = [x.floor() as i32, y as i32, z.floor() as i32 + 6];
    game.run_console(&format!("gamerule mob_griefing {griefing}"), false);
    game.run_console(&format!("setblock {a} {b} {c} {line}"), false);
    let over = [f64::from(a) + 0.5, f64::from(b) + 3.0, f64::from(c) + 0.5];
    game.shoot_small_fireball(pig, over, [0.0, -1.0, 0.0]);
    run_to_the_hit(&mut game);
    (game, [a, b, c])
}

fn state(game: &Game, [x, y, z]: [i32; 3]) -> BlockState {
    View::new(&game.chunks).block_state(x, y, z).unwrap()
}

#[test]
fn what_a_creatures_fireball_lights_follows_mob_griefing_but_for_candles() {
    for griefing in [true, false] {
        for unlit in ["campfire[lit=false]", "soul_campfire[lit=false]"] {
            let (game, cell) = dropped_on(unlit, griefing);
            let lit = state(&game, cell).get(properties::LIT);
            assert_eq!(lit, Some(griefing), "{unlit}");
        }
        let (game, cell) = dropped_on("candle", griefing);
        assert_eq!(state(&game, cell).get(properties::LIT), Some(true));
        let (game, cell) = dropped_on("tnt", griefing);
        assert_eq!(block(&game, cell) != Block::TNT, griefing);
    }
}

#[test]
fn a_fireball_on_a_target_gives_a_signal_and_one_on_a_pot_breaks_it() {
    let (game, cell) = dropped_on("target", false);
    assert!(state(&game, cell).get(properties::POWER) > Some(0));
    for griefing in [true, false] {
        let (game, cell) = dropped_on("decorated_pot", griefing);
        assert_eq!(block(&game, cell) != Block::DECORATED_POT, griefing);
    }
}

#[test]
fn nobody_burns_on_from_a_fireball_which_does_not_hurt_them() {
    let (mut game, id, [x, y, z]) = target();
    let pig = shooter(&mut game, [x, y, z]);
    let playing = game.players[&id].name.clone();
    game.run_console(&format!("effect give {playing} fire_resistance 30"), false);
    let before = game.players[&id].player.fire_ticks;
    game.shoot_small_fireball(pig, [x, y + 1.0, z + 5.0], [0.0, 0.0, -1.0]);
    run_to_the_hit(&mut game);
    let player = &game.players[&id].player;
    assert_eq!(player.health, 20.0);
    assert_eq!(player.fire_ticks, before);
}

#[test]
fn a_large_fireball_explodes_when_it_leaves_the_world_by_its_top() {
    let (mut game, id, [x, y, z]) = target();
    let pig = shooter(&mut game, [x, y, z]);
    let cell = [x.floor() as i32, y as i32, z.floor() as i32];
    let top = f64::from(*game.chunks.heights(cell).unwrap().end());
    // 30 over the last layer is still in the world.
    for (over, explodes) in [(29.0, false), (31.0, true)] {
        let playing = game.players.get_mut(&id).unwrap();
        playing.player.health = 20.0;
        playing.player.position = [x, top + over, z];
        game.shoot_large_fireball(pig, [x + 2.0, top + over, z], [1.0, 0.0, 0.0], 3);
        game.tick();
        assert_eq!(flying(&game).is_empty(), explodes, "{over}");
        assert_eq!(game.players[&id].player.health < 20.0, explodes, "{over}");
        let all: Vec<i32> = flying(&game).iter().map(|ball| ball.id).collect();
        game.remove_entities(&all);
    }
}

/// A large fireball of a pig, on its way to the player from three blocks before them.
fn incoming() -> (Game, i32, i32) {
    let (mut game, id, [x, y, z]) = target();
    let pig = shooter(&mut game, [x, y, z]);
    game.shoot_large_fireball(pig, [x, y + 1.0, z + 3.0], [0.0, 0.0, -1.0], 1);
    let playing = game.players.get_mut(&id).unwrap();
    (playing.player.yaw, playing.player.pitch) = (0.0, 0.0);
    let ball = flying(&game)[0].id;
    (game, id, ball)
}

#[test]
fn a_blow_sends_a_large_fireball_the_way_one_looks() {
    let (mut game, id, ball) = incoming();
    packets(&mut game, id);
    game.input(id, Input::Attack(ball)).unwrap();
    game.tick();
    let sound = i32::from(SoundEvent::ENTITY_PLAYER_ATTACK_NODAMAGE.id());
    let heard = |packet: &Clientbound| match packet {
        Clientbound::Sound(one) => one.sound.registered() == Some(sound),
        _ => false,
    };
    assert!(packets(&mut game, id).iter().any(heard));
    let uuid = game.players[&id].uuid;
    let one = flying(&game)[0];
    assert_eq!((one.owner, one.owner_id), (Some(uuid), id));
    // A block a tick the way looked, and gathering speed again.
    let speed = (1.0 + 0.1) * f64::from(0.95_f32);
    assert!((one.velocity[2] - speed).abs() < 1e-6, "{:?}", one.velocity);
    assert!(one.velocity[0].abs() < 1e-6 && one.velocity[1].abs() < 1e-6);
}

#[test]
fn a_blow_on_a_small_fireball_only_sounds_and_expels_nobody() {
    let (mut game, id, [x, y, z]) = target();
    let pig = shooter(&mut game, [x, y, z]);
    game.shoot_small_fireball(pig, [x, y + 1.0, z + 2.0], [0.0, 0.0, -1.0]);
    let ball = flying(&game)[0].id;
    let velocity = flying(&game)[0].velocity;
    game.input(id, Input::Attack(ball)).unwrap();
    assert_eq!(flying(&game)[0].velocity, velocity);
    assert!(game.expelled.is_empty());
    let sound = i32::from(SoundEvent::ENTITY_PLAYER_ATTACK_NODAMAGE.id());
    let heard = |packet: &Clientbound| match packet {
        Clientbound::Sound(one) => one.sound.registered() == Some(sound),
        _ => false,
    };
    assert!(packets(&mut game, id).iter().any(heard));
}

#[test]
fn whatever_flies_into_a_large_fireball_sends_it_back() {
    for kind in [
        "arrow",
        "spectral_arrow",
        "trident",
        "snowball",
        "egg",
        "ender_pearl",
        "splash_potion",
        "lingering_potion",
        "experience_bottle",
        "firework_rocket",
        "wind_charge",
        "small_fireball",
        "fireball",
    ] {
        let (mut game, _, [x, y, z]) = target();
        let pig = shooter(&mut game, [x, y, z]);
        game.shoot_large_fireball(pig, [x, y + 10.0, z + 8.0], [0.0, 0.0, -1.0], 1);
        let (ball, uuid) = (flying(&game)[0].id, flying(&game)[0].owner);
        let line = format!(
            "summon {kind} {x:?} {:?} {:?} {{Motion:[0.0d,0.0d,1.0d],ShotAtAngle:1b,LifeTime:100}}",
            y + 10.4,
            z + 4.5
        );
        game.run_console(&line, false);
        // Nobody threw it: the one met is nobody's from then on.
        let turned = (0..8).any(|_| {
            run(&mut game, 1);
            let one = game.entities.store.get::<Fireball>(ball);
            one.is_some_and(|one| one.owner.is_none())
        });
        assert!(uuid.is_some() && turned, "{kind}");
    }
}

#[test]
fn a_fishing_bobber_sends_a_large_fireball_back_once() {
    let (mut game, id, [x, y, z]) = target();
    let pig = shooter(&mut game, [x, y, z]);
    game.shoot_large_fireball(pig, [x, y + 10.0, z + 8.0], [0.0, 0.0, -1.0], 1);
    let ball = flying(&game)[0].id;
    let uuid = game.players[&id].uuid;
    // Held, so that the line stays.
    let name = game.players[&id].name.clone();
    game.run_console(&format!("give {name} fishing_rod"), false);
    let at = [x, y + 10.5, z + 6.8];
    let random = &mut game.entities.random;
    let mut bobber = Bobber::cast(900, 900, (id, uuid), at, [0.0; 2], random);
    bobber.position = at;
    bobber.velocity = [0.0, 0.0, 1.0];
    game.add_entity(bobber);
    let owner = |game: &Game| game.entities.store.get::<Fireball>(ball).unwrap().owner;
    run(&mut game, 1);
    assert_eq!(owner(&game), Some(uuid));
    // It hangs on to it: nothing is sent back a second time.
    let one = game.entities.store.get_mut::<Fireball>(ball).unwrap();
    one.owner = None;
    run(&mut game, 1);
    assert_eq!(owner(&game), None);
    let hangs = |bobber: &Bobber| bobber.hooked == Some(ball);
    assert!(game.entities.store.of::<Bobber>().iter().any(hangs));
}

#[test]
fn a_creature_sends_a_large_fireball_the_way_it_looks() {
    let (mut game, _, ball) = incoming();
    let [x, y, z] = game.players.values().next().unwrap().player.position;
    let line = format!(
        "summon pig {x:?} {y:?} {:?} {{NoAI:1b,Rotation:[90f,0f]}}",
        z + 9.0
    );
    game.run_console(&line, false);
    let pig = game.mobs().iter().last().unwrap();
    let (uuid, id) = (pig.uuid, pig.id);
    assert!(game.redirect_fireball(ball, Some(uuid)));
    let one = flying(&game)[0];
    assert_eq!((one.owner, one.owner_id), (Some(uuid), id));
    // West.
    assert!(one.velocity[0] < -0.99, "{:?}", one.velocity);
}

#[test]
fn of_two_large_fireballs_which_meet_one_explodes_and_the_other_turns() {
    let (mut game, _, [x, y, z]) = target();
    let pig = shooter(&mut game, [x, y, z]);
    let at = |south: f64| [x, y + 10.0, z + south];
    // Near enough to meet in their first tick, a block a tick each.
    game.shoot_large_fireball(pig, at(8.0), [0.0, 0.0, 1.0], 1);
    game.shoot_large_fireball(pig, at(9.3), [0.0, 0.0, -1.0], 1);
    let ids: Vec<i32> = flying(&game).iter().map(|ball| ball.id).collect();
    for (&id, south) in ids.iter().zip([1.0, -1.0]) {
        let one = game.entities.store.get_mut::<Fireball>(id).unwrap();
        one.velocity = [0.0, 0.0, south];
    }
    run(&mut game, 1);
    // The one which flew first meets the other and is gone; the other flies on.
    let left: Vec<i32> = flying(&game).iter().map(|ball| ball.id).collect();
    assert_eq!(left, [ids[1]]);
}
