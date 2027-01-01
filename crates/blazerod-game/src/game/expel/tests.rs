use blazerod_data::BlockState;
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::serverbound::{Direction, PlayerActionKind, PlayerCommandAction};

use super::*;
use crate::game::Input;
use crate::game::movement::tests::{FLOOR, advance, at, entered, go, world, world_of};
use crate::inventory::Creative;
use blazerod_protocol::common::serverbound::ChatVisibility;

/// The packet of a motionless client that does not repeat its position.
fn status(game: &mut Game, id: i32, on_ground: bool) {
    let input = Input::Move {
        position: None,
        rotation: None,
        on_ground,
    };
    game.input(id, input).unwrap();
    game.input(id, Input::TickEnd).unwrap();
}

/// One tick, and the kick reasons it gives.
fn tick(game: &mut Game) -> Vec<&'static str> {
    game.tick();
    game.take_expelled().into_iter().map(|e| e.1).collect()
}

/// The heights of a jump, frame by frame, starting from the ground.
fn jump() -> impl Iterator<Item = f64> {
    let (mut y, mut speed) = (0.0, f64::from(0.42_f32));
    std::iter::from_fn(move || {
        y += speed;
        speed = (speed - 0.08) * f64::from(0.98_f32);
        (y > 0.0).then_some(y)
    })
}

/// Sends `path` at one step per tick: each step is accepted, with no kick. Returns true if at least
/// one of them counted as flight.
fn follow(game: &mut Game, id: i32, path: impl IntoIterator<Item = [f64; 3]>) -> bool {
    let mut floated = false;
    for (n, position) in path.into_iter().enumerate() {
        go(game, id, position, false);
        assert_eq!(at(game, id), position, "step {n} refused");
        assert_eq!(tick(game), [""; 0], "tick {n} at {position:?}");
        floated |= game.players[&id].watch.floating;
    }
    floated
}

/// Set at `position` without having moved there, then one tick.
fn start_at(game: &mut Game, id: i32, position: [f64; 3]) {
    game.players.get_mut(&id).unwrap().place(position);
    status(game, id, false);
    assert_eq!(tick(game), [""; 0]);
}

/// Two accepted steps from `from`, the second by a player the server does not see on the ground:
/// only the surrounding blocks then say whether they float.
fn floats(blocks: &[([i32; 3], Block)], from: [f64; 3], dy: f64) -> bool {
    let (mut game, id) = world(GameType::Survival, blocks);
    start_at(&mut game, id, from);
    for step in [1.0, 2.0] {
        let position = [from[0], from[1] + dy * step, from[2]];
        go(&mut game, id, position, false);
        assert_eq!(at(&game, id), position);
    }
    game.players[&id].watch.floating
}

/// A player lifted ten blocks at once, then the tick where they are kicked for staying there.
fn hover(game: &mut Game, id: i32) -> Option<u32> {
    // A first tick, which sees the player on the ground.
    status(game, id, true);
    assert_eq!(tick(game), [""; 0]);
    go(game, id, [0.5, FLOOR + 10.0, 0.5], false);
    assert_eq!(tick(game), [""; 0]);
    (1..=200).find(|_| {
        status(game, id, false);
        let out = tick(game);
        assert!(out.iter().all(|&reason| reason == FLYING), "{out:?}");
        !out.is_empty()
    })
}

#[test]
fn hovering_is_put_out_after_eighty_ticks() {
    for mode in [GameType::Survival, GameType::Adventure] {
        let (mut game, id) = world(mode, &[]);
        assert_eq!(hover(&mut game, id), Some(81), "{mode:?}");
    }
}

#[test]
fn creative_spectator_dead_and_allow_flight_may_hover() {
    for mode in [GameType::Creative, GameType::Spectator] {
        let (mut game, id) = world(mode, &[]);
        assert_eq!(hover(&mut game, id), None, "{mode:?}");
    }
    let (mut game, id) = world(GameType::Survival, &[]);
    game.rules.allow_flight = true;
    assert_eq!(hover(&mut game, id), None);
    let (mut game, id) = world(GameType::Survival, &[]);
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    assert_eq!(hover(&mut game, id), None);
}

