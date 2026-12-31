//! Slimes: their size and what it makes of them, their hops, their blows and what a large one
//! leaves behind.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Item, MobEffect, SoundEvent};
use blazerod_protocol::play::Clientbound as Packet;

use super::*;
use crate::game::tests::{advance, game, join};
use crate::game::{Input, Out};
use crate::mob::SLIME;

/// A game with a loaded player in survival, where nothing appears by itself.
fn ready() -> (Game, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    game.run_console("gamemode survival @a", true);
    (game, player)
}

/// The sounds sent to the player since the last look, by their names.
fn heard(game: &mut Game, player: i32) -> Vec<String> {
    let out = game.take_out(player);
    let packets = out.iter().filter_map(|out| match out {
        Out::Packet(body) => match Packet::decode(body) {
            Ok(Packet::Sound(sound)) => Some(format!("{:?}", sound.sound)),
            _ => None,
        },
        _ => None,
    });
    packets.collect()
}

/// The name under which [`heard`] has `event`.
fn name_of(event: SoundEvent) -> String {
    let (mut game, player) = ready();
    game.take_out(player);
    let at = game.players[&player].player.position;
    game.play_sound(None, at, i32::from(event.id()), 0, 1.0, 1.0);
    heard(&mut game, player).remove(0)
}

/// A slime of the size written `size` in its data, `south` blocks from the player.
fn slime(game: &mut Game, player: i32, south: f64, size: i32) -> i32 {
    let [x, y, z] = game.players[&player].player.position;
    let z = z + south;
    game.run_console(&format!("summon slime {x} {y} {z} {{Size:{size}}}"), true);
    game.mobs().iter().last().unwrap().id
}

fn slimes(game: &Game) -> Vec<Mob> {
    let mobs = game.mobs().iter();
    let found = mobs.filter(|mob| mob.species.kind == SLIME.kind);
    found.cloned().collect()
}

#[test]
fn a_slime_is_as_large_as_its_size_says() {
    let (mut game, player) = ready();
    let id = slime(&mut game, player, 10.0, 3);
    let mob = game.mobs().get(id).unwrap();
    assert_eq!(mob.cube_size(), Some(4));
    assert_eq!((mob.health, mob.max_health()), (16.0, 16.0));
    assert_eq!(mob.attack_damage(), 4.0);
    assert!((mob.dimensions()[0] - 2.08).abs() < 1.0e-5);
    assert!(data(mob).iter().any(|field| field.0 == SIZE));
    let kept = mob.save();
    let read = Mob::load(1, &kept, 2).expect("a slime");
    assert_eq!((read.cube_size(), read.health), (Some(4), 16.0));
}

#[test]
fn a_new_slime_is_of_one_of_three_sizes() {
    let (mut game, _) = ready();
    let mut sizes: Vec<_> = (0..60)
        .map(|_| game.new_mob(&SLIME, [0.5, -60.0, 0.5]).cube_size().unwrap())
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    assert_eq!(sizes, [1, 2, 4]);
}

#[test]
fn a_slime_goes_by_hopping() {
    let (mut game, player) = ready();
    game.run_console("gamemode creative @a", true);
    let id = slime(&mut game, player, 8.0, 1);
    let from = game.mobs().get(id).unwrap().position;
    let (mut highest, mut farthest) = (from[1], 0.0_f64);
    for _ in 0..200 {
        game.tick();
        let [x, y, z] = game.mobs().get(id).unwrap().position;
        highest = highest.max(y);
        farthest = farthest.max((x - from[0]).hypot(z - from[2]));
    }
    assert!(highest > from[1] + 0.5, "{highest}");
    assert!(farthest > 1.0, "{farthest}");
}

#[test]
fn a_slime_against_a_player_hurts_them_unless_it_is_tiny() {
    for (size, hurts) in [(0, false), (1, true)] {
        let (mut game, player) = ready();
        slime(&mut game, player, 0.9, size);
        for _ in 0..20 {
            game.tick();
        }
        let health = game.players[&player].player.health;
        assert_eq!(health < 20.0, hurts, "size {size}: {health}");
    }
}

