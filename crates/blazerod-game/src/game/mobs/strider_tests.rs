//! A strider in the game: what its viewers are told, the rain, and where one appears.

use blazerod_protocol::play::entity::EntityValue;

use super::tests::{only, ready, run};
use crate::game::Input;
use crate::game::weather::tests::land;
use crate::mob::{STRIDER, Species};

#[test]
fn a_strider_out_of_the_warm_is_told_as_shivering() {
    let (mut game, _) = ready();
    run(&mut game, "summon strider 2.5 -60 2.5");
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
    run(&mut game, &format!("summon strider {x} {y} {}", z + 4.0));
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
