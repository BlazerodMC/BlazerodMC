//! What cows see of a game's players, and what commands leave of what they decided.

use blazerod_world::save::GameType;

use crate::game::Game;
use crate::game::entity_files::EntityJob;
use crate::game::tests::{advance, game, join};
use crate::mob::Mob;

fn ready() -> (Game, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    for job in game.take_entity_jobs() {
        let EntityJob::Read { pos, request } = job else {
            panic!("{job:?}");
        };
        game.entities_read(pos, request, Vec::new());
    }
    (game, player)
}

fn only(game: &Game) -> Mob {
    game.mobs().iter().next().unwrap().clone()
}

/// A game with a player of `mode`, a cow three blocks east and one south, and no orb.
fn meeting(mode: GameType) -> (Game, i32) {
    let (mut game, player) = ready();
    game.players.get_mut(&player).unwrap().player.game_mode = mode;
    let [x, y, z] = game.players[&player].player.position;
    let at = format!("summon cow {} {y:.2} {}", x + 3.0, z + 1.0);
    game.run_console(&at, true);
    (game, player)
}

#[test]
fn the_players_a_cow_may_look_at_leave_out_spectators() {
    assert_eq!(meeting(GameType::Survival).0.followers().len(), 1);
    assert!(meeting(GameType::Spectator).0.followers().is_empty());
}

/// The angle to the player is one which no step of ten degrees from straight ahead comes to.
#[test]
fn a_cow_of_a_game_looks_at_a_player_who_stands_near() {
    let (mut game, _) = meeting(GameType::Survival);
    let to_player = f32::atan2(-1.0, -3.0).to_degrees() - 90.0;
    let looked = (0..1200).any(|_| {
        game.tick();
        let off = (only(&game).head_yaw - to_player).rem_euclid(360.0);
        off.min(360.0 - off) < 0.1
    });
    assert!(looked);
}

/// `disableLookControlThisTick`: the head and pitch a teleport gives last one tick.
#[test]
fn a_teleported_cow_keeps_the_rotation_given_for_a_tick() {
    let (mut game, player) = ready();
    let [x, y, z] = game.players[&player].player.position;
    let at = format!("{} {y:.2} {z:.2}", x + 3.0);
    game.run_console(&format!("summon cow {at}"), true);
    game.tick();
    game.run_console(&format!("tp @e[type=cow] {at} 120 30"), true);
    game.tick();
    let cow = only(&game);
    assert_eq!((cow.head_yaw, cow.pitch), (120.0, 30.0));
}