#[test]
fn a_large_slime_leaves_two_to_four_of_half_its_size() {
    let (mut game, player) = ready();
    game.run_console("gamemode creative @a", true);
    let id = slime(&mut game, player, 8.0, 3);
    game.kill_mob(id);
    for _ in 0..25 {
        game.tick();
    }
    let left = slimes(&game);
    assert!((2..=4).contains(&left.len()), "{}", left.len());
    for one in left {
        assert_eq!((one.cube_size(), one.health), (Some(2), 4.0));
    }
}

#[test]
fn the_tiny_ones_alone_drop_slime_balls_and_leave_nothing_behind() {
    let (mut game, player) = ready();
    game.run_console("gamemode creative @a", true);
    let dropped = |game: &Game| {
        let items = game.items().iter();
        items
            .filter(|item| item.stack.kind.item == Item::SLIME_BALL)
            .count()
    };
    let large = slime(&mut game, player, 8.0, 1);
    game.kill_mob(large);
    assert_eq!(dropped(&game), 0);
    for _ in 0..25 {
        game.tick();
    }
    for one in slimes(&game) {
        game.kill_mob(one.id);
    }
    for _ in 0..25 {
        game.tick();
    }
    assert!(slimes(&game).is_empty());
    // Nothing to two each: of twenty more, some.
    for _ in 0..20 {
        let tiny = slime(&mut game, player, 8.0, 0);
        game.kill_mob(tiny);
    }
    assert!(dropped(&game) > 0);
}

/// What `convertTo` carries over, and the hand.
#[test]
fn the_small_ones_of_a_split_keep_what_the_large_one_had() {
    let (mut game, player) = ready();
    game.run_console("gamemode creative @a", true);
    let [x, y, z] = game.players[&player].player.position;
    let data = "{Size:3,NoAI:1b,PersistenceRequired:1b,CustomName:'Bob',CustomNameVisible:1b,\
                Silent:1b,NoGravity:1b,Invulnerable:1b,Tags:['a'],LeftHanded:1b,data:{mine:1},\
                active_effects:[{id:'minecraft:speed',duration:6000}]}";
    game.run_console(&format!("summon slime {x} {y} {} {data}", z + 8.0), true);
    let id = game.mobs().iter().next().unwrap().id;
    let large = game.mobs().get(id).unwrap().save();
    game.kill_mob(id);
    for _ in 0..25 {
        game.tick();
    }
    let left = slimes(&game);
    assert!(left.len() >= 2, "{}", left.len());
    for one in left {
        let kept = one.save();
        for key in [
            "NoAI",
            "PersistenceRequired",
            "CustomName",
            "CustomNameVisible",
            "Silent",
            "NoGravity",
            "Invulnerable",
            "Tags",
            "LeftHanded",
            "data",
        ] {
            assert!(large.get(key).is_some(), "{key}");
            assert_eq!(kept.get(key), large.get(key), "{key}");
        }
        assert!(one.no_ai && one.persistent && one.no_gravity && one.left_handed);
        assert!(one.effects.get(MobEffect::SPEED).is_some());
    }
}

#[test]
fn a_slime_removed_alive_leaves_none() {
    let (mut game, player) = ready();
    slime(&mut game, player, 8.0, 3);
    game.run_console("difficulty peaceful", true);
    game.tick();
    assert!(slimes(&game).is_empty());
}

#[test]
fn a_slime_gives_as_much_experience_as_its_size() {
    let (mut game, player) = ready();
    game.run_console("gamemode creative @a", true);
    let id = slime(&mut game, player, 8.0, 3);
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    game.hurt_mob(id, kind, 100.0, Some(player));
    for _ in 0..25 {
        game.tick();
    }
    let points: i32 = game.orbs().iter().map(|orb| orb.value * orb.count).sum();
    assert_eq!(points, 4);
}

