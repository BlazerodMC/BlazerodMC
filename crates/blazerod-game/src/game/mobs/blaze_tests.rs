//! The blaze: its volleys, what hurts it and how it hovers.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, EntityType, Item};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::experience_orb::ExperienceOrb;
use crate::fireball::Fireball;
use crate::game::Input;
use crate::game::tests::{advance, game, join};
use crate::game::weather::tests::{land, pour};
use crate::item_entity::ItemEntity;
use crate::thrown::Thrown;
use crate::world_change::UPDATE_ALL;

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

fn blaze(game: &mut Game, [x, y, z]: [i32; 3], up: i32, south: i32) -> i32 {
    run(
        game,
        &format!("summon blaze {x}.5 {} {}.5", y + up, z + south),
    );
    game.mobs().iter().last().unwrap().id
}

fn mob(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).unwrap()
}

/// The level events of a blaze's shot which the player was sent.
fn shots(game: &mut Game, player: i32) -> usize {
    let mut found = 0;
    for out in game.take_out(player) {
        let crate::game::Out::Packet(body) = out else {
            continue;
        };
        if let Packet::LevelEvent(event) = Packet::decode(&body).unwrap()
            && event.event == 1018
        {
            found += 1;
        }
    }
    found
}

#[test]
fn it_charges_for_three_seconds_then_shoots_three_and_rests() {
    let (mut game, player, feet) = ready();
    let one = blaze(&mut game, feet, 0, 10);
    let (mut shot_at, mut charged_at) = (Vec::new(), None);
    for tick in 0..260 {
        game.players.get_mut(&player).unwrap().player.health = 20.0;
        game.tick();
        if charged_at.is_none() && mob(&game, one).blaze.charged {
            charged_at = Some(tick);
        }
        if shots(&mut game, player) > 0 {
            shot_at.push(tick);
        }
    }
    let first = shot_at[0];
    assert_eq!(first - charged_at.unwrap(), 60);
    assert_eq!(shot_at[1] - first, 6);
    assert_eq!(shot_at[2] - first, 12);
    // Then 6 ticks, the rest of 100 and the charge of 60 again.
    assert_eq!(shot_at[3] - shot_at[2], 166);
    let balls = game.entities.store.of::<Fireball>();
    for ball in balls.iter() {
        assert_eq!(ball.owner_id, one);
    }
}

#[test]
fn snowballs_and_water_hurt_it_but_not_fire() {
    let (mut game, _, feet) = ready();
    run(&mut game, "gamemode creative @a");
    let one = blaze(&mut game, feet, 0, 6);
    let at = mob(&game, one).position;
    let stack = crate::crafting::stack(Item::SNOWBALL, 1, None);
    let from = [at[0], at[1] + 1.0, at[2] - 1.2];
    let mut ball = Thrown::new(10_000, 7, EntityType::SNOWBALL, from, stack);
    ball.velocity = [0.0, 0.1, 0.6];
    game.add_entity(ball);
    for _ in 0..3 {
        game.tick();
    }
    assert_eq!(mob(&game, one).health, 17.0);
    let lava = DAMAGE_TYPE.registry.id("minecraft:lava").unwrap();
    assert!(!game.hurt_mob(one, lava, 4.0, None));
    for _ in 0..20 {
        game.tick();
    }
    let dry = mob(&game, one).health;
    let [x, y, z] = mob(&game, one).position.map(|c| c.floor() as i32);
    let water = Block::WATER.default_state();
    assert!(game.chunks.change_block([x, y, z], water, UPDATE_ALL));
    for _ in 0..12 {
        game.tick();
    }
    assert!(mob(&game, one).health < dry);
}

