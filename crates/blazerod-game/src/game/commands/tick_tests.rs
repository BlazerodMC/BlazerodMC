use blazerod_protocol::play::Clientbound;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::game::Game;
use crate::game::movement::tests::{packets, world};
use crate::game::tests::join;

fn run(game: &mut Game, line: &str) -> (Vec<String>, Option<i32>) {
    let output = game.run_console(line, true);
    (output.lines, output.result)
}

fn said(key: &str, args: &[&str]) -> String {
    format!("System chat: {}", english_message(key, args))
}

fn states(game: &mut Game, id: i32) -> Vec<(f32, bool)> {
    let sent = packets(game, id).into_iter();
    sent.filter_map(|packet| match packet {
        Clientbound::TickingState(state) => Some((state.tick_rate, state.frozen)),
        _ => None,
    })
    .collect()
}

#[test]
fn the_rate_is_set_told_to_everyone_and_to_who_joins() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let id = join(&mut game, 7);
    packets(&mut game, id);
    assert_eq!(game.pace().0.nanos_per_tick, 50_000_000);
    let (told, result) = run(&mut game, "tick rate 12.5");
    assert_eq!(result, Some(12));
    assert_eq!(told, [said("commands.tick.rate.success", &["12.5"])]);
    assert_eq!(states(&mut game, id), [(12.5, false)]);
    let (pace, report) = game.pace();
    assert_eq!((pace.nanos_per_tick, pace.tick_rate), (80_000_000, 12.5));
    assert!(!pace.sprinting && report.is_none());
    let other = join(&mut game, 8);
    assert_eq!(states(&mut game, other), [(12.5, false)]);
    // One step past each end of what is read.
    for line in ["tick rate 0.9", "tick rate 10001"] {
        assert_eq!(run(&mut game, line).1, None, "{line}");
    }
    for line in ["tick rate 1", "tick rate 10000"] {
        assert!(run(&mut game, line).1.is_some(), "{line}");
    }
}

#[test]
fn query_says_how_the_ticks_go() {
    let (mut game, _) = world(GameType::Creative, &[]);
    // Half a tenth is rounded up.
    game.set_tick_times(12_250_000, [10_000_000, 20_000_000, 30_000_000]);
    let (told, result) = run(&mut game, "tick query");
    assert_eq!(result, Some(20));
    let percentiles = ["10.0", "20.0", "30.0", "100"];
    assert_eq!(
        told,
        [
            said("commands.tick.status.running", &[]),
            said(
                "commands.tick.query.rate.running",
                &["20.0", "12.3", "50.0"]
            ),
            said("commands.tick.query.percentiles", &percentiles),
        ]
    );
    // The mean above the time of a tick, and no sooner.
    game.set_tick_times(50_000_000, [0; 3]);
    let running = said("commands.tick.status.running", &[]);
    assert_eq!(run(&mut game, "tick query").0[0], running);
    game.set_tick_times(50_000_001, [0; 3]);
    let lagging = said("commands.tick.status.lagging", &[]);
    assert_eq!(run(&mut game, "tick query").0[0], lagging);
}

#[test]
fn a_sprint_runs_its_ticks_without_waiting_and_reports() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let (told, _) = run(&mut game, "tick sprint 3");
    assert_eq!(told, [said("commands.tick.status.sprinting", &[])]);
    for _ in 0..3 {
        let (pace, report) = game.pace();
        assert_eq!((pace.nanos_per_tick, pace.sprinting), (0, true));
        assert!(report.is_none());
        game.sprinted(2_000_000);
    }
    let (pace, report) = game.pace();
    assert_eq!((pace.nanos_per_tick, pace.sprinting), (50_000_000, false));
    // Three ticks in six milliseconds.
    assert_eq!(report, Some((500, "2.00".to_owned())));
    let told = game.report_sprint((500, "2.00".to_owned()), true).lines;
    let wanted = said("commands.tick.sprint.report", &["500", "2.00"]);
    assert_eq!(told, [wanted]);
    assert_eq!(game.pace().1, None);
}

#[test]
fn a_sprint_is_stopped_or_replaced_by_another() {
    let (mut game, _) = world(GameType::Creative, &[]);
    let failed = said("commands.tick.sprint.stop.fail", &[]);
    assert_eq!(run(&mut game, "tick sprint stop").0, [failed]);
    run(&mut game, "tick sprint 1d");
    let (told, _) = run(&mut game, "tick sprint 5");
    assert_eq!(told[0], said("commands.tick.sprint.stop.success", &[]));
    game.pace();
    game.sprinted(4_000_000);
    let (told, result) = run(&mut game, "tick sprint stop");
    assert_eq!(result, Some(1));
    let report = said("commands.tick.sprint.report", &["250", "4.00"]);
    let stopped = said("commands.tick.sprint.stop.success", &[]);
    assert_eq!(told, [report, stopped]);
    assert!(!game.pace().0.sprinting);
}