#[test]
fn a_silent_player_is_judged_when_heard_again() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let arc: Vec<f64> = jump().collect();
    // Cut off mid-rise: fifteen seconds with nothing, then the fall arrives all at once.
    for &y in &arc[..4] {
        follow(&mut game, id, [[0.5, FLOOR + y, 0.5]]);
    }
    for _ in 0..300 {
        assert_eq!(tick(&mut game), [""; 0]);
    }
    for &y in &arc[4..] {
        go(&mut game, id, [0.5, FLOOR + y, 0.5], false);
    }
    assert_eq!(tick(&mut game), [""; 0]);
    // Whoever goes silent while flying is kicked at their first packet.
    go(&mut game, id, [0.5, FLOOR + 10.0, 0.5], false);
    status(&mut game, id, false);
    for _ in 0..200 {
        game.judge_players();
    }
    game.take_expelled();
    status(&mut game, id, false);
    assert_eq!(tick(&mut game), [FLYING]);
}

#[test]
fn honest_players_are_never_put_out() {
    // Chained jumps: their rises count, each landing resets to zero.
    let (mut game, id) = world(GameType::Survival, &[]);
    let arc: Vec<f64> = jump().chain([0.0]).collect();
    let path = arc.iter().cycle().take(600);
    assert!(follow(&mut game, id, path.map(|y| [0.5, FLOOR + y, 0.5])));
    // A long ladder, and a water column: without them, the same climb gets a kick.
    let climb = |n: u32| [0.5, FLOOR + 0.11 * f64::from(n), 0.5];
    for block in [Block::LADDER, Block::WATER] {
        let column: Vec<_> = (-60..-20).map(|y| ([0, y, 0], block)).collect();
        let (mut game, id) = world(GameType::Survival, &column);
        follow(&mut game, id, (0..300).map(climb));
    }
    let (mut game, id) = world(GameType::Survival, &[]);
    let kicked = (0..300).any(|n| {
        go(&mut game, id, climb(n), false);
        !tick(&mut game).is_empty()
    });
    assert!(kicked);
    // An eighty-five block fall, from its first frame to its last.
    let (mut game, id) = world(GameType::Survival, &[]);
    start_at(&mut game, id, [0.5, FLOOR + 90.0, 0.5]);
    let fall = (1..=170).map(|n| [0.5, FLOOR + 90.0 - 0.5 * f64::from(n), 0.5]);
    assert!(!follow(&mut game, id, fall));
    assert_eq!(at(&game, id), [0.5, FLOOR + 5.0, 0.5]);
}

#[test]
fn the_blocks_around_keep_a_player_from_floating() {
    // At the edge of a block in the air: up to a sixteenth of a block beyond the box.
    let edge = [([0, -50, 0], Block::STONE)];
    assert!(!floats(&edge, [1.362, -48.9, 0.5], 0.1));
    assert!(floats(&edge, [1.364, -48.9, 0.5], 0.1));
    // Head against a ceiling, far from the ground: the judged box extends a sixteenth upward.
    let ceiling = [([0, -50, 0], Block::STONE)];
    assert!(!floats(&ceiling, [0.5, -52.0, 0.5], 0.09));
    assert!(floats(&[], [0.5, -52.0, 0.5], 0.09));
    // Ladder and water under the feet.
    for block in [Block::LADDER, Block::WATER] {
        assert!(!floats(&[([0, -50, 0], block)], [0.5, -49.8, 0.5], 0.11));
        assert!(floats(&[], [0.5, -49.8, 0.5], 0.11));
    }
}

#[test]
fn a_chunk_not_arrived_is_not_air() {
    let (mut game, id) = entered(GameType::Survival);
    start_at(&mut game, id, [0.5, FLOOR + 10.0, 0.5]);
    for _ in 0..300 {
        status(&mut game, id, false);
        assert_eq!(tick(&mut game), [""; 0]);
    }
    // Once the chunks have arrived, the same spot is flight.
    advance(&mut game, &[]);
    let kicked = (0..100).any(|_| {
        status(&mut game, id, false);
        !tick(&mut game).is_empty()
    });
    assert!(kicked);
}