#[test]
fn it_rises_to_a_target_above_and_falls_slowly() {
    let (mut game, player, feet) = ready();
    let low = blaze(&mut game, feet, 0, 10);
    let start = mob(&game, low).position[1];
    let mut there = game.players[&player].player.position;
    there[1] += 12.0;
    for _ in 0..40 {
        let one = game.players.get_mut(&player).unwrap();
        (one.player.position, one.player.health) = (there, 20.0);
        game.tick();
    }
    assert!(mob(&game, low).position[1] > start + 2.0);
    run(&mut game, "gamemode creative @a");
    let high = blaze(&mut game, feet, 20, 4);
    for _ in 0..10 {
        game.tick();
    }
    // A cow would be falling at more than half a block a tick by now.
    assert!(mob(&game, high).velocity[1] > -0.2);
}

#[test]
fn one_killed_by_a_player_leaves_a_rod_and_ten_experience() {
    let (mut game, player, feet) = ready();
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    let mut points = 0;
    for east in 0..8 {
        let one = blaze(&mut game, [feet[0] + east, feet[1], feet[2]], 0, 8);
        assert!(game.hurt_mob(one, kind, 100.0, Some(player)));
        points += 10;
    }
    let orbs = game.entities.store.of::<ExperienceOrb>();
    assert_eq!(
        orbs.iter().map(|orb| orb.value * orb.count).sum::<i32>(),
        points
    );
    let items = game.entities.store.of::<ItemEntity>();
    assert!(
        items
            .iter()
            .any(|item| item.stack.kind.item == Item::BLAZE_ROD)
    );
}

#[test]
fn one_in_the_air_goes_straight_at_who_is_near() {
    let (mut game, player, feet) = ready();
    let one = blaze(&mut game, feet, 0, 8);
    let south = |game: &Game| mob(game, one).position[2];
    // Held north of it at its own height, where its blows reach.
    let hold = |game: &mut Game| {
        let mut there = mob(game, one).position;
        there[2] -= 1.8;
        let playing = game.players.get_mut(&player).unwrap();
        (playing.player.position, playing.player.health) = (there, 20.0);
        game.tick();
    };
    for _ in 0..40 {
        hold(&mut game);
    }
    let [x, _, z] = mob(&game, one).position;
    run(
        &mut game,
        &format!("tp @e[type=blaze] {x} {} {z}", feet[1] + 30),
    );
    let start = south(&game);
    for _ in 0..30 {
        hold(&mut game);
    }
    assert!(!mob(&game, one).on_ground);
    assert!(south(&game) < start - 0.5);
}

#[test]
fn rain_hurts_it_and_a_roof_keeps_it_dry() {
    // Rain falls on plains, which the world of the other tests is not made of.
    let (mut game, _) = land("minecraft:plains", false);
    run(&mut game, "gamemode creative @a");
    let stone = Block::STONE.default_state();
    for east in -2..=2 {
        for south in -2..=2 {
            let at = [east, -57, 12 + south];
            assert!(game.chunks.change_block(at, stone, UPDATE_ALL));
        }
    }
    // Still, both, so that neither walks under the roof or out of it.
    let [out, dry] = [6, 12].map(|south| {
        let line = format!("summon blaze 0.5 -60 {south}.5 {{NoAI:1b}}");
        run(&mut game, &line);
        game.mobs().iter().last().unwrap().id
    });
    pour(&mut game);
    for _ in 0..30 {
        game.tick();
    }
    assert!(mob(&game, out).health < 20.0);
    assert_eq!(mob(&game, dry).health, 20.0);
}

#[test]
fn the_dark_tires_it_as_the_light_does() {
    let (mut game, _, feet) = ready();
    run(&mut game, "gamemode creative @a");
    run(&mut game, "time set midnight");
    let one = blaze(&mut game, feet, 0, 40);
    run(
        &mut game,
        &format!(
            "summon skeleton {}.5 {} {}.5",
            feet[0],
            feet[1],
            feet[2] + 44
        ),
    );
    let bones = game.mobs().iter().last().unwrap().id;
    for _ in 0..10 {
        game.tick();
    }
    assert!(mob(&game, one).idle() >= mob(&game, bones).idle() + 18);
}
