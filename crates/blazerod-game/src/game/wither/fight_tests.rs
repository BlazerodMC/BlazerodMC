//! Whom it looks at, how it flies at them, and its skulls.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, EntityType, Item, MobEffect};

use crate::arrow::Arrow;
use crate::collision::BlockView;
use crate::fireball::Fireball;
use crate::game::mobs::tests::{ready, run};
use crate::game::{Game, Input};
use crate::inventory::Stack;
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
fn a_hit_makes_it_break_what_stands_around_it_but_not_bedrock() {
    for griefing in [true, false] {
        let (mut game, player) = ready();
        run(&mut game, &format!("gamerule mob_griefing {griefing}"));
        run(&mut game, "summon wither 4.5 -60 4.5 {NoAI:0b}");
        let stone = Block::STONE.default_state();
        let [beside, high, immune] = [[5, -60, 4], [3, -57, 5], [4, -60, 3]];
        assert!(game.chunks.change_block(beside, stone, UPDATE_ALL));
        assert!(game.chunks.change_block(high, stone, UPDATE_ALL));
        let bedrock = Block::BEDROCK.default_state();
        assert!(game.chunks.change_block(immune, bedrock, UPDATE_ALL));
        let there =
            |game: &Game, [x, y, z]: [i32; 3]| game.chunks.block_state(x, y, z).unwrap().block();
        let id = mob_of(&game, EntityType::WITHER).unwrap();
        assert!(!until(&mut game, 30, |game| there(game, beside) == Block::AIR));
        game.hurt_mob(
            id,
            DAMAGE_TYPE.registry.id("minecraft:generic").unwrap(),
            1.0,
            Some(player),
        );
        let gone = griefing;
        assert_eq!(
            until(&mut game, 25, |game| there(game, beside) == Block::AIR),
            gone
        );
        assert_eq!(there(&game, high) == Block::AIR, gone);
        assert_eq!(there(&game, immune), Block::BEDROCK);
        // What they drop comes with the next tick.
        game.tick();
        let items = game.items().iter();
        let stones = items.filter(|item| item.stack.kind.item == Item::COBBLESTONE);
        assert_eq!(stones.count() > 0, gone);
    }
}

#[test]
fn arrows_glance_off_it_under_half_of_its_health() {
    let (mut game, _) = ready();
    run(&mut game, "summon wither 4 -50 4 {NoAI:1b}");
    let id = mob_of(&game, EntityType::WITHER).unwrap();
    let arrow = Stack::plain(Item::ARROW, 1);
    let arrow = Arrow::new(900, 900, [4.0, -40.0, 4.0], arrow);
    game.add_entity(arrow);
    let kind = DAMAGE_TYPE.registry.id("minecraft:arrow").unwrap();
    for (health, hurt) in [(151.0, true), (150.0, false)] {
        let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
        mob.health = health;
        let direct = Some((900, [0.0, -1.0, 0.0]));
        assert_eq!(game.hurt_mob_by(id, kind, 5.0, None, direct), hurt);
        // Past the cooldown of the hit.
        until(&mut game, 25, |_| false);
    }
}

#[test]
fn its_death_leaves_a_nether_star_which_stays_long() {
    let (mut game, _) = ready();
    run(&mut game, "summon wither 4 -60 4 {NoAI:1b}");
    run(&mut game, "kill @e[type=wither]");
    let mut items = game.items().iter();
    let star = items.find(|item| item.stack.kind.item == Item::NETHER_STAR);
    assert!(star.unwrap().age < -5900);
}

/// Whether a rose stands at `at` or lies as an item.
fn roses(game: &Game, [x, y, z]: [i32; 3]) -> (bool, usize) {
    let planted = game.chunks.block_state(x, y, z).unwrap().block() == Block::WITHER_ROSE;
    let items = game.items().iter();
    let dropped = items.filter(|item| item.stack.kind.item == Item::WITHER_ROSE);
    (planted, dropped.count())
}

