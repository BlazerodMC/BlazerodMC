use blazerod_protocol::play::Clientbound as Packet;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use super::*;
use crate::game::Out;
use crate::game::movement::tests::{arrive, world};

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, true).lines
}

fn said(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

/// Level, points towards the next one, total and score.
fn held(game: &Game, id: i32) -> (i32, i32, i32, i32) {
    let player = &game.players[&id].player;
    (
        player.xp_level,
        player.points(),
        player.xp_total,
        player.score,
    )
}

fn joined() -> (Game, i32) {
    world(GameType::Survival, &[])
}

#[test]
fn points_are_given_and_taken_across_levels() {
    let (mut game, id) = joined();
    // Levels 0 and 1 take 7 and 9 points.
    assert_eq!(
        run(&mut game, "xp add p1 18"),
        said(
            "commands.experience.add.points.success.single",
            &["18", "p1"]
        )
    );
    // Two points over, which the floats of vanilla keep just below.
    assert_eq!(held(&game, id), (2, 1, 18, 18));
    run(&mut game, "experience add p1 -5 points");
    assert_eq!(held(&game, id), (1, 5, 13, 13));
    // Nothing is left to take below level zero; the score goes on.
    run(&mut game, "experience add p1 -1000");
    assert_eq!(held(&game, id), (0, 0, 0, -987));
}

#[test]
fn levels_are_added_and_below_zero_everything_goes() {
    let (mut game, id) = joined();
    run(&mut game, "xp add p1 3");
    let done = said(
        "commands.experience.add.levels.success.single",
        &["30", "p1"],
    );
    assert_eq!(run(&mut game, "xp add p1 30 levels"), done);
    assert_eq!(game.players[&id].player.xp_level, 30);
    assert_eq!(game.players[&id].player.xp_total, 3);
    run(&mut game, "xp add p1 -31 levels");
    assert_eq!(held(&game, id), (0, 0, 0, 3));
    run(&mut game, "xp add p1 2147483647 levels");
    run(&mut game, "xp add p1 1 levels");
    assert_eq!(game.players[&id].player.xp_level, i32::MAX);
    run(&mut game, "xp add p1 -2147483648");
    run(&mut game, "xp add p1 2147483647");
    assert!(game.players[&id].player.xp_level > 0);
}

#[test]
fn points_are_set_within_the_level_only() {
    let (mut game, id) = joined();
    let done = said(
        "commands.experience.set.points.success.single",
        &["6", "p1"],
    );
    assert_eq!(run(&mut game, "xp set p1 6"), done);
    assert_eq!(held(&game, id), (0, 6, 0, 0));
    let refused = said("commands.experience.set.points.invalid", &[]);
    assert_eq!(run(&mut game, "xp set p1 7 points"), refused);
    let done = said(
        "commands.experience.set.levels.success.single",
        &["15", "p1"],
    );
    assert_eq!(run(&mut game, "xp set p1 15 levels"), done);
    run(&mut game, "xp set p1 36");
    assert_eq!(held(&game, id), (15, 36, 0, 0));
    assert_eq!(run(&mut game, "xp set p1 37"), refused);
}

#[test]
fn a_query_says_the_points_or_the_levels() {
    let (mut game, _) = joined();
    run(&mut game, "xp add p1 18");
    assert_eq!(
        run(&mut game, "xp query p1 points"),
        said("commands.experience.query.points", &["p1", "1"])
    );
    assert_eq!(
        run(&mut game, "experience query p1 levels"),
        said("commands.experience.query.levels", &["p1", "2"])
    );
}

#[test]
fn several_players_are_counted_and_those_who_cannot_are_not() {
    let (mut game, id) = joined();
    let other = arrive(&mut game, GameType::Survival, 2);
    let both = said(
        "commands.experience.add.points.success.multiple",
        &["7", "2"],
    );
    assert_eq!(run(&mut game, "xp add @a 7"), both);
    run(&mut game, "xp add p2 5 levels");
    // 9 points fit in neither level 1 nor less, but in level 6.
    let done = said(
        "commands.experience.set.points.success.single",
        &["9", "p2"],
    );
    assert_eq!(run(&mut game, "xp set @a 9"), done);
    assert_eq!(game.players[&id].player.points(), 0);
    assert_eq!(game.players[&other].player.points(), 9);
}

#[test]
fn a_fifth_level_given_is_heard() {
    let (mut game, id) = joined();
    // Not in the first five seconds of a player.
    for _ in 0..101 {
        game.tick();
    }
    game.take_out(id);
    run(&mut game, "xp add p1 5 levels");
    game.tick();
    let sent = game.take_out(id);
    let heard = sent.iter().any(|out| {
        let Out::Packet(bytes) = out else {
            return false;
        };
        matches!(Packet::decode(bytes), Ok(Packet::Sound(_)))
    });
    assert!(heard);
}

#[test]
fn a_level_lost_is_not_heard() {
    let (mut game, id) = joined();
    run(&mut game, "xp add p1 6 levels");
    for _ in 0..101 {
        game.tick();
    }
    game.take_out(id);
    run(&mut game, "xp add p1 -1 levels");
    game.tick();
    let sent = game.take_out(id);
    let heard = sent.iter().any(|out| {
        let Out::Packet(bytes) = out else {
            return false;
        };
        matches!(Packet::decode(bytes), Ok(Packet::Sound(_)))
    });
    assert!(!heard);
}

#[test]
fn a_query_is_not_told_to_the_other_operators() {
    let (mut game, id) = joined();
    game.set_command_rules(crate::game::commands::CommandRules {
        operators: [(1, 2)].into_iter().collect(),
        ..Default::default()
    });
    let chats = |game: &mut Game| {
        game.tick();
        let sent = game.take_out(id);
        let chats = sent.iter().filter(|out| {
            let Out::Packet(bytes) = out else {
                return false;
            };
            matches!(Packet::decode(bytes), Ok(Packet::SystemChat(_)))
        });
        chats.count()
    };
    chats(&mut game);
    run(&mut game, "xp query p1 points");
    assert_eq!(chats(&mut game), 0);
    // What changes something is told.
    run(&mut game, "xp add p1 1");
    assert_eq!(chats(&mut game), 1);
}
