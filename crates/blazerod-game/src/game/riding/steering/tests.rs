use blazerod_data::Block;
use blazerod_protocol::play::Clientbound;

use super::super::tests::{accept, beside_a_boat, boat, told, use_it};
use crate::game::tests::{advance, join};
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

#[test]
fn a_boat_is_not_taken_past_the_world_border() {
    let (mut game, player, boat_id, [x, y, z]) = aboard();
    let line = format!("worldborder center {x} {z}");
    crate::game::mobs::tests::run(&mut game, &line);
    crate::game::mobs::tests::run(&mut game, "worldborder set 10");
    steer(&mut game, player, [x + 7.0, y, z]);
    assert_eq!(boat(&game, boat_id).position, [x, y, z]);
    assert_eq!(sent_back(&mut game, player), [[x, y, z]]);
    steer(&mut game, player, [x + 3.0, y, z]);
    assert_eq!(boat(&game, boat_id).position, [x + 3.0, y, z]);
}

#[test]
fn a_block_in_the_boat_does_not_open_the_walls() {
    let (mut game, player, boat_id, [x, y, z]) = aboard();
    let cell = |dx| [x.floor() as i32 + dx, y.floor() as i32, z.floor() as i32];
    for at in [cell(0), cell(3)] {
        game.chunks
            .change_block(at, Block::STONE.default_state(), UPDATE_ALL);
    }
    // Not into another.
    steer(&mut game, player, [x + 3.0, y, z]);
    assert_eq!(boat(&game, boat_id).position, [x, y, z]);
    // As vanilla, which then looks only at where it goes: past a wall it may.
    steer(&mut game, player, [x + 6.0, y, z]);
    assert_eq!(boat(&game, boat_id).position, [x + 6.0, y, z]);
}

/// The ticks, out of `ticks`, after which a rider who keeps the boat at `to` is kicked.
fn kicked_after(game: &mut Game, player: i32, to: [f64; 3], ticks: usize) -> Option<usize> {
    (1..=ticks).find(|_| {
        steer(game, player, to);
        game.input(player, Input::TickEnd).unwrap();
        game.tick();
        !game.take_expelled().is_empty()
    })
}

#[test]
fn a_boat_kept_in_the_air_gets_its_steerer_kicked() {
    let (mut game, player, _, [x, y, z]) = aboard();
    let up = [x, y + 5.0, z];
    assert_eq!(kicked_after(&mut game, player, up, 200), Some(161));

    // On the floor, and over water, nothing floats.
    let (mut game, player, _, [x, y, z]) = aboard();
    assert_eq!(kicked_after(&mut game, player, [x + 1.0, y, z], 200), None);
    let under = [x.floor() as i32 + 1, y.floor() as i32 + 4, z.floor() as i32];
    game.chunks
        .change_block(under, Block::WATER.default_state(), UPDATE_ALL);
    let over = [x + 1.0, y + 5.0, z];
    assert_eq!(kicked_after(&mut game, player, over, 200), None);
}

#[test]
fn the_chunks_around_a_rider_follow_the_boat() {
    let (mut game, player, _, [x, y, z]) = aboard();
    for step in 1..=8 {
        steer(&mut game, player, [x + 9.0 * f64::from(step), y, z]);
        advance(&mut game);
        let at = game.players[&player].player.position;
        assert!(
            (at[0] - (x + 9.0 * f64::from(step))).abs() < 1.0e-6,
            "{step} {at:?}"
        );
        // Who sees whom is looked at again where they now are.
        assert!(game.players[&player].body.moved);
        game.update_view(player);
    }
    // The client is told the middle of what it now sees.
    let centres = told(&mut game, player, |packet| match packet {
        Clientbound::SetChunkCacheCenter(centre) => Some(centre.x.0),
        _ => None,
    });
    assert_eq!(centres.last(), Some(&4));
}

#[test]
fn many_long_moves_wait_for_the_next_tick() {
    let (mut game, player, _, [x, y, z]) = aboard();
    let moved = |x| Input::MoveVehicle {
        position: [x, y, z],
        rotation: [0.0; 2],
        on_ground: true,
    };
    let mut read = 0;
    while read < 1000 && !game.must_wait(player, &moved(x + 9.0)) {
        let to = x + 9.0 - f64::from(read % 2);
        game.input(player, moved(to)).unwrap();
        read += 1;
    }
    assert!(read > 1 && read < 1000, "{read}");
    assert!(game.load > 0);
    game.tick();
    assert!(!game.must_wait(player, &moved(x)));
}

