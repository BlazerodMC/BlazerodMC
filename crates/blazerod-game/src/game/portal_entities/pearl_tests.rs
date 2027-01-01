use blazerod_world::save::GameType;

use super::tests::{serve, standing_by};
use crate::game::Input;
use crate::game::breaking::tests::hold;
use crate::game::movement::tests::FLOOR;
use crate::game::{Game, LEVELS};

/// A survival player who holds a pearl, looking south at the portal three blocks ahead.
fn thrower() -> (Game, i32) {
    let (mut game, id) = standing_by();
    game.run_console("gamerule natural_health_regeneration false", true);
    hold(&mut game, id, 0, "minecraft:ender_pearl", None);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.game_mode = GameType::Survival;
    playing.player.abilities.instabuild = false;
    playing.player.abilities.invulnerable = false;
    playing.player.position = [3.0, FLOOR, -3.0];
    (playing.player.yaw, playing.player.pitch) = (0.0, 0.0);
    (game, id)
}

#[test]
fn a_pearl_thrown_into_a_portal_brings_its_thrower_to_the_other_side() {
    let (mut game, id) = thrower();
    let health = game.players[&id].player.health;
    let input = Input::UseItem {
        sequence: 1,
        offhand: false,
        rotation: [0.0, 0.0],
    };
    game.input(id, input).unwrap();
    for _ in 0..60 {
        serve(&mut game);
    }
    let found = game.in_dimension(LEVELS[1], |level| {
        level.players.get(&id).map(|playing| playing.player.health)
    });
    assert_eq!(found, Some(Some(health - 5.0)));
}