/// The cell of the feet at `at`, with grass put under it.
fn lawn(game: &mut Game, at: [f64; 3]) -> [i32; 3] {
    let cell @ [x, y, z] = at.map(|c| c.floor() as i32);
    let grass = Block::GRASS_BLOCK.default_state();
    assert!(game.chunks.change_block([x, y - 1, z], grass, UPDATE_ALL));
    cell
}

#[test]
fn what_its_skull_leaves_to_die_of_withering_leaves_a_rose() {
    for griefing in [true, false] {
        let (mut game, _) = ready();
        run(&mut game, "difficulty normal");
        run(&mut game, &format!("gamerule mob_griefing {griefing}"));
        run(&mut game, "summon wither 4 -50 4 {NoAI:1b}");
        run(
            &mut game,
            "summon cow 8.5 -60 4.5 {NoAI:1b,Health:40f,\
             attributes:[{id:\"minecraft:max_health\",base:40}]}",
        );
        let id = mob_of(&game, EntityType::WITHER).unwrap();
        let cow = mob_of(&game, EntityType::COW).unwrap();
        game.shoot_wither_skull(id, [8.5, -57.0, 4.5], [0.0, -1.0, 0.0], false);
        assert!(until(&mut game, 60, |game| skulls(game).is_empty()));
        let them = game.mobs().get(cow).unwrap();
        let withered = them.effects.get(MobEffect::WITHER);
        assert_eq!(withered.map(|one| one.amplifier), Some(1));
        let at = them.position;
        game.entities.store.get_mut::<Mob>(cow).unwrap().health = 1.0;
        let cell = lawn(&mut game, at);
        let dead = |game: &Game| game.mobs().get(cow).is_none_or(|cow| cow.health <= 0.0);
        assert!(until(&mut game, 60, dead));
        assert_eq!(roses(&game, cell), (griefing, usize::from(!griefing)));
    }
}

#[test]
fn a_player_it_hurt_last_takes_the_rose_from_its_kill() {
    for (hurt_by_player, rose) in [(false, true), (true, false)] {
        let (mut game, player) = ready();
        run(&mut game, "setblock 8 -61 4 minecraft:grass_block");
        run(&mut game, "summon wither 4 -50 4 {NoAI:1b}");
        run(&mut game, "summon cow 8.5 -60 4.5 {NoAI:1b}");
        let id = mob_of(&game, EntityType::WITHER).unwrap();
        let cow = mob_of(&game, EntityType::COW).unwrap();
        let generic = DAMAGE_TYPE.registry.id("minecraft:generic").unwrap();
        if hurt_by_player {
            assert!(game.hurt_mob(cow, generic, 1.0, Some(player)));
        }
        let direct = Some((id, [0.0; 3]));
        assert!(game.hurt_mob_by(cow, generic, 20.0, None, direct));
        assert_eq!(roses(&game, [8, -60, 4]).0, rose);
    }
}

#[test]
fn a_player_left_to_die_of_its_withering_leaves_a_rose() {
    let (mut game, player) = facing("8.5 -60 4.5");
    // Else what it eats keeps it up against the withering.
    run(&mut game, "gamerule natural_health_regeneration false");
    let withered = |game: &Game| {
        let effects = &game.players[&player].player.effects;
        effects.get(MobEffect::WITHER).is_some()
    };
    assert!(until(&mut game, 300, withered));
    // No other skull comes, and the flower has its ground.
    let id = mob_of(&game, EntityType::WITHER).unwrap();
    game.entities.store.get_mut::<Mob>(id).unwrap().no_ai = true;
    let left: Vec<i32> = skulls(&game).iter().map(|skull| skull.id).collect();
    game.remove_entities(&left);
    let at = game.players[&player].player.position;
    let cell = lawn(&mut game, at);
    let [x, y, z] = cell;
    let air = Block::AIR.default_state();
    game.chunks.change_block([x, y, z], air, UPDATE_ALL);
    game.players.get_mut(&player).unwrap().player.health = 1.0;
    let dead = |game: &Game| game.players[&player].player.health <= 0.0;
    assert!(until(&mut game, 60, dead));
    assert_eq!(roses(&game, cell), (true, 0));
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