#[test]
fn the_budget_is_measured_from_the_boat_not_the_seat() {
    let (mut game, player, boat_id, [x, y, z]) = aboard();
    let moved = |x| Input::MoveVehicle {
        position: [x, y, z],
        rotation: [0.0; 2],
        on_ground: true,
    };
    let spent = |game: &Game| game.players[&player].travel.spent;
    game.input(player, moved(x)).unwrap();
    let short = spent(&game);
    game.input(player, moved(x + 9.0)).unwrap();
    assert_eq!(boat(&game, boat_id).position[0], x + 9.0);
    // Back again within the tick: as long a way as out.
    let before = spent(&game);
    let load = game.load;
    game.input(player, moved(x)).unwrap();
    assert!(spent(&game) - before > short);
    assert_eq!(game.load - load, spent(&game) - before);
    // What waits is decided by the same measure.
    game.input(player, moved(x + 9.0)).unwrap();
    game.players.get_mut(&player).unwrap().travel.spent = 1_000 - short;
    game.load = 200_000;
    assert!(game.must_wait(player, &moved(x)));
}

#[test]
fn a_rider_who_does_not_steer_is_told_where_the_boat_is() {
    let (mut game, _, boat_id, [x, y, z]) = aboard();
    let second = join(&mut game, 2);
    accept(&mut game, second);
    game.tick();
    crate::game::mobs::tests::run(&mut game, "gamemode survival @a");
    use_it(&mut game, second, boat_id);
    accept(&mut game, second);
    advance(&mut game);
    for _ in 0..30 {
        game.tick();
    }
    game.take_out(second);
    let here = [[x, y, z]];
    // A first one after a while, then no more for twenty ticks from nearby.
    steer(&mut game, second, [x + 0.5, y, z]);
    assert_eq!(sent_back(&mut game, second), here);
    for _ in 0..20 {
        game.tick();
    }
    steer(&mut game, second, [x + 1.0, y, z]);
    assert!(sent_back(&mut game, second).is_empty());
    // From farther than a block, at once.
    steer(&mut game, second, [x + 1.1, y, z]);
    assert_eq!(sent_back(&mut game, second), here);
    for _ in 0..21 {
        game.tick();
    }
    steer(&mut game, second, [x, y, z]);
    assert_eq!(sent_back(&mut game, second), here);
    assert_eq!(boat(&game, boat_id).position, [x, y, z]);
}

#[test]
fn a_move_made_before_a_teleport_is_accepted_is_ignored() {
    let (mut game, player, boat_id, _) = beside_a_boat();
    use_it(&mut game, player, boat_id);
    let [x, y, z] = boat(&game, boat_id).position;
    game.take_out(player);
    steer(&mut game, player, [x + 1.0, y, z]);
    assert_eq!(boat(&game, boat_id).position, [x, y, z]);
    assert!(sent_back(&mut game, player).is_empty());
    accept(&mut game, player);
    steer(&mut game, player, [x + 1.0, y, z]);
    assert_eq!(boat(&game, boat_id).position, [x + 1.0, y, z]);
}

#[test]
fn a_height_which_the_server_does_not_reach_is_not_wrong() {
    let (mut game, player, boat_id, [x, y, z]) = aboard();
    // A hollow under the floor, which the boat cannot fall into by itself.
    let [bx, by, bz] = [x, y, z].map(|c| c.floor() as i32);
    for dx in -1..=1 {
        for dz in -1..=1 {
            let air = Block::AIR.default_state();
            game.chunks
                .change_block([bx + dx, by - 3, bz + dz], air, UPDATE_ALL);
        }
    }
    steer(&mut game, player, [x, y - 3.0, z]);
    assert_eq!(boat(&game, boat_id).position, [x, y - 3.0, z]);
}

#[test]
fn the_oars_are_sent_to_who_sees_the_boat() {
    let (mut game, player, boat_id, _) = aboard();
    let other = join(&mut game, 2);
    accept(&mut game, other);
    for _ in 0..10 {
        advance(&mut game);
    }
    game.reconsider_entities(other);
    game.take_out(other);
    game.input(player, Input::Paddle([true, false])).unwrap();
    advance(&mut game);
    let oars = told(&mut game, other, |packet| match packet {
        Clientbound::SetEntityData(data) if data.entity_id == boat_id => Some(data.values.len()),
        _ => None,
    });
    assert!(!oars.is_empty());
}