/// The ticks on the ground between each hop and the next.
fn rests(mode: &str) -> Vec<u32> {
    let (mut game, player) = ready();
    game.run_console(&format!("gamemode {mode} @a"), true);
    game.run_console("effect give @a minecraft:resistance infinite 4", true);
    let id = slime(&mut game, player, 14.0, 1);
    let (mut rests, mut down) = (Vec::new(), 0);
    for _ in 0..200 {
        game.tick();
        if game.mobs().get(id).unwrap().on_ground {
            down += 1;
        } else if down > 0 {
            rests.push(std::mem::take(&mut down));
        }
    }
    // The first two were drawn before it saw anybody.
    rests.split_off(2)
}

#[test]
fn a_slime_hops_more_often_at_whom_it_chases() {
    let chasing = rests("survival");
    let idle = rests("creative");
    // The hop is asked for every other tick: a rest is twice a wait of 10 to 29 and the
    // landing, and a third of it at a target.
    assert!(chasing.iter().any(|&rest| rest <= 19), "{chasing:?}");
    assert!(idle.iter().all(|&rest| rest >= 20), "{idle:?}");
}

#[test]
fn a_slime_jumps_up_to_the_top_of_water() {
    let (mut game, player) = ready();
    game.run_console("gamemode creative @a", true);
    let [x, y, z] = game.players[&player].player.position.map(f64::floor);
    let pool = z + 8.0;
    let walls = format!(
        "fill {} {y} {} {} {} {} stone",
        x - 2.0,
        pool - 2.0,
        x + 2.0,
        y + 3.0,
        pool + 2.0
    );
    let water = format!(
        "fill {} {y} {} {} {} {} water",
        x - 1.0,
        pool - 1.0,
        x + 1.0,
        y + 3.0,
        pool + 1.0
    );
    game.run_console(&walls, true);
    game.run_console(&water, true);
    game.run_console(&format!("summon slime {x} {y} {pool} {{Size:0}}"), true);
    let id = game.mobs().iter().next().unwrap().id;
    for _ in 0..100 {
        game.tick();
    }
    let height = game.mobs().get(id).unwrap().position[1];
    assert!(height > y + 2.0, "{height} of {y}");
}

#[test]
fn a_slime_takes_no_target_far_above_or_below() {
    for (up, seen) in [(3.0, true), (6.0, false)] {
        let (mut game, player) = ready();
        let [x, y, z] = game.players[&player].player.position;
        let line = format!("summon slime {x} {} {} {{NoGravity:1b}}", y + up, z + 6.0);
        game.run_console(&line, true);
        let id = game.mobs().iter().next().unwrap().id;
        let held = game.mobs().get(id).unwrap().position;
        // It asks for one now and then: a hundred askings, from the same place each time.
        let targeted = (0..200).any(|_| {
            game.entities.store.get_mut::<Mob>(id).unwrap().position = held;
            game.tick();
            game.mobs().get(id).unwrap().hunt.target.is_some()
        });
        assert_eq!(targeted, seen, "{up} up");
    }
}

#[test]
fn a_tiny_slime_is_heard_to_land_and_to_be_hurt_in_a_small_voice() {
    let (mut game, player) = ready();
    game.run_console("gamemode creative @a", true);
    let id = slime(&mut game, player, 6.0, 0);
    let squish = name_of(SoundEvent::ENTITY_SLIME_SQUISH_SMALL);
    let hurt = name_of(SoundEvent::ENTITY_SLIME_HURT_SMALL);
    game.take_out(player);
    for _ in 0..100 {
        game.tick();
    }
    let sounds = heard(&mut game, player);
    assert!(sounds.contains(&squish), "{sounds:?}");
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    game.hurt_mob(id, kind, 0.1, Some(player));
    let sounds = heard(&mut game, player);
    assert!(sounds.contains(&hurt), "{sounds:?}");
}
