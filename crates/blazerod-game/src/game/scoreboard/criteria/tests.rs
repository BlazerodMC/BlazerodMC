//! What the game counts, through the ticks and the deaths of players.

use blazerod_world::save::GameType;

use crate::game::Game;
use crate::game::movement::tests::{arrive, world};

const NAMES: [&str; 9] = [
    "deathCount",
    "playerKillCount",
    "totalKillCount",
    "health",
    "food",
    "air",
    "armor",
    "xp",
    "level",
];

/// An objective for every criterion, named after it, and one survival player, `p2`.
fn scene() -> (Game, i32) {
    let (mut game, _) = world(GameType::Survival, &[]);
    for name in NAMES {
        let line = format!("scoreboard objectives add {name} {name}");
        assert_eq!(game.run_console(&line, false).lines.len(), 1, "{line}");
    }
    let id = arrive(&mut game, GameType::Survival, 2);
    game.tick();
    (game, id)
}

fn score(game: &mut Game, holder: &str, objective: &str) -> Option<i32> {
    let line = format!("scoreboard players get {holder} {objective}");
    game.run_console(&line, false).result
}

#[test]
fn what_a_player_has_is_counted() {
    let (mut game, id) = scene();
    let counted = |game: &mut Game| NAMES.map(|name| score(game, "p2", name));
    let none = [None, None, None];
    let first = counted(&mut game);
    assert_eq!(first[..3], none);
    let fresh = [20, 20, 300, 0, 0, 0].map(Some);
    assert_eq!(first[3..], fresh);

    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.health, player.absorption) = (7.5, 4.0);
    (player.food, player.xp_total, player.xp_level) = (11, 40, 4);
    game.tick();
    // Health is the ceiling of what is there and what absorbs.
    let now = counted(&mut game);
    assert_eq!(now[3..5], [Some(12), Some(11)]);
    assert_eq!(now[7..], [Some(40), Some(4)]);

    // An objective added since waits for the next change.
    game.run_console("scoreboard objectives add late food", false);
    game.tick();
    assert_eq!(score(&mut game, "p2", "late"), None);
    game.players.get_mut(&id).unwrap().player.food = 10;
    game.tick();
    assert_eq!(score(&mut game, "p2", "late"), Some(10));
    // Commands do not write what the game counts.
    let refused = game.run_console("scoreboard players set p2 health 1", false);
    assert_eq!(refused.result, None);
}

#[test]
fn deaths_and_kills_are_counted() {
    let (mut game, id) = scene();
    let other = arrive(&mut game, GameType::Survival, 3);
    game.tick();
    let kill = |game: &mut Game| {
        let playing = game.players.get_mut(&id).unwrap();
        playing.damage.credit = Some((other, 100));
        playing.player.health = 0.0;
        game.die(id);
    };
    kill(&mut game);
    game.tick();
    assert_eq!(score(&mut game, "p2", "deathCount"), Some(1));
    assert_eq!(score(&mut game, "p2", "health"), Some(0));
    assert_eq!(score(&mut game, "p2", "playerKillCount"), None);
    assert_eq!(score(&mut game, "p3", "playerKillCount"), Some(1));
    assert_eq!(score(&mut game, "p3", "totalKillCount"), Some(1));

    // A creature counts among the kills, not among those of players.
    game.run_console("summon cow 0.5 -60 0.5", false);
    let cow = game.mobs().iter().next().unwrap().id;
    let kind = blazerod_data::synced::DAMAGE_TYPE
        .registry
        .id("minecraft:generic_kill");
    game.hurt_mob(cow, kind.unwrap(), f32::MAX, Some(other));
    assert_eq!(score(&mut game, "p3", "totalKillCount"), Some(2));
    assert_eq!(score(&mut game, "p3", "playerKillCount"), Some(1));
}
