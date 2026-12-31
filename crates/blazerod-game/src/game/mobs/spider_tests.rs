//! Spiders: the wall, the leap, the light, the bite and what a hard world gives them.

use blazerod_data::{Block, MobEffect};
use blazerod_nbt::Tag;

use super::*;
use crate::game::Input;
use crate::game::tests::{advance, game, join};
use crate::mob::{CAVE_SPIDER, SPIDER};
use crate::world_change::UPDATE_ALL;

fn run(game: &mut Game, line: &str) {
    game.run_console(line, true);
}

/// A game at `time` with a loaded player in survival.
fn ready(time: &str) -> (Game, i32) {
    let mut game = game();
    // No other creature comes: the blast of a creeper of the night would kill the one watched.
    game.game_rules.values.spawn_mobs = false;
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    run(&mut game, &format!("time set {time}"));
    run(&mut game, "gamemode survival @a");
    (game, player)
}

/// One of `kind`, `south` blocks from the player.
fn summon(game: &mut Game, player: i32, kind: &str, south: f64, data: &str) -> i32 {
    let [x, y, z] = game.players[&player].player.position;
    let line = format!("summon {kind} {x} {y} {} {data}", z + south);
    run(game, line.trim_end());
    game.mobs().iter().last().unwrap().id
}

fn mob(game: &Game, id: i32) -> Mob {
    game.mobs().get(id).unwrap().clone()
}

/// Ticks with the player kept well; the highest the creature got above where it was.
fn watch(game: &mut Game, player: i32, id: i32, ticks: u32) -> f64 {
    let from = mob(game, id).position[1];
    let mut most = 0.0_f64;
    for _ in 0..ticks {
        game.tick();
        game.players.get_mut(&player).unwrap().player.health = 20.0;
        most = most.max(mob(game, id).position[1] - from);
    }
    most
}

#[test]
fn a_spider_climbs_the_wall_between_it_and_its_target() {
    let (mut game, player) = ready("midnight");
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    for east in -24..=24 {
        for up in 0..3 {
            let pos = [x + east, y + up, z + 4];
            game.chunks
                .change_block(pos, Block::STONE.default_state(), UPDATE_ALL);
        }
    }
    let id = summon(&mut game, player, "spider", 7.0, "");
    // The wall hides the player: it is given as the one who hurt it.
    game.entities
        .store
        .get_mut::<Mob>(id)
        .unwrap()
        .hurt_by(player);
    let mut shown = false;
    let mut highest = 0.0_f64;
    for _ in 0..200 {
        highest = highest.max(watch(&mut game, player, id, 1) + mob(&game, id).position[1]);
        let spider = mob(&game, id);
        shown |= spider.climbing && data(&spider).iter().any(|field| field.0 == CLIMBING);
    }
    assert!(shown, "never climbing: {:?}", mob(&game, id).position);
    assert!(mob(&game, id).position[2] < f64::from(z + 4), "{highest}");
}

/// It walks to the middle of the two cells it takes, so through a gap of two it brushes neither
/// side, which would have it climb.
#[test]
fn a_spider_walks_through_a_gap_of_two_without_climbing() {
    let (mut game, player) = ready("midnight");
    let [x, y, z] = game.players[&player]
        .player
        .position
        .map(|c| c.floor() as i32);
    for east in (-24..=24).filter(|east| !(0..=1).contains(east)) {
        for up in 0..3 {
            let pos = [x + east, y + up, z + 4];
            game.chunks
                .change_block(pos, Block::STONE.default_state(), UPDATE_ALL);
        }
    }
    // Player and spider face the gap: a way at a slant could clip a corner of it.
    game.players.get_mut(&player).unwrap().player.position[0] = f64::from(x) + 0.9;
    let id = summon(&mut game, player, "spider", 8.0, "");
    // Hurt and on the ground from the start: it goes for the player before it can stroll off,
    // and by a way, which in the air is not looked for.
    let spider = game.entities.store.get_mut::<Mob>(id).unwrap();
    spider.on_ground = true;
    spider.hurt_by(player);
    for _ in 0..200 {
        watch(&mut game, player, id, 1);
        let spider = mob(&game, id);
        assert!(!spider.climbing, "{:?}", spider.position);
        if spider.position[2] < f64::from(z + 3) {
            return;
        }
    }
    panic!("never through: {:?}", mob(&game, id).position);
}

#[test]
fn a_spider_leaps_at_a_target_a_few_blocks_away() {
    let (mut game, player) = ready("midnight");
    // One chance in three each time it is asked, and it soon walks too near to be: one spider
    // may well never leap, one of many does.
    let leapt = (0..40).any(|_| {
        let id = summon(&mut game, player, "spider", 3.5, "");
        let high = watch(&mut game, player, id, 60);
        run(&mut game, "kill @e[type=spider]");
        high > 0.3
    });
    assert!(leapt);
}

