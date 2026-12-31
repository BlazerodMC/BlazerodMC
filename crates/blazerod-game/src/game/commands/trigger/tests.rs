use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::command::Offer;
use crate::game::movement::tests::{arrive, world};
use crate::game::{Game, Input, Out};

/// What the console is told, and the number the line gives back.
fn run(game: &mut Game, line: &str) -> (Vec<String>, Option<i32>) {
    let output = game.run_console(line, false);
    (output.lines, output.result)
}

fn told(key: &str, args: &[&str]) -> String {
    format!("System chat: {}", english_message(key, args))
}

/// Runs `line` as `p2`: what it gives back. What is told of a failure after `execute as` is
/// told to nobody, so only the result counts.
fn pull(game: &mut Game, line: &str) -> Option<i32> {
    run(game, &format!("execute as p2 run {line}")).1
}

fn flat() -> (Game, i32) {
    let (mut game, _) = world(GameType::Creative, &[]);
    let id = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    run(&mut game, "scoreboard objectives add t trigger");
    run(&mut game, "scoreboard objectives add d dummy");
    game.take_out(id);
    (game, id)
}

#[test]
fn a_trigger_works_once_each_time_it_is_enabled() {
    let (mut game, _) = flat();
    let enable = "scoreboard players enable p2 t";
    assert_eq!(pull(&mut game, "trigger t"), None);
    // A score which was set is as locked as one which does not exist.
    run(&mut game, "scoreboard players set p2 t 5");
    assert_eq!(pull(&mut game, "trigger t"), None);
    let said = run(&mut game, enable);
    let key = "commands.scoreboard.players.enable.success.single";
    assert_eq!(said, (vec![told(key, &["[t]", "p2"])], Some(1)));
    let again = run(&mut game, enable);
    let failed = told("commands.scoreboard.players.enable.failed", &[]);
    assert_eq!(again, (vec![failed], None));
    assert_eq!(pull(&mut game, "trigger t"), Some(6));
    assert_eq!(pull(&mut game, "trigger t"), None, "locked again");
    run(&mut game, enable);
    assert_eq!(pull(&mut game, "trigger t add -10"), Some(-4));
    run(&mut game, enable);
    assert_eq!(pull(&mut game, "trigger t set 40"), Some(40));
    let score = run(&mut game, "scoreboard players get p2 t").1;
    assert_eq!(score, Some(40));
}

/// The messages of `trigger`, which the player is told.
#[test]
fn a_player_is_told_what_their_trigger_did() {
    let (mut game, id) = flat();
    let typed = |game: &mut Game, line: &str, key: &str| {
        run(game, "scoreboard players enable p2 t");
        game.take_out(id);
        let input = crate::game::Input::ChatCommand(line.to_owned());
        game.input(id, input).unwrap();
        game.tick();
        let out = game.take_out(id);
        let heard = out.iter().any(|out| {
            matches!(out, Out::Packet(body)
                if body.windows(key.len()).any(|w| w == key.as_bytes()))
        });
        assert!(heard, "{line}: {key}");
    };
    typed(&mut game, "trigger t", "commands.trigger.simple.success");
    typed(&mut game, "trigger t add 2", "commands.trigger.add.success");
    typed(&mut game, "trigger t set 2", "commands.trigger.set.success");
    typed(&mut game, "trigger d", "commands.trigger.failed.invalid");
    typed(&mut game, "trigger x", "arguments.objective.notFound");
}

#[test]
fn only_a_player_triggers_and_only_triggers_are_enabled() {
    let (mut game, _) = flat();
    let said = run(&mut game, "trigger t");
    let player = told("permissions.requires.player", &[]);
    assert_eq!(said, (vec![player], None));
    let said = run(&mut game, "scoreboard players enable p2 d");
    let invalid = told("commands.scoreboard.players.enable.invalid", &[]);
    assert_eq!(said, (vec![invalid], None));
    let said = run(&mut game, "scoreboard players enable @a t");
    let key = "commands.scoreboard.players.enable.success.multiple";
    assert_eq!(said, (vec![told(key, &["[t]", "2"])], Some(2)));
}

/// An enabled score which did not exist is one the client hears of.
#[test]
fn enabling_gives_a_score_of_zero_to_who_has_none() {
    let (mut game, id) = flat();
    run(&mut game, "scoreboard objectives setdisplay sidebar t");
    let scores = |game: &mut Game| {
        let out = game.take_out(id);
        let scores = out.iter().filter_map(|out| {
            let Out::Packet(body) = out else { return None };
            match Clientbound::decode(body).unwrap() {
                Clientbound::SetScore(p) => Some(p.score.0),
                _ => None,
            }
        });
        scores.collect::<Vec<_>>()
    };
    game.take_out(id);
    run(&mut game, "scoreboard players enable p2 t");
    assert_eq!(scores(&mut game), [0]);
    run(&mut game, "scoreboard players set p2 t 3");
    assert_eq!(scores(&mut game), [3]);
    run(&mut game, "scoreboard players enable p2 t");
    assert_eq!(
        scores(&mut game),
        [0; 0],
        "one which exists is not sent again"
    );
}

/// The player is offered what they may use now; `enable` every trigger.
#[test]
fn the_server_completes_the_triggers() {
    let (mut game, id) = flat();
    run(&mut game, "scoreboard objectives add u trigger");
    assert_eq!(game.enabled_triggers(id), [""; 0]);
    assert_eq!(game.offered(Offer::AllTriggers), ["t", "u"]);
    run(&mut game, "scoreboard players enable p2 u");
    assert_eq!(game.enabled_triggers(id), ["u"]);
}

/// `/trigger ` is completed for who types it, through the request of the client.
#[test]
fn a_player_who_types_trigger_is_offered_their_own() {
    let (mut game, id) = flat();
    run(&mut game, "scoreboard objectives add u trigger");
    run(&mut game, "scoreboard players enable p2 u");
    game.take_out(id);
    let command = "/trigger ".to_owned();
    let request = Input::Suggest { id: 1, command };
    game.input(id, request).unwrap();
    game.answer_suggestions();
    let told = game.take_out(id);
    let offered = told.iter().find_map(|out| {
        let Out::Packet(body) = out else { return None };
        match Clientbound::decode(body).unwrap() {
            Clientbound::CommandSuggestions(found) => Some(found.suggestions.0),
            _ => None,
        }
    });
    let offered: Vec<String> = offered
        .unwrap()
        .into_iter()
        .map(|one| one.text.0.into_owned())
        .collect();
    assert_eq!(offered, ["u"]);
}

/// A vanilla file may leave the score of a dummy unlocked: it is still not offered.
#[test]
fn an_unlocked_dummy_of_a_world_is_not_offered() {
    let (mut game, id) = flat();
    run(&mut game, "scoreboard players set p2 d 1");
    let mut data = game.take_scoreboard().unwrap();
    let Tag::Compound(all) = &mut data else {
        panic!("{data:?}");
    };
    let Some(Tag::List(scores)) = all.get("PlayerScores") else {
        panic!("no scores");
    };
    let mut scores = scores.clone();
    for score in &mut scores {
        let Tag::Compound(score) = score else {
            panic!("{score:?}");
        };
        score.insert("Locked", Tag::Byte(0));
    }
    all.insert("PlayerScores", Tag::List(scores));
    assert!(game.load_scoreboard(&data));
    assert_eq!(game.enabled_triggers(id), [""; 0]);
}
