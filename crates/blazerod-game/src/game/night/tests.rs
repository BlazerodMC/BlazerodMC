use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::Encode;
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use crate::game::Game;
use crate::game::movement::tests::{arrive, packets};
use crate::game::sleeping::tests::{NIGHT, asleep, bedroom, click};
use crate::game::tests::advance;

/// The keys of the messages above the action bar.
fn overlays(game: &mut Game, id: i32) -> Vec<&'static str> {
    const KEYS: [&str; 3] = [
        "sleep.players_sleeping",
        "sleep.skipping_night",
        "sleep.not_possible",
    ];
    let told = packets(game, id);
    let told = told.iter().filter_map(|packet| match packet {
        Clientbound::SystemChat(chat) if chat.overlay => Some(chat),
        _ => None,
    });
    told.filter_map(|chat| {
        let mut content = Vec::new();
        chat.content.encode(&mut content).unwrap();
        KEYS.into_iter()
            .find(|key| content.windows(key.len()).any(|w| w == key.as_bytes()))
    })
    .collect()
}

fn sleeping(game: &Game, id: i32) -> bool {
    game.players[&id].player.sleeping.is_some()
}

fn ticks(game: &mut Game, count: u32) {
    for _ in 0..count {
        advance(game);
    }
}

#[test]
fn the_night_is_skipped_after_a_hundred_ticks_by_enough_sleepers() {
    let (mut game, id) = asleep(Block::RED_BED);
    ticks(&mut game, 100);
    assert!(sleeping(&game, id));
    assert_eq!(overlays(&mut game, id), ["sleep.skipping_night"]);
    let time = game.time;
    advance(&mut game);
    assert!(!sleeping(&game, id));
    assert_eq!(game.day_time(), 24_000);
    assert_eq!(game.time, time + 1, "the game time runs on");
    assert_eq!(game.players[&id].player.sleep_timer, 101);
    let told = packets(&mut game, id);
    let clock = told.iter().find_map(|packet| match packet {
        Clientbound::SetTime(set) => {
            let clock = set.clocks.0.first()?;
            Some((set.game_time, clock.1.total_ticks.0, clock.1.rate))
        }
        _ => None,
    });
    assert_eq!(clock, Some((time, 24_000, 1.0)));
    // Nothing is told of the waking.
    advance(&mut game);
    assert!(overlays(&mut game, id).is_empty());
}

#[test]
fn the_clock_has_already_moved_when_the_night_is_skipped() {
    for (before, after) in [
        (18_000, 24_000),
        (23_999, 24_000),
        (24_000, 48_000),
        (-24_000, 0),
    ] {
        let (mut game, id) = asleep(Block::RED_BED);
        ticks(&mut game, 100);
        game.set_day_time(before);
        advance(&mut game);
        assert!(!sleeping(&game, id), "{before}");
        assert_eq!(game.day_time(), after, "{before}");
    }
}

#[test]
fn the_dead_who_are_gone_from_the_world_are_not_waited_for() {
    let (mut game, id) = bedroom(Block::RED_BED);
    let other = arrive(&mut game, GameType::Survival, 2);
    assert!(game.hurt(other, "minecraft:generic_kill", 1000.0));
    click(&mut game, id);
    advance(&mut game);
    // The body is still there for twenty ticks.
    assert_eq!(overlays(&mut game, id), ["sleep.players_sleeping"]);
    ticks(&mut game, 25);
    assert_eq!(overlays(&mut game, id), ["sleep.skipping_night"]);
    ticks(&mut game, 80);
    assert!(!sleeping(&game, id));
}

