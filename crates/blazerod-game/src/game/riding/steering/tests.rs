use blazerod_data::Block;
use blazerod_protocol::play::Clientbound;

use super::super::tests::{accept, beside_a_boat, boat, told, use_it};
use crate::game::tests::join;
use crate::game::{Game, Input, InvalidMovement};
use crate::world_change::UPDATE_ALL;

/// One in a boat on the floor, their teleport accepted.
fn aboard() -> (Game, i32, i32, [f64; 3]) {
    let (mut game, player, boat_id, _) = beside_a_boat();
    use_it(&mut game, player, boat_id);
    accept(&mut game, player);
    game.tick();
    let at = boat(&game, boat_id).position;
    game.take_out(player);
    (game, player, boat_id, at)
}

fn steer(game: &mut Game, player: i32, to: [f64; 3]) {
    let moved = Input::MoveVehicle {
        position: to,
        rotation: [400.0, 0.0],
        on_ground: true,
    };
    game.input(player, moved).unwrap();
}

/// Where the client is sent back to, if it is.
fn sent_back(game: &mut Game, player: i32) -> Vec<[f64; 3]> {
    told(game, player, |packet| match packet {
        Clientbound::MoveVehicle(at) => Some([at.x, at.y, at.z]),
        _ => None,
    })
}

#[test]
fn the_boat_goes_where_who_steers_takes_it_and_they_with_it() {
    let (mut game, player, boat_id, [x, y, z]) = aboard();
    steer(&mut game, player, [x + 3.0, y, z]);
    assert_eq!(boat(&game, boat_id).position, [x + 3.0, y, z]);
    assert_eq!(boat(&game, boat_id).yaw, 40.0);
    assert!(boat(&game, boat_id).on_ground);
    assert_eq!(sent_back(&mut game, player), Vec::<[f64; 3]>::new());
    game.tick();
    let seat = game.players[&player].player.position;
    assert!((seat[0] - (x + 3.0)).abs() < 1.0e-6, "{seat:?}");
}

#[test]
fn a_boat_is_not_taken_too_far_in_one_tick() {
    let (mut game, player, boat_id, [x, y, z]) = aboard();
    steer(&mut game, player, [x + 6.0, y, z]);
    // Six and five are eleven blocks since the tick began.
    steer(&mut game, player, [x + 11.0, y, z]);
    assert_eq!(boat(&game, boat_id).position, [x + 6.0, y, z]);
    assert_eq!(sent_back(&mut game, player), [[x + 6.0, y, z]]);
    game.tick();
    steer(&mut game, player, [x + 11.0, y, z]);
    assert_eq!(boat(&game, boat_id).position, [x + 11.0, y, z]);
}

#[test]
fn a_boat_is_not_taken_into_a_wall() {
    let (mut game, player, boat_id, [x, y, z]) = aboard();
    let wall = [x.floor() as i32 + 3, y.floor() as i32, z.floor() as i32];
    game.chunks
        .change_block(wall, Block::STONE.default_state(), UPDATE_ALL);
    // Into it, and through it.
    for to in [3.0, 6.0] {
        steer(&mut game, player, [x + to, y, z]);
        assert_eq!(boat(&game, boat_id).position, [x, y, z]);
        assert_eq!(sent_back(&mut game, player), [[x, y, z]], "{to}");
    }
    // Up and down is the client's to say.
    steer(&mut game, player, [x, y + 2.0, z]);
    assert_eq!(boat(&game, boat_id).position, [x, y + 2.0, z]);
}

#[test]
fn only_the_first_rider_steers_and_only_a_finite_move() {
    let (mut game, first, boat_id, [x, y, z]) = aboard();
    let second = join(&mut game, 2);
    accept(&mut game, second);
    game.tick();
    crate::game::mobs::tests::run(&mut game, "gamemode survival @a");
    use_it(&mut game, second, boat_id);
    accept(&mut game, second);
    steer(&mut game, second, [x + 1.0, y, z]);
    assert_eq!(boat(&game, boat_id).position, [x, y, z]);
    let moved = |position| Input::MoveVehicle {
        position,
        rotation: [0.0; 2],
        on_ground: true,
    };
    let nan = game.input(first, moved([f64::NAN, y, z]));
    assert_eq!(nan, Err(InvalidMovement));
    assert_eq!(boat(&game, boat_id).position, [x, y, z]);
}

#[test]
fn the_oars_show_while_somebody_steers() {
    let (mut game, player, boat_id, _) = aboard();
    game.input(player, Input::Paddle([true, false])).unwrap();
    assert_eq!(boat(&game, boat_id).paddles, [true, false]);
    game.input(player, Input::Sneak(true)).unwrap();
    game.tick();
    assert_eq!(boat(&game, boat_id).paddles, [false; 2]);
}
