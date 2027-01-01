use blazerod_data::{Block, EntityType, Item};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::PlayerCommandAction;

use crate::boat::Boat;
use crate::game::mobs::tests::{ready, received, run};
use crate::game::sleeping::tests::{bedroom, click};
use crate::game::tests::{advance, join};
use crate::game::{Game, Input, Out};
use crate::inventory::{Slot, Stack};
use crate::world_change::UPDATE_ALL;

/// A boat two blocks south of a player in survival, who looks south.
pub(super) fn beside_a_boat() -> (Game, i32, i32, f64) {
    let (mut game, player) = ready();
    accept(&mut game, player);
    run(&mut game, "gamemode survival @a");
    let [x, floor, z] = game.players[&player].player.position;
    let at = format!("{x} {floor} {}", z + 2.0);
    run(&mut game, &format!("summon oak_boat {at}"));
    game.tick();
    let boat = game.boats().iter().next().unwrap().id;
    (game, player, boat, floor)
}

/// Loaded, with the teleport under way accepted.
pub(super) fn accept(game: &mut Game, player: i32) {
    let accept = Input::AcceptTeleport {
        id: game.players[&player].teleport_id(),
        position: game.players[&player].player.position,
        rotation: [0.0; 2],
    };
    if game.players[&player].awaits_teleport() {
        game.input(player, accept).unwrap();
    }
    game.input(player, Input::Loaded).unwrap();
}

