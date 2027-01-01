//! A shulker in the game: arrows on its shut shell, and getting away when badly hurt.

use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::EntityValue;

use super::tests::{only, ready, run};
use crate::game::{Game, Input, Out};

/// A shulker with `data` on the floor, and an arrow which flies at it.
fn shot(data: &str) -> f32 {
    let (mut game, _) = ready();
    run(&mut game, &format!("summon shulker 2.5 -60 2.5 {data}"));
    run(
        &mut game,
        "summon arrow 2.5 -59.5 -0.5 {Motion:[0.0,0.0,1.5]}",
    );
    for _ in 0..10 {
        game.tick();
    }
    only(&game).health
}

#[test]
fn a_shut_shell_turns_arrows_away_and_an_open_one_does_not() {
    assert_eq!(shot("{NoAI:1b}"), 30.0);
    let open = shot("{NoAI:1b,Peek:100b}");
    assert!(open < 30.0, "{open}");
}

/// The places which a level event 2016 was told to have been left.
fn told(game: &mut Game, player: i32) -> usize {
    let out = game.take_out(player).into_iter();
    out.filter(|out| match out {
        Out::Packet(body) => matches!(
            Clientbound::decode(body),
            Ok(Clientbound::LevelEvent(event)) if event.event == 2016
        ),
        _ => false,
    })
    .count()
}

#[test]
fn one_which_a_tick_hurts_badly_gets_away_and_the_players_are_told() {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    // Stone to hold on to all around, with a cell of cave air to start in.
    run(&mut game, "fill -6 -60 -6 10 -52 10 stone");
    run(&mut game, "fill -5 -59 -5 9 -53 9 cave_air");
    run(
        &mut game,
        "summon shulker 2.5 -59 2.5 {UUID:[I;0,0,0,9],Health:400f,attributes:[{id:\"minecraft:max_health\",base:1000d}]}",
    );
    run(
        &mut game,
        "effect give @e[type=shulker] minecraft:wither 200 5",
    );
    game.take_out(player);
    let from = only(&game).position;
    let mut events = 0;
    for _ in 0..2000 {
        game.tick();
        events += told(&mut game, player);
    }
    assert_ne!(only(&game).position, from);
    assert!(events > 0);
}

#[test]
fn the_face_the_peek_and_the_colour_are_told() {
    let (mut game, _) = ready();
    run(&mut game, "fill 3 -60 2 3 -58 2 stone");
    run(
        &mut game,
        "summon shulker 2.5 -59 2.5 {NoAI:1b,AttachFace:5b,Peek:30b,Color:14b}",
    );
    game.tick();
    let told = super::data(only(&game));
    for wanted in [
        (16, EntityValue::Direction(5)),
        (17, EntityValue::Byte(30)),
        (18, EntityValue::Byte(14)),
    ] {
        assert!(told.contains(&wanted), "{wanted:?}: {told:?}");
    }
}
