//! Whom it looks at, how it flies at them, and its skulls.

use blazerod_data::{Block, EntityType, MobEffect};

use crate::collision::BlockView;
use crate::fireball::Fireball;
use crate::game::mobs::tests::{ready, run};
use crate::game::{Game, Input};
use crate::mob::Mob;
use crate::world_change::UPDATE_ALL;

/// A game on normal with a player who can be hurt, and a wither born already.
fn facing(player_at: &str) -> (Game, i32) {
    let (mut game, player) = ready();
    run(&mut game, "difficulty normal");
    run(&mut game, "gamemode survival @a");
    run(&mut game, &format!("tp @a {player_at}"));
    game.input(player, Input::Loaded).unwrap();
    run(&mut game, "summon wither 4 -60 4");
    (game, player)
}

fn the_wither(game: &Game) -> &Mob {
    let mut mobs = game.mobs().iter();
    mobs.find(|mob| mob.species.kind == EntityType::WITHER)
        .unwrap()
}

fn mob_of(game: &Game, kind: EntityType) -> Option<i32> {
    let mut mobs = game.mobs().iter();
    mobs.find(|mob| mob.species.kind == kind).map(|mob| mob.id)
}

fn skulls(game: &Game) -> Vec<Fireball> {
    let all = game.entities.store.of::<Fireball>();
    let skulls = all
        .iter()
        .filter(|one| one.kind == EntityType::WITHER_SKULL);
    skulls.cloned().collect()
}

/// Ticks until `done`, at most `most` times.
fn until(game: &mut Game, most: i32, done: impl Fn(&Game) -> bool) -> bool {
    (0..most).any(|_| {
        game.tick();
        done(game)
    })
}

#[test]
fn it_looks_at_a_player_flies_over_them_and_its_skulls_wither() {
    let (mut game, player) = facing("14 -60 4");
    let looks = |game: &Game| the_wither(game).wither.heads[0] == player;
    assert!(until(&mut game, 10, looks));
    assert!(until(&mut game, 80, |game| !skulls(game).is_empty()));
    let withered = |game: &Game| {
        let effects = &game.players[&player].player.effects;
        effects.get(MobEffect::WITHER).map(|one| one.amplifier)
    };
    assert!(until(&mut game, 300, |game| withered(game).is_some()));
    assert_eq!(withered(&game), Some(1));
    assert!(game.players[&player].player.health < 20.0);
    // It comes within a few blocks across, and stays above its target.
    let [x, y, _] = the_wither(&game).position;
    assert!((x - 14.0).abs() < 5.0 && y > -57.0, "{x} {y}");
}

#[test]
fn a_creative_player_is_left_alone() {
    let (mut game, _) = ready();
    run(&mut game, "difficulty normal");
    run(&mut game, "summon wither 4 -60 4");
    assert!(!until(&mut game, 120, |game| !skulls(game).is_empty()));
    assert_eq!(the_wither(&game).wither.heads, [0; 3]);
}

#[test]
fn its_side_heads_take_the_living_but_not_the_undead() {
    let (mut game, _) = ready();
    run(&mut game, "difficulty normal");
    run(&mut game, "summon wither 4 -60 4");
    run(&mut game, "summon zombie 8 -60 4 {NoAI:1b}");
    assert!(!until(&mut game, 100, |game| !skulls(game).is_empty()));
    run(&mut game, "summon cow 4 -60 10 {NoAI:1b}");
    let cow = mob_of(&game, EntityType::COW).unwrap();
    assert!(until(&mut game, 100, |game| {
        the_wither(game).wither.heads[1..].contains(&cow)
    }));
    let gone = |game: &Game| mob_of(game, EntityType::COW).is_none();
    assert!(until(&mut game, 300, gone));
}

#[test]
fn a_kill_by_its_skull_gives_it_health_back() {
    let (mut game, _) = ready();
    run(&mut game, "summon wither 4 -50 4 {NoAI:1b}");
    run(&mut game, "summon chicken 8 -60 4 {NoAI:1b,Health:1f}");
    let id = mob_of(&game, EntityType::WITHER).unwrap();
    game.entities.store.get_mut::<Mob>(id).unwrap().health = 100.0;
    game.shoot_wither_skull(id, [8.5, -55.0, 4.5], [0.0, -1.0, 0.0], false);
    assert!(until(&mut game, 60, |game| skulls(game).is_empty()));
    assert_eq!(the_wither(&game).health, 105.0);
}

#[test]
fn only_a_blue_skull_breaks_obsidian_and_neither_hurts_its_owner() {
    for blue in [false, true] {
        let (mut game, _) = ready();
        run(&mut game, "summon wither 4 -60 4 {NoAI:1b}");
        let id = mob_of(&game, EntityType::WITHER).unwrap();
        let floor = [5, -60, 4];
        let obsidian = Block::OBSIDIAN.default_state();
        assert!(game.chunks.change_block(floor, obsidian, UPDATE_ALL));
        game.shoot_wither_skull(id, [5.5, -56.0, 4.5], [0.0, -1.0, 0.0], blue);
        assert!(until(&mut game, 60, |game| skulls(game).is_empty()));
        let [x, y, z] = floor;
        let left = game.chunks.block_state(x, y, z).unwrap().block();
        assert_eq!(left == Block::AIR, blue);
        assert_eq!(the_wither(&game).health, 300.0);
    }
}

#[test]
fn on_hard_a_head_with_nothing_to_shoot_at_shoots_anywhere() {
    let (mut game, _) = ready();
    run(&mut game, "difficulty hard");
    run(&mut game, "summon wither 4 -50 4");
    // Sixteen looks of ten ticks at least go by first.
    assert!(!until(&mut game, 150, |game| !skulls(game).is_empty()));
    assert!(until(&mut game, 250, |game| !skulls(game).is_empty()));
    assert!(skulls(&game)[0].dangerous);
}

#[test]
fn a_blue_skull_is_saved_as_one() {
    let (mut game, _) = ready();
    run(&mut game, "summon wither 4 -50 4 {NoAI:1b}");
    let id = mob_of(&game, EntityType::WITHER).unwrap();
    game.shoot_wither_skull(id, [5.5, -40.0, 4.5], [1.0, 0.0, 0.0], true);
    let saved = skulls(&game)[0].save();
    let read = Fireball::load(99, &saved, 1).unwrap();
    assert!(read.dangerous && read.kind == EntityType::WITHER_SKULL);
}

#[test]
fn no_head_takes_a_ghast() {
    let (mut game, _) = ready();
    run(&mut game, "difficulty normal");
    run(&mut game, "summon wither 4 -50 4");
    run(&mut game, "summon ghast 12 -50 4 {NoAI:1b}");
    assert!(!until(&mut game, 120, |game| !skulls(game).is_empty()));
    assert_eq!(the_wither(&game).wither.heads, [0; 3]);
}

#[test]
fn a_zoglin_which_takes_anything_leaves_a_ghast() {
    let (mut game, _) = ready();
    run(&mut game, "summon zoglin 4 -60 4");
    run(&mut game, "summon ghast 8 -60 4 {NoAI:1b}");
    let wanted = |game: &Game| {
        let mut mobs = game.mobs().iter();
        let zoglin = mobs.find(|mob| mob.species.kind == EntityType::ZOGLIN);
        zoglin.unwrap().hunt.target.is_some()
    };
    assert!(!until(&mut game, 100, wanted));
}