#[test]
fn the_share_of_sleepers_needed_leaves_spectators_out() {
    for (percentage, watching, skips) in [
        (100, GameType::Survival, false),
        (50, GameType::Survival, true),
        (51, GameType::Survival, false),
        (100, GameType::Spectator, true),
        (0, GameType::Survival, true),
    ] {
        let (mut game, id) = bedroom(Block::RED_BED);
        game.set_night_rules(percentage, true);
        let other = arrive(&mut game, watching, 2);
        click(&mut game, id);
        advance(&mut game);
        let expected = if skips {
            "sleep.skipping_night"
        } else {
            "sleep.players_sleeping"
        };
        // Both are told, spectator or not.
        for id in [id, other] {
            assert_eq!(overlays(&mut game, id), [expected], "{percentage}");
        }
        ticks(&mut game, 102);
        assert_eq!(!sleeping(&game, id), skips, "{percentage} {watching:?}");
        assert_eq!(game.day_time() > 24_000, skips, "{percentage} {watching:?}");
    }
}

#[test]
fn above_a_hundred_percent_nights_are_not_skipped_and_the_sleeper_is_told() {
    let (mut game, id) = bedroom(Block::RED_BED);
    game.set_night_rules(101, true);
    click(&mut game, id);
    ticks(&mut game, 102);
    assert!(sleeping(&game, id));
    assert_eq!(overlays(&mut game, id), ["sleep.not_possible"]);
}

#[test]
fn without_advance_time_the_sleepers_wake_in_the_same_night() {
    let (mut game, id) = bedroom(Block::RED_BED);
    game.set_night_rules(100, false);
    click(&mut game, id);
    ticks(&mut game, 102);
    assert!(!sleeping(&game, id));
    assert_eq!(game.day_time(), NIGHT);
}

#[test]
fn the_clocks_of_a_world_are_run_and_written_back() {
    let clock = |time: i64, paused: bool| {
        let mut clock = Compound::new();
        clock.insert("total_ticks", Tag::Long(time));
        if paused {
            clock.insert("paused", Tag::Byte(1));
        }
        Tag::Compound(clock)
    };
    let clocks_and = |overworld, end| {
        let mut clocks = Compound::new();
        clocks.insert("minecraft:overworld", overworld);
        clocks.insert("minecraft:the_end", clock(end, false));
        Tag::Compound(clocks)
    };
    let clocks = |overworld| clocks_and(overworld, 7);
    for (paused, after) in [(false, 5002), (true, 5000)] {
        let (mut game, _) = bedroom(Block::RED_BED);
        assert!(game.load_clocks(&clocks(clock(5000, paused))));
        ticks(&mut game, 2);
        // The other clock runs on its own.
        assert_eq!(game.clocks(), clocks_and(clock(after, paused), 9));
    }
    // A rate which was changed, and what is left of a tick.
    let fast = |time: i64, partial_tick: f32| {
        let Tag::Compound(mut clock) = clock(time, false) else {
            unreachable!()
        };
        clock.insert("partial_tick", Tag::Float(partial_tick));
        clock.insert("rate", Tag::Float(2.5));
        Tag::Compound(clock)
    };
    let (mut game, _) = bedroom(Block::RED_BED);
    assert!(game.load_clocks(&clocks(fast(5000, 0.5))));
    ticks(&mut game, 2);
    assert_eq!(game.clocks(), clocks_and(fast(5005, 0.5), 9));
    let told = game.clock_state(0).1;
    assert_eq!((told.partial_tick, told.rate), (0.5, 2.5));

    let (mut game, _) = bedroom(Block::RED_BED);
    let rate = |rate| {
        let mut entry = Compound::new();
        entry.insert("total_ticks", Tag::Long(1));
        entry.insert("rate", rate);
        clocks(Tag::Compound(entry))
    };
    let refused = [
        Tag::Float(0.0),
        Tag::Float(-1.0),
        Tag::Float(f32::INFINITY),
        Tag::Float(f32::NAN),
        Tag::String("2".into()),
    ];
    for unread in refused
        .into_iter()
        .map(rate)
        .chain([Tag::Int(3), clocks(Tag::Int(3))])
    {
        assert!(!game.load_clocks(&unread));
        assert_eq!(game.day_time(), NIGHT);
    }
}