#[test]
fn a_spider_leaves_a_player_alone_in_the_light() {
    let (mut game, player) = ready("noon");
    let id = summon(&mut game, player, "spider", 8.0, "{PersistenceRequired:1b}");
    watch(&mut game, player, id, 100);
    assert_eq!(mob(&game, id).hunt.target, None);
    // Hit, it turns on the one who did it, and keeps at it in the light. A fresh one: the first
    // may have strolled beyond its follow range, where a blow is soon forgotten.
    run(&mut game, "kill @e[type=spider]");
    let id = summon(&mut game, player, "spider", 8.0, "{PersistenceRequired:1b}");
    game.entities
        .store
        .get_mut::<Mob>(id)
        .unwrap()
        .hurt_by(player);
    watch(&mut game, player, id, 2);
    assert_eq!(mob(&game, id).hunt.target, Some(player));
    // The light stops its blows now and then, one asking in a hundred: for the second which
    // the goal then waits, longer if it is in a leap or stopped again, and then it comes back.
    let (mut resting, mut longest) = (0, 0);
    let back = (0..3000).any(|_| {
        watch(&mut game, player, id, 1);
        let rests = !mob(&game, id).hunt.aggressive;
        resting = if rests { resting + 1 } else { 0 };
        longest = longest.max(resting);
        longest >= 15 && !rests
    });
    assert!(back && longest < 100, "{back} {longest}");
    assert_eq!(mob(&game, id).hunt.target, Some(player));
}

#[test]
fn a_spider_which_found_a_player_in_the_dark_lets_go_in_the_light() {
    let (mut game, player) = ready("midnight");
    // Kept from despawning: with no target it may stroll beyond 32 blocks in the noon which
    // follows.
    let id = summon(&mut game, player, "spider", 8.0, "{PersistenceRequired:1b}");
    watch(&mut game, player, id, 200);
    assert_eq!(mob(&game, id).hunt.target, Some(player));
    run(&mut game, "time set noon");
    watch(&mut game, player, id, 1500);
    assert_eq!(mob(&game, id).hunt.target, None);
}

#[test]
fn a_spider_goes_for_a_player_in_the_dark() {
    let (mut game, player) = ready("midnight");
    let id = summon(&mut game, player, "spider", 8.0, "");
    watch(&mut game, player, id, 200);
    assert_eq!(mob(&game, id).hunt.target, Some(player));
}

/// `Effect.duration` of the poison one bite of a cave spider leaves.
fn bitten(difficulty: &str) -> Option<i32> {
    let (mut game, player) = ready("midnight");
    let id = summon(&mut game, player, "cave_spider", 1.0, "{NoAI:1b}");
    run(&mut game, &format!("difficulty {difficulty}"));
    let spider = game.entities.store.get_mut::<Mob>(id).unwrap();
    spider.hunt.blow = Some(player);
    game.mob_attacks();
    let effects = &game.players[&player].player.effects;
    effects.get(MobEffect::POISON).map(|held| held.duration)
}

#[test]
fn the_bite_of_a_cave_spider_poisons_by_the_difficulty() {
    assert_eq!(bitten("easy"), None);
    assert_eq!(bitten("normal"), Some(140));
    assert_eq!(bitten("hard"), Some(300));
}

#[test]
fn spiders_are_what_vanillas_are() {
    let (mut game, player) = ready("midnight");
    let spider = summon(&mut game, player, "spider", 5.0, "{NoAI:1b}");
    let cave = summon(&mut game, player, "cave_spider", 7.0, "{NoAI:1b}");
    run(&mut game, "effect give @e[type=spider] minecraft:poison");
    let [spider, cave] = [spider, cave].map(|id| mob(&game, id));
    assert_eq!((spider.health, cave.health), (16.0, 12.0));
    assert!(spider.effects.is_empty());
    // Summoned with a tag, nothing is drawn: these two are made as in the wild.
    let at = game.players[&player].player.position;
    let drawn = [&SPIDER, &CAVE_SPIDER].map(|species| game.new_mob(species, at));
    let name = format!("{:?}", Tag::String("minecraft:random_spawn_bonus".into()));
    let bonus = |mob: &Mob| format!("{:?}", mob.save().get("attributes")).contains(&name);
    assert!(bonus(&drawn[0]) && !bonus(&drawn[1]));
}

#[test]
fn the_spiders_of_a_pack_share_the_effect_of_a_hard_world() {
    let (mut game, player) = ready("midnight");
    let at = game.players[&player].player.position;
    let mut packs_with = |difficulty: &str| {
        run(&mut game, &format!("difficulty {difficulty}"));
        game.set_day_time(24_000 * 64);
        let mut with = 0;
        for _ in 0..200 {
            let mut pack = Pack::default();
            let held = [0; 3].map(|_| {
                let spider = game.new_mob_of_pack(&SPIDER, at, 0, &mut pack);
                let effects = [
                    MobEffect::SPEED,
                    MobEffect::STRENGTH,
                    MobEffect::REGENERATION,
                    MobEffect::INVISIBILITY,
                ];
                effects.map(|effect| spider.effects.get(effect).is_some())
            });
            assert!(held[0] == held[1] && held[1] == held[2]);
            with += u32::from(held[0].contains(&true));
        }
        with
    };
    assert_eq!(packs_with("normal"), 0);
    assert!(packs_with("hard") > 0);
    let cave = game.new_mob(&CAVE_SPIDER, at);
    assert!(cave.effects.is_empty());
}