#[test]
fn a_descent_slower_than_a_thirty_second_of_a_block_is_still_a_flight() {
    for (dy, out) in [(0.03, true), (0.04, false)] {
        let (mut game, id) = world(GameType::Survival, &[]);
        start_at(&mut game, id, [0.5, FLOOR + 90.0, 0.5]);
        let mut height = FLOOR + 90.0;
        let kicked = (0..200).any(|_| {
            height -= dy;
            go(&mut game, id, [0.5, height, 0.5], false);
            assert_eq!(at(&game, id), [0.5, height, 0.5]);
            !tick(&mut game).is_empty()
        });
        assert_eq!(kicked, out, "{dy}");
    }
}

#[test]
fn every_kind_of_air_lets_a_player_float() {
    // The stone far away, so that the section is not considered empty.
    for air in [Block::CAVE_AIR, Block::VOID_AIR] {
        let mut blocks = vec![([10, -51, 10], Block::STONE)];
        blocks.extend((-52..-47).map(|y| ([0, y, 0], air)));
        let (mut game, id) = world(GameType::Survival, &blocks);
        assert_eq!(hover(&mut game, id), Some(81), "{air:?}");
    }
}

#[test]
fn a_spectator_does_not_float_even_without_the_right_to_fly() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    game.players.get_mut(&id).unwrap().player.abilities.may_fly = false;
    assert_eq!(hover(&mut game, id), None);
}

/// Randomly drawn worlds and boxes, judged by the real `noBlocksAround`.
#[test]
fn what_is_around_a_box_is_what_vanilla_reads() {
    let mut judged = [0; 2];
    for line in include_str!("vectors.txt").lines() {
        let mut words = line.split(' ');
        let mut number = |radix| i64::from_str_radix(words.next().unwrap(), radix).unwrap();
        let blocks: Vec<([i32; 3], BlockState)> = (0..number(10))
            .map(|_| {
                let at = [0; 3].map(|_| number(10) as i32);
                (at, Block::STONE.default_state())
            })
            .collect();
        let (game, _) = world_of(GameType::Survival, &blocks);
        for case in words.collect::<Vec<_>>().chunks(5) {
            let bits = |i: usize| f64::from_bits(u64::from_str_radix(case[i], 16).unwrap());
            let [x, y, z] = [bits(0), bits(1), bits(2)];
            let height = f64::from(f32::from_bits(u32::from_str_radix(case[3], 16).unwrap()));
            let half = f64::from(0.6_f32 / 2.0);
            let min = [x - half, y, z - half];
            let max = [x + half, y + height, z + half];
            let air = only_air(&View::new(&game.chunks), min, max);
            assert_eq!(air, case[4] == "1", "{case:?}");
            judged[usize::from(air)] += 1;
        }
    }
    assert!(judged[0] > 200 && judged[1] > 200, "{judged:?}");
}

const LIMIT: Duration = Duration::from_secs(60);

/// Whether `act`, done by a player idle for more than a minute, keeps them.
fn keeps(mode: GameType, act: impl FnOnce(&mut Game, i32)) -> bool {
    let (mut game, id) = world(mode, &[([1, -60, 0], Block::STONE)]);
    game.rules.player_idle_timeout = 1;
    let watch = &mut game.players.get_mut(&id).unwrap().watch;
    watch.last_action = Instant::now().checked_sub(LIMIT * 2).unwrap();
    act(&mut game, id);
    match tick(&mut game)[..] {
        [] => true,
        ref out => {
            assert_eq!(out, [IDLING]);
            false
        }
    }
}