pub(super) fn use_it(game: &mut Game, player: i32, target: i32) {
    let input = Input::Interact {
        target,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(player, input).unwrap();
}

pub(super) fn boat(game: &Game, id: i32) -> &Boat {
    game.boats().get(id).unwrap()
}

/// What `pick` takes of the packets sent to the player since the last call.
pub(super) fn told<T>(
    game: &mut Game,
    player: i32,
    pick: impl Fn(Clientbound) -> Option<T>,
) -> Vec<T> {
    let out = game.take_out(player);
    let packets = out.iter().filter_map(|out| match out {
        Out::Packet(body) => pick(Clientbound::decode(body).unwrap()),
        _ => None,
    });
    packets.collect()
}

/// What the player is told of who sits where, since the last call.
fn seats(game: &mut Game, player: i32) -> Vec<(i32, Vec<i32>)> {
    told(game, player, |packet| match packet {
        Clientbound::SetPassengers(told) => {
            let riders = told.passengers.0.iter().map(|id| id.0).collect();
            Some((told.vehicle.0, riders))
        }
        _ => None,
    })
}

#[test]
fn who_uses_a_boat_sits_in_it_and_all_are_told() {
    let (mut game, player, boat_id, floor) = beside_a_boat();
    received(&mut game, player);
    use_it(&mut game, player, boat_id);
    assert_eq!(game.players[&player].riding(), Some(boat_id));
    game.tick();
    assert_eq!(seats(&mut game, player), [(boat_id, vec![player])]);
    // A third of the height of the boat up, less what a player sits above their feet.
    let at = game.players[&player].player.position;
    let up = floor + 0.5625 / 3.0 - 0.6;
    assert!(
        (at[1] - up).abs() < 1.0e-6 && (at[2] - 2.5).abs() < 1.0e-6,
        "{at:?}"
    );
}

#[test]
fn a_second_sits_behind_the_first_and_a_third_finds_no_seat() {
    let (mut game, first, boat_id, _) = beside_a_boat();
    let others = [2, 3].map(|uuid| {
        let other = join(&mut game, uuid);
        accept(&mut game, other);
        run(&mut game, "gamemode survival @a");
        other
    });
    game.tick();
    use_it(&mut game, first, boat_id);
    for other in others {
        use_it(&mut game, other, boat_id);
    }
    assert_eq!(boat(&game, boat_id).riders, [first, others[0]]);
    assert_eq!(game.players[&others[1]].riding(), None);
    game.tick();
    let ahead = game.players[&first].player.position;
    let behind = game.players[&others[0]].player.position;
    assert!(
        (ahead[2] - behind[2] - 0.8).abs() < 1.0e-6,
        "{ahead:?} {behind:?}"
    );
}

#[test]
fn one_who_sneaks_gets_off_beside_the_boat_and_may_get_on_again() {
    let (mut game, player, boat_id, floor) = beside_a_boat();
    use_it(&mut game, player, boat_id);
    accept(&mut game, player);
    game.input(player, Input::Sneak(true)).unwrap();
    // Sneaking, nobody gets on.
    game.tick();
    assert_eq!(game.players[&player].riding(), None);
    assert!(boat(&game, boat_id).riders.is_empty());
    let at = game.players[&player].player.position;
    assert_eq!(at[1], floor);
    assert!(at[2] > 3.5, "{at:?}");
    accept(&mut game, player);
    use_it(&mut game, player, boat_id);
    assert_eq!(game.players[&player].riding(), None);
    game.input(player, Input::Sneak(false)).unwrap();
    use_it(&mut game, player, boat_id);
    assert_eq!(game.players[&player].riding(), Some(boat_id));
}

#[test]
fn a_boat_which_breaks_and_a_command_put_their_riders_off() {
    let (mut game, player, boat_id, _) = beside_a_boat();
    use_it(&mut game, player, boat_id);
    game.tick();
    game.break_boat(boat_id, false);
    game.tick();
    assert_eq!(game.players[&player].riding(), None);

    let (mut game, player, boat_id, floor) = beside_a_boat();
    use_it(&mut game, player, boat_id);
    game.tick();
    received(&mut game, player);
    run(&mut game, &format!("tp @a 0.5 {floor} -3.5"));
    game.tick();
    assert_eq!(game.players[&player].riding(), None);
    assert_eq!(game.players[&player].player.position[2], -3.5);
    // Told at once, then with what else is new of the boat.
    let empty = (boat_id, vec![]);
    assert_eq!(seats(&mut game, player), [empty.clone(), empty]);
}

#[test]
fn a_move_of_a_rider_only_turns_them() {
    let (mut game, player, boat_id, _) = beside_a_boat();
    use_it(&mut game, player, boat_id);
    accept(&mut game, player);
    let seat = game.players[&player].player.position;
    let moved = Input::Move {
        position: Some([seat[0] + 1.0, seat[1], seat[2]]),
        rotation: Some([30.0, 10.0]),
        on_ground: false,
    };
    game.input(player, moved).unwrap();
    let after = &game.players[&player].player;
    assert_eq!((after.position, after.yaw, after.pitch), (seat, 30.0, 10.0));
}

#[test]
fn nobody_sits_in_a_boat_under_water_or_too_far() {
    let (mut game, player, boat_id, floor) = beside_a_boat();
    let at = [0, floor as i32, 2];
    game.chunks
        .change_block(at, Block::WATER.default_state(), UPDATE_ALL);
    use_it(&mut game, player, boat_id);
    assert_eq!(game.players[&player].riding(), None);

    let (mut game, player, _, floor) = beside_a_boat();
    run(&mut game, &format!("summon spruce_boat 0.5 {floor} 30.5"));
    game.tick();
    let far = game
        .boats()
        .iter()
        .find(|b| b.kind == EntityType::SPRUCE_BOAT);
    let far = far.unwrap().id;
    use_it(&mut game, player, far);
    assert_eq!(game.players[&player].riding(), None);

    // Nor past the border.
    let (mut game, player, boat_id, _) = beside_a_boat();
    run(&mut game, "worldborder center 0 -10");
    run(&mut game, "worldborder set 20");
    use_it(&mut game, player, boat_id);
    assert_eq!(game.players[&player].riding(), None);
}

#[test]
fn one_who_comes_into_sight_is_told_who_already_sits() {
    let (mut game, first, boat_id, _) = beside_a_boat();
    use_it(&mut game, first, boat_id);
    game.tick();
    let second = join(&mut game, 2);
    accept(&mut game, second);
    for _ in 0..10 {
        advance(&mut game);
    }
    // Shown the player who sits: told with them who sits where.
    game.reconsider(second);
    assert_eq!(seats(&mut game, second), [(boat_id, vec![first])]);
    // Shown the boat: told with it too.
    game.reconsider_entities(second);
    assert_eq!(seats(&mut game, second), [(boat_id, vec![first])]);
}

#[test]
fn who_leaves_dies_or_becomes_a_spectator_gives_the_seat_up() {
    let (mut game, player, boat_id, _) = beside_a_boat();
    let other = join(&mut game, 2);
    accept(&mut game, other);
    game.tick();
    use_it(&mut game, player, boat_id);
    game.tick();
    received(&mut game, other);
    game.leave(player);
    game.tick();
    assert!(boat(&game, boat_id).riders.is_empty());

    for command in ["gamemode spectator @a", "kill @a"] {
        let (mut game, player, boat_id, _) = beside_a_boat();
        use_it(&mut game, player, boat_id);
        game.tick();
        let seat = game.players[&player].player.position;
        run(&mut game, command);
        game.tick();
        assert_eq!(game.players[&player].riding(), None, "{command}");
        assert!(boat(&game, boat_id).riders.is_empty(), "{command}");
        // The dead stay where they sat.
        if command == "kill @a" {
            assert_eq!(game.players[&player].player.position, seat);
        }
        // And take no seat.
        accept(&mut game, player);
        use_it(&mut game, player, boat_id);
        assert_eq!(game.players[&player].riding(), None, "{command}");
    }
}

#[test]
fn over_water_one_gets_off_onto_the_boat_and_on_land_on_the_floor_where_they_look() {
    let (mut game, player, boat_id, floor) = beside_a_boat();
    // Water under where one would be set down.
    for z in 3..=4 {
        let at = [0, floor as i32 - 1, z];
        game.chunks
            .change_block(at, Block::WATER.default_state(), UPDATE_ALL);
    }
    use_it(&mut game, player, boat_id);
    game.input(player, Input::Sneak(true)).unwrap();
    game.tick();
    let at = game.players[&player].player.position;
    assert_eq!(at, [0.5, floor + 0.5625, 2.5]);

    // A wall where one would stand, but for who crouches low or swims.
    let (mut game, player, boat_id, floor) = beside_a_boat();
    for z in 3..=4 {
        let at = [0, floor as i32 + 1, z];
        game.chunks
            .change_block(at, Block::STONE.default_state(), UPDATE_ALL);
    }
    use_it(&mut game, player, boat_id);
    game.input(player, Input::Sneak(true)).unwrap();
    game.tick();
    let at = game.players[&player].player.position;
    assert_eq!(at[1], floor, "{at:?}");
    assert!(at[2] > 3.5, "{at:?}");

    // A slab is a floor half way up its cell.
    let (mut game, player, boat_id, floor) = beside_a_boat();
    for z in 3..=4 {
        let at = [0, floor as i32, z];
        game.chunks
            .change_block(at, Block::SMOOTH_STONE_SLAB.default_state(), UPDATE_ALL);
    }
    use_it(&mut game, player, boat_id);
    game.input(player, Input::Sneak(true)).unwrap();
    game.tick();
    assert_eq!(game.players[&player].player.position[1], floor + 0.5);
}

#[test]
fn on_a_raft_one_sits_high_and_the_seat_turns_with_the_boat() {
    let (mut game, player) = ready();
    accept(&mut game, player);
    run(&mut game, "gamemode survival @a");
    let [x, floor, z] = game.players[&player].player.position;
    let at = format!("{x} {floor} {}", z + 2.0);
    run(&mut game, &format!("summon bamboo_raft {at}"));
    game.tick();
    let raft = game.boats().iter().next().unwrap().id;
    use_it(&mut game, player, raft);
    let at = game.players[&player].player.position;
    let up = floor + f64::from(0.5625_f32 * 0.888_888_9_f32) - 0.6;
    assert!((at[1] - up).abs() < 1.0e-6, "{at:?}");

    // Two on a boat turned a quarter: ahead and behind are along x.
    let (mut game, first, boat_id, _) = beside_a_boat();
    let second = join(&mut game, 2);
    accept(&mut game, second);
    run(&mut game, "gamemode survival @a");
    run(&mut game, "rotate @e[type=oak_boat,limit=1] 90 0");
    game.tick();
    use_it(&mut game, first, boat_id);
    use_it(&mut game, second, boat_id);
    game.tick();
    let ahead = game.players[&first].player.position;
    let behind = game.players[&second].player.position;
    assert!(
        (behind[0] - ahead[0] - 0.8).abs() < 1.0e-4,
        "{ahead:?} {behind:?}"
    );
}

/// Whether the rider is told of the empty seats before being put elsewhere.
fn told_first_of_the_seat(game: &mut Game, player: i32) -> bool {
    let told = told(game, player, |packet| match packet {
        Clientbound::SetPassengers(seats) => Some(seats.passengers.0.is_empty()),
        Clientbound::PlayerPosition(_) => Some(false),
        _ => None,
    });
    told.first() == Some(&true) && told.contains(&false)
}

#[test]
fn one_who_gets_off_is_told_of_it_before_being_put_elsewhere() {
    let (mut game, player, boat_id, floor) = beside_a_boat();
    for command in [None, Some(format!("tp @a 0.5 {floor} -3.5"))] {
        accept(&mut game, player);
        game.input(player, Input::Sneak(false)).unwrap();
        run(&mut game, &format!("tp @a 0.5 {floor} 0.5"));
        accept(&mut game, player);
        use_it(&mut game, player, boat_id);
        assert_eq!(game.players[&player].riding(), Some(boat_id));
        accept(&mut game, player);
        game.take_out(player);
        match command {
            Some(command) => drop(run(&mut game, &command)),
            None => {
                game.input(player, Input::Sneak(true)).unwrap();
                game.tick();
            }
        }
        assert!(told_first_of_the_seat(&mut game, player));
    }
}

#[test]
fn who_goes_to_bed_or_respawns_leaves_the_boat() {
    let (mut game, player) = bedroom(Block::RED_BED);
    accept(&mut game, player);
    let [x, y, z] = game.players[&player].player.position;
    run(&mut game, &format!("summon oak_boat {x} {y} {}", z + 1.5));
    game.tick();
    let boat_id = game.boats().iter().next().unwrap().id;
    use_it(&mut game, player, boat_id);
    accept(&mut game, player);
    game.tick();
    assert_eq!(game.players[&player].riding(), Some(boat_id));
    click(&mut game, player);
    let in_bed = game.players[&player].player.position;
    game.tick();
    assert_eq!(game.players[&player].riding(), None);
    assert_eq!(game.players[&player].player.position, in_bed);
    assert!(boat(&game, boat_id).riders.is_empty());

    // Killed and back before the next look at the seats.
    let (mut game, player, boat_id, _) = beside_a_boat();
    use_it(&mut game, player, boat_id);
    game.players.get_mut(&player).unwrap().player.health = 0.0;
    game.input(player, Input::ClientCommand(0)).unwrap();
    for _ in 0..3 {
        advance(&mut game);
    }
    assert_eq!(game.players[&player].player.health, 20.0);
    assert_eq!(game.players[&player].riding(), None);
    assert!(boat(&game, boat_id).riders.is_empty());
}

#[test]
fn a_rider_is_saved_on_top_of_their_boat() {
    let (mut game, player, boat_id, floor) = beside_a_boat();
    use_it(&mut game, player, boat_id);
    game.tick();
    let top = [0.5, floor + 0.5625, 2.5];
    let saved: Vec<[f64; 3]> = game.save_players().map(|(_, _, p)| p.position).collect();
    assert_eq!(saved, [top]);
    let (_, left) = game.leave(player).unwrap();
    assert_eq!(left.position, top);
    assert!(boat(&game, boat_id).riders.is_empty());
}

#[test]
fn a_rider_neither_begins_nor_keeps_gliding() {
    let (mut game, player, boat_id, _) = beside_a_boat();
    let slots = &mut game.players.get_mut(&player).unwrap().player;
    slots.inventory_mut().slots[38] = Slot::Stack(Stack::plain(Item::ELYTRA, 1));
    let ask = || Input::Command(PlayerCommandAction::StartFallFlying);
    // Gliding, then getting in.
    game.players.get_mut(&player).unwrap().player.on_ground = false;
    game.input(player, ask()).unwrap();
    assert!(game.players[&player].gliding());
    use_it(&mut game, player, boat_id);
    accept(&mut game, player);
    game.tick();
    assert!(!game.players[&player].gliding());
    // Seated, asking.
    game.players.get_mut(&player).unwrap().player.on_ground = false;
    game.input(player, ask()).unwrap();
    assert!(!game.players[&player].gliding());
}

#[test]
fn one_who_takes_another_boat_leaves_the_first() {
    let (mut game, player, boat_id, floor) = beside_a_boat();
    run(&mut game, &format!("summon spruce_boat 2.5 {floor} 0.5"));
    game.tick();
    let other = game.boats().iter().find(|b| b.id != boat_id).unwrap().id;
    use_it(&mut game, player, boat_id);
    accept(&mut game, player);
    use_it(&mut game, player, other);
    assert_eq!(game.players[&player].riding(), Some(other));
    assert!(boat(&game, boat_id).riders.is_empty());
}

#[test]
fn the_way_made_in_a_boat_is_counted() {
    let (mut game, player, id, _) = beside_a_boat();
    use_it(&mut game, player, id);
    game.tick();
    let stat = crate::stats::Stat::custom(blazerod_data::CustomStat::BOAT_ONE_CM);
    let before = game.players[&player].player.statistics.get(stat);
    let from = game.players[&player].player.position;
    let boat = game.entities.store.get_mut::<Boat>(id).unwrap();
    boat.body.position[0] += 0.5;
    game.seat_riders();
    let to = game.players[&player].player.position;
    let moved = (0..3)
        .map(|a| (to[a] - from[a]).powi(2))
        .sum::<f64>()
        .sqrt();
    assert!((moved - 0.5).abs() < 0.01, "{moved}");
    let counted = game.players[&player].player.statistics.get(stat) - before;
    assert_eq!(counted, (moved * 100.0).round() as i32);
}

#[test]
fn who_steers_a_boat_is_told_how_a_burst_throws_it() {
    for kind in ["oak_boat", "oak_chest_boat"] {
        let (mut game, player) = ready();
        accept(&mut game, player);
        run(&mut game, "gamemode survival @a");
        let [x, y, z] = game.players[&player].player.position;
        run(&mut game, &format!("summon {kind} {x} {y} {}", z + 2.0));
        game.tick();
        let id = game.boats().iter().next().unwrap().id;
        use_it(&mut game, player, id);
        game.tick();
        assert_eq!(game.players[&player].riding(), Some(id));
        game.take_out(player);
        let [bx, by, bz] = boat(&game, id).position;
        game.wind_burst([bx + 1.0, by + 0.3, bz]);
        let pushes = told(&mut game, player, |packet| match packet {
            Clientbound::AddEntityMotion(motion) if motion.entity_id.0 == id => {
                Some(motion.impulse.x)
            }
            _ => None,
        });
        assert!(pushes.iter().any(|&x| x < -0.3), "{kind} {pushes:?}");
    }
}
