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

/// Whether a cow turns its head right at the player, who is three blocks west of it and one
/// north: an angle which no step of ten degrees from straight ahead comes to.
fn looked_at(mode: GameType) -> bool {
    let (mut game, player) = ready();
    game.players.get_mut(&player).unwrap().player.game_mode = mode;
    let [x, y, z] = game.players[&player].player.position;
    let at = format!("summon cow {} {y:.2} {}", x + 3.0, z + 1.0);
    game.run_console(&at, true);
    let to_player = f32::atan2(-1.0, -3.0).to_degrees() - 90.0;
    (0..1200).any(|_| {
        game.tick();
        let off = (only(&game).head_yaw - to_player).rem_euclid(360.0);
        off.min(360.0 - off) < 0.1
    })
}

#[test]
fn a_cow_of_a_game_looks_at_its_players_and_not_at_spectators() {
    assert!(looked_at(GameType::Survival));
    assert!(!looked_at(GameType::Spectator));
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