#[test]
fn what_counts_as_an_action_is_that_of_vanilla() {
    use GameType::{Spectator, Survival};
    let send = |input: Input| {
        move |game: &mut Game, id: i32| {
            game.input(id, input).unwrap();
        }
    };
    assert!(!keeps(Survival, |_, _| {}));
    for input in [
        Input::TickEnd,
        Input::Latency(1),
        Input::Flying(true),
        Input::Loaded,
    ] {
        assert!(!keeps(Survival, send(input)));
    }
    let command = Input::Command(PlayerCommandAction::StartSprinting);
    let chat_command = Input::ChatCommand("list".to_owned());
    let chat = Input::Chat("hi".to_owned());
    for input in [
        Input::Sneak(false),
        command,
        chat_command,
        chat,
        Input::Punch,
        Input::PlaceRecipe {
            container: 0,
            display: -1,
            most: false,
        },
        Input::SignUpdate {
            position: BlockPos { x: 0, y: 0, z: 0 },
            lines: Box::default(),
            front: true,
        },
    ] {
        assert!(keeps(Survival, send(input)));
    }
    // The names written here: a name lost by the server's lists must show.
    for name in [
        "client_command",
        "container_button_click",
        "spectator_action",
    ] {
        let name: &'static str = format!("minecraft:{name}").leak();
        assert!(is_action(name), "{name}");
        let acted = |mode| keeps(mode, send(Input::Unread(name)));
        assert_eq!(
            acted(Survival),
            !name.ends_with("spectator_action"),
            "{name}"
        );
        assert!(acted(Spectator), "{name}");
    }
    // `attack` is read: it counts whatever it aims at, except from a spectator.
    assert!(keeps(Survival, send(Input::Attack(-1))));
    assert!(!keeps(Spectator, send(Input::Attack(-1))));
    // So is `interact`, which counts from a spectator too, once the client has loaded.
    let interact = || Input::Interact {
        target: -1,
        offhand: false,
        location: [0.0; 3],
    };
    assert!(keeps(Survival, send(interact())));
    assert!(keeps(Spectator, send(interact())));
    assert!(!keeps(Survival, |game, id| {
        game.players.get_mut(&id).unwrap().loading = 1;
        game.input(id, interact()).unwrap();
    }));
    assert!(!is_action("minecraft:chat_ack"));
    let loading = |name, expected| {
        let kept = keeps(Survival, |game, id| {
            game.players.get_mut(&id).unwrap().loading = 1;
            game.input(id, Input::Unread(name)).unwrap();
        });
        assert_eq!(kept, expected, "{name}");
    };
    loading("minecraft:spectator_action", false);
    loading("minecraft:container_button_click", true);
    assert!(!keeps(Survival, |game, id| {
        game.players.get_mut(&id).unwrap().client.chat_visibility = ChatVisibility::Hidden;
        game.input(id, Input::Chat("hi".to_owned())).unwrap();
    }));
    // An accepted step counts; not the same position, nor a tiny jitter, nor a rejected step.
    let to = |x: f64| move |game: &mut Game, id: i32| go(game, id, [x, FLOOR, 0.5], true);
    assert!(keeps(Survival, to(0.4)));
    assert!(!keeps(Survival, to(0.5)));
    assert!(!keeps(Survival, to(0.503)));
    assert!(keeps(Survival, to(0.504)));
    assert!(!keeps(Survival, to(1.5)));
}

// `container_click`, `use_item_on` and `use_item` are read: each counts as in vanilla, and
// `set_creative_mode_slot` no more than before.
#[test]
fn a_click_is_always_an_action_and_a_creative_slot_never() {
    for mode in [GameType::Survival, GameType::Spectator] {
        // Even from a client not loaded, and for another window.
        assert!(keeps(mode, |game, id| {
            game.players.get_mut(&id).unwrap().loading = 1;
            let click = Input::Click {
                container: 7,
                slot: 99,
                button: 0,
                input: blazerod_protocol::play::serverbound::ContainerInput::Pickup,
                seen: Default::default(),
            };
            game.input(id, click).unwrap();
        }));
    }
    assert!(!keeps(GameType::Creative, |game, id| {
        game.input(id, Input::CreativeSlot(36, Creative::Set(None)))
            .unwrap();
    }));
}

