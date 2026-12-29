//! The messages are those of `en_us` for the keys `WeatherCommand` sends.

use crate::game::Game;
use crate::game::tests::game;
use crate::game::weather::WeatherData;
use blazerod_text::english_message;

fn run(game: &mut Game, line: &str) -> Vec<String> {
    let lines = game.run_console(line, true).lines;
    let plain = |line: String| line.trim_start_matches("System chat: ").to_owned();
    lines.into_iter().map(plain).collect()
}

#[test]
fn each_form_sets_the_timers_and_answers_as_vanilla() {
    let mut game = game();
    // Of each: the clear time, the rain and thunder time, raining, thundering.
    for (line, answer, data) in [
        (
            "weather rain 100",
            english_message("commands.weather.set.rain", &[]),
            (0, 100, true, false),
        ),
        (
            "weather thunder 2s",
            english_message("commands.weather.set.thunder", &[]),
            (0, 40, true, true),
        ),
        (
            "weather clear 1d",
            english_message("commands.weather.set.clear", &[]),
            (24_000, 0, false, false),
        ),
    ] {
        assert_eq!(run(&mut game, line), [answer], "{line}");
        let (clear_weather_time, rain_time, raining, thundering) = data;
        let expected = WeatherData {
            clear_weather_time,
            rain_time,
            thunder_time: rain_time,
            raining,
            thundering,
        };
        assert_eq!(game.weather.data, expected, "{line}");
    }
}

#[test]
fn without_a_duration_one_of_the_natural_cycle_is_drawn() {
    let mut game = game();
    for _ in 0..50 {
        run(&mut game, "weather rain");
        let time = game.weather.data.rain_time;
        assert!((12_000..=24_000).contains(&time), "{time}");
        run(&mut game, "weather thunder");
        let time = game.weather.data.thunder_time;
        assert!((3_600..=15_600).contains(&time), "{time}");
        run(&mut game, "weather clear");
        let time = game.weather.data.clear_weather_time;
        assert!((12_000..=180_000).contains(&time), "{time}");
    }
}

#[test]
fn a_duration_is_at_least_a_tick() {
    let mut game = game();
    let answer = run(&mut game, "weather rain 0");
    assert_eq!(
        answer[0],
        english_message("argument.time.tick_count_too_low", &["1", "0"])
    );
    assert_eq!(game.weather.data, WeatherData::default());
}