#[test]
fn using_an_item_counts_once_the_client_has_loaded() {
    // The player is at (0.5, -60, 0.5), eyes 1.62 above the ground.
    let on = |x: i32, cursor: f32| Input::UseItemOn {
        position: BlockPos { x, y: -59, z: 0 },
        face: Direction::Up,
        cursor: [cursor, 1.0, 0.5],
        sequence: 0,
        offhand: false,
    };
    let kept = |loading: u32, input: Input| {
        keeps(GameType::Survival, |game, id| {
            game.players.get_mut(&id).unwrap().loading = loading;
            game.input(id, input).unwrap();
        })
    };
    assert!(kept(
        0,
        Input::UseItem {
            sequence: 0,
            offhand: false,
            rotation: [0.0, 0.0],
        }
    ));
    assert!(!kept(
        1,
        Input::UseItem {
            sequence: 0,
            offhand: false,
            rotation: [0.0, 0.0],
        }
    ));
    assert!(kept(0, on(1, 0.0)));
    assert!(!kept(1, on(1, 0.0)));
    // Out of reach, or a targeted point outside the block.
    assert!(!kept(0, on(9, 0.0)));
    assert!(!kept(0, on(1, 1.6)));
    assert!(!kept(0, on(1, f32::NAN)));
}

/// Whether a player whose only action is selecting this slot is kept.
fn keeps_holding(slot: i16) -> bool {
    keeps(GameType::Survival, |game, id| {
        game.input(id, Input::HeldSlot(slot)).unwrap();
    })
}

#[test]
fn changing_the_held_slot_is_an_action() {
    assert!(keeps_holding(0));
    assert!(keeps_holding(8));
}

#[test]
fn a_slot_outside_the_hotbar_is_no_action() {
    for slot in [9, -1, i16::MIN, i16::MAX] {
        assert!(!keeps_holding(slot), "{slot}");
    }
}

fn act(action: PlayerActionKind) -> Input {
    Input::Action {
        action,
        position: BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    }
}

#[test]
fn any_player_action_counts_once_the_client_has_loaded() {
    use PlayerActionKind::{ReleaseUseItem, SwapItemWithOffhand};
    for mode in [GameType::Survival, GameType::Spectator] {
        for action in [ReleaseUseItem, SwapItemWithOffhand] {
            let kept = keeps(mode, |game, id| {
                game.input(id, act(action)).unwrap();
            });
            assert!(kept, "{mode:?} {action:?}");
        }
    }
    assert!(!keeps(GameType::Survival, |game, id| {
        game.players.get_mut(&id).unwrap().loading = 1;
        game.input(id, act(SwapItemWithOffhand)).unwrap();
    }));
}

#[test]
fn without_a_limit_nobody_is_idle() {
    for minutes in [0, -1] {
        let (mut game, id) = world(GameType::Survival, &[]);
        game.rules.player_idle_timeout = minutes;
        let watch = &mut game.players.get_mut(&id).unwrap().watch;
        watch.last_action = Instant::now().checked_sub(LIMIT * 100).unwrap();
        assert_eq!(tick(&mut game), [""; 0]);
    }
}

#[test]
fn one_who_boards_from_the_air_is_not_kicked_for_floating() {
    let (mut game, id) = world(GameType::Survival, &[]);
    status(&mut game, id, true);
    assert_eq!(tick(&mut game), [""; 0]);
    for y in [10.0, 10.1] {
        go(&mut game, id, [0.5, FLOOR + y, 0.5], false);
        assert_eq!(tick(&mut game), [""; 0]);
    }
    assert!(game.players[&id].watch.floating);
    let line = format!("summon oak_boat 0.5 {} 2.5", FLOOR + 10.0);
    game.run_console(&line, true);
    game.tick();
    let boat = game.boats().iter().next().unwrap().id;
    let used = Input::Interact {
        target: boat,
        offhand: false,
        location: [0.0; 3],
    };
    game.input(id, used).unwrap();
    assert_eq!(game.players[&id].riding(), Some(boat));
    let kicked = (1..=200).any(|_| {
        status(&mut game, id, false);
        !tick(&mut game).is_empty()
    });
    assert!(!kicked);
}
