//! Silverfish: the stone they hide in, the others they call, and what lets them out.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, EntityType, MobEffect};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::effect::Instance;
use crate::game::Input;
use crate::game::tests::{advance, game, join};
use crate::loot::Tool;

fn run(game: &mut Game, line: &str) {
    game.run_console(line, true);
}

/// A game at night with a loaded player of the game mode `mode`, and the cell of their feet.
fn ready(mode: &str) -> (Game, i32, [i32; 3]) {
    let mut game = game();
    // Every draw of the run: the ids of the creatures, from which theirs follow, too.
    game.entities.random = LegacyRandom::new(7);
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    run(&mut game, "time set midnight");
    run(&mut game, &format!("gamemode {mode} @a"));
    let feet = cell(game.players[&player].player.position);
    (game, player, feet)
}

fn plus([x, y, z]: [i32; 3], east: i32, up: i32, south: i32) -> [i32; 3] {
    [x + east, y + up, z + south]
}

fn set(game: &mut Game, at: [i32; 3], block: Block) {
    let state = block.default_state();
    if self::block(game, at) != block {
        assert!(game.chunks.change_block(at, state, UPDATE_ALL));
    }
}

/// Dirt under and around `at`: the ground of the world is stone, which one would hide in.
fn den(game: &mut Game, at: [i32; 3]) {
    for east in -6..=6 {
        for south in -6..=6 {
            set(game, plus(at, east, -1, south), Block::DIRT);
        }
    }
}

fn block(game: &Game, [x, y, z]: [i32; 3]) -> Block {
    game.chunks.block_state(x, y, z).unwrap().block()
}

fn summon(game: &mut Game, kind: &str, [x, y, z]: [i32; 3]) -> i32 {
    run(game, &format!("summon {kind} {x}.5 {y} {z}.5"));
    game.mobs().iter().last().unwrap().id
}

fn silverfish(game: &Game) -> Vec<Mob> {
    let kind = EntityType::SILVERFISH;
    let all = game.mobs();
    let found = all.iter().filter(|mob| mob.species.kind == kind);
    found.cloned().collect()
}

fn ticks(game: &mut Game, count: u32) {
    for _ in 0..count {
        game.tick();
    }
}

/// The ids of the entities which the player saw puff into being.
fn puffs(game: &mut Game, player: i32) -> Vec<i32> {
    let mut found = Vec::new();
    for out in game.take_out(player) {
        let crate::game::Out::Packet(body) = out else {
            continue;
        };
        if let Packet::EntityEvent(event) = Packet::decode(&body).unwrap()
            && event.event == PUFF
        {
            found.push(event.entity_id);
        }
    }
    found
}

#[test]
fn a_summoned_silverfish_is_small_and_frail() {
    let (mut game, _, feet) = ready("creative");
    summon(&mut game, "silverfish", plus(feet, 0, 0, 3));
    let one = &silverfish(&game)[0];
    assert_eq!(one.health, 8.0);
    assert_eq!(one.dimensions(), [0.4, 0.3, 0.13]);
}

#[test]
fn a_spawner_makes_silverfish() {
    let (mut game, _, feet) = ready("creative");
    let [x, y, z] = plus(feet, 0, 0, 4);
    let data = r#"{SpawnData:{entity:{id:"minecraft:silverfish"}},Delay:1s}"#;
    run(&mut game, &format!("setblock {x} {y} {z} spawner{data}"));
    ticks(&mut game, 40);
    assert!(!silverfish(&game).is_empty());
}

#[test]
fn a_hurt_one_wakes_the_others_a_second_later() {
    let (mut game, player, feet) = ready("creative");
    let at = plus(feet, 0, 0, 3);
    den(&mut game, at);
    // Well inside what is searched, whichever way it strolls meanwhile: the limits have
    // their own test. Over the dirt, so that the newcomer has no stone to hide in.
    let hidden = plus(at, -4, 0, 4);
    set(&mut game, hidden, Block::INFESTED_STONE);
    let one = summon(&mut game, "silverfish", at);
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    assert!(game.hurt_mob(one, kind, 1.0, Some(player)));
    ticks(&mut game, 17);
    assert_eq!(block(&game, hidden), Block::INFESTED_STONE);
    ticks(&mut game, 6);
    assert_eq!(block(&game, hidden), Block::AIR);
    assert_eq!(silverfish(&game).len(), 2);
}

#[test]
fn magic_wakes_them_and_a_fall_does_not() {
    for (damage, woken) in [("minecraft:magic", 2), ("minecraft:fall", 1)] {
        let (mut game, _, feet) = ready("creative");
        let at = plus(feet, 0, 0, 3);
        den(&mut game, at);
        let one = summon(&mut game, "silverfish", at);
        set(&mut game, plus(at, 3, 0, 0), Block::INFESTED_COBBLESTONE);
        let kind = DAMAGE_TYPE.registry.id(damage).unwrap();
        assert!(game.hurt_mob(one, kind, 1.0, None));
        ticks(&mut game, 30);
        assert_eq!(silverfish(&game).len(), woken, "{damage}");
    }
}

#[test]
fn the_others_are_looked_for_ten_aside_and_five_up_and_down() {
    for [east, up, south] in [
        [10, 0, 0],
        [-10, 0, 0],
        [0, 0, 10],
        [0, 0, -10],
        [0, 5, 0],
        [0, -5, 0],
        [11, 0, 0],
        [-11, 0, 0],
        [0, 0, 11],
        [0, 0, -11],
        [0, 6, 0],
        [0, -6, 0],
    ] {
        let (mut game, _, feet) = ready("creative");
        // High enough for every way to be air.
        let at = plus(feet, 0, 10, 2);
        let one = summon(&mut game, "silverfish", at);
        let far = plus(at, east, up, south);
        set(&mut game, far, Block::INFESTED_STONE);
        game.silverfish_news(one, News::Wake);
        let within = east.abs() <= 10 && south.abs() <= 10 && up.abs() <= 5;
        let left = block(&game, far) == Block::INFESTED_STONE;
        assert_eq!(left, !within, "{east} {up} {south}");
    }
}

#[test]
fn without_mob_griefing_the_woken_stone_is_only_stone_again() {
    let (mut game, _, feet) = ready("creative");
    run(&mut game, "gamerule mob_griefing false");
    let at = plus(feet, 0, 0, 2);
    let one = summon(&mut game, "silverfish", at);
    let hidden = plus(at, 0, 0, 2);
    let lain = Block::INFESTED_DEEPSLATE.default_state();
    let lain = lain.with_property("axis", "x").unwrap();
    assert!(game.chunks.change_block(hidden, lain, UPDATE_ALL));
    game.silverfish_news(one, News::Wake);
    let [x, y, z] = hidden;
    let back = Block::DEEPSLATE.default_state();
    let back = back.with_property("axis", "x").unwrap();
    assert_eq!(game.chunks.block_state(x, y, z), Some(back));
    assert_eq!(silverfish(&game).len(), 1);
}

#[test]
fn an_idle_one_hides_in_the_stone_around_it() {
    for griefs in [true, false] {
        let (mut game, player, feet) = ready("creative");
        run(&mut game, &format!("gamerule mob_griefing {griefs}"));
        let at = plus(feet, 0, 0, 4);
        let around = SIDES_OF_ONE.map(|side| plus(at, side[0], side[1], side[2]));
        for stone in around {
            set(&mut game, stone, Block::STONE);
        }
        let one = summon(&mut game, "silverfish", at);
        game.take_out(player);
        ticks(&mut game, 300);
        let infested = |&&at: &&[i32; 3]| block(&game, at) == Block::INFESTED_STONE;
        let taken = around.iter().filter(infested).count();
        assert_eq!(taken, usize::from(griefs));
        assert_eq!(silverfish(&game).len(), usize::from(!griefs));
        assert_eq!(puffs(&mut game, player).contains(&one), griefs);
    }
}

const SIDES_OF_ONE: [[i32; 3]; 6] = [
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
    [-1, 0, 0],
    [1, 0, 0],
];

#[test]
fn a_broken_infested_block_lets_one_out() {
    for block in [
        Block::INFESTED_STONE,
        Block::INFESTED_COBBLESTONE,
        Block::INFESTED_STONE_BRICKS,
        Block::INFESTED_MOSSY_STONE_BRICKS,
        Block::INFESTED_CRACKED_STONE_BRICKS,
        Block::INFESTED_CHISELED_STONE_BRICKS,
        Block::INFESTED_DEEPSLATE,
    ] {
        let (mut game, player, feet) = ready("creative");
        let [x, y, z] = plus(feet, 0, 0, 3);
        set(&mut game, [x, y, z], block);
        game.take_out(player);
        run(&mut game, &format!("setblock {x} {y} {z} air destroy"));
        let one = silverfish(&game).pop().unwrap();
        let middle = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
        assert_eq!(one.position, middle);
        assert_eq!(puffs(&mut game, player), [one.id]);
    }
}

#[test]
fn silk_touch_and_the_rule_keep_it_in() {
    let (mut game, _, feet) = ready("creative");
    let [x, y, z] = plus(feet, 0, 0, 3);
    let pos = BlockPos { x, y, z };
    let silk = [("minecraft:silk_touch", 1)];
    let mined = |game: &mut Game, enchantments: &[_], block: Block| {
        let tool = Tool {
            item: blazerod_data::Item::IRON_PICKAXE,
            enchantments,
        };
        let broken = Broken {
            state: block.default_state(),
            cause: Cause::Player(tool),
            correct_tool: true,
            above: None,
            below: None,
        };
        game.infestation(pos, &broken);
        silverfish(game).len()
    };
    assert_eq!(mined(&mut game, &silk, Block::INFESTED_STONE), 0);
    assert_eq!(mined(&mut game, &[], Block::STONE), 0);
    run(&mut game, "gamerule block_drops false");
    assert_eq!(mined(&mut game, &[], Block::INFESTED_STONE), 0);
    run(&mut game, "gamerule block_drops true");
    assert_eq!(mined(&mut game, &[], Block::INFESTED_STONE), 1);
}

#[test]
fn a_blast_lets_one_out() {
    let (mut game, _, feet) = ready("creative");
    let [x, y, z] = plus(feet, 0, 1, 6);
    set(&mut game, [x, y, z], Block::INFESTED_STONE);
    run(
        &mut game,
        &format!("summon tnt {x}.5 {y} {z}.5 {{fuse:1s}}"),
    );
    ticks(&mut game, 3);
    assert_eq!(block(&game, [x, y, z]), Block::AIR);
    assert_eq!(silverfish(&game).len(), 1);
}

#[test]
fn a_hurt_one_calls_the_others() {
    let (mut game, player, feet) = ready("survival");
    let first = summon(&mut game, "silverfish", plus(feet, 0, 0, 3));
    let other = summon(&mut game, "silverfish", plus(feet, 0, 0, 8));
    // A wall, so that the other does not find the player by itself.
    for east in -6..=6 {
        for up in 0..3 {
            set(&mut game, plus(feet, east, up, 6), Block::DIRT);
        }
    }
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    assert!(game.hurt_mob(first, kind, 1.0, Some(player)));
    ticks(&mut game, 3);
    assert!(game.mobs().get(other).unwrap().hunt.called());
}

#[test]
fn what_an_infested_one_lets_out_leaves_from_its_middle() {
    let (mut game, _, feet) = ready("creative");
    let cow = summon(&mut game, "cow", plus(feet, 0, 0, 4));
    game.infested_mob(cow);
    assert!(silverfish(&game).is_empty());
    let mob = game.entities.store.get_mut::<Mob>(cow).unwrap();
    mob.add_effect(MobEffect::INFESTED, Instance::new(20_000, 0));
    let [x, y, z] = mob.position;
    for _ in 0..40 {
        game.infested_mob(cow);
    }
    let found = silverfish(&game);
    assert!(!found.is_empty() && found.len() < 30);
    let height = f64::from(game.mobs().get(cow).unwrap().dimensions()[1]);
    for one in found {
        assert_eq!(one.position, [x, y + height / 2.0, z]);
        let [east, up, south] = one.velocity;
        let speed = (east * east + up * up + south * south).sqrt();
        assert!((speed - 0.3).abs() < 1.0e-3, "{speed}");
    }
}

#[test]
fn hurting_an_infested_creature_lets_silverfish_out() {
    // Creative: none of what comes out bites.
    let (mut game, _, feet) = ready("creative");
    let cow = summon(&mut game, "cow", plus(feet, 0, 0, 12));
    let mob = game.entities.store.get_mut::<Mob>(cow).unwrap();
    mob.add_effect(MobEffect::INFESTED, Instance::new(20_000, 0));
    let kind = DAMAGE_TYPE.registry.id("minecraft:generic").unwrap();
    for _ in 0..60 {
        assert!(game.hurt_mob(cow, kind, 0.05, None));
        ticks(&mut game, 11);
    }
    assert!(!silverfish(&game).is_empty());
}

#[test]
fn hurting_an_infested_player_lets_silverfish_out() {
    let (mut game, player, _) = ready("survival");
    run(&mut game, "effect give @a infested infinite");
    let mut came = 0;
    for _ in 0..60 {
        game.hurt(player, "minecraft:generic", 0.05);
        // Gone at once, so that none of them bites.
        let found = silverfish(&game).into_iter();
        let ids: Vec<i32> = found.map(|mob| mob.id).collect();
        came += ids.len();
        game.remove_entities(&ids);
        ticks(&mut game, 11);
    }
    assert!(came > 0);
}

#[test]
fn one_hurt_in_ten_lets_out_one_or_two_within_a_quarter_turn() {
    let mut counts = [0; 3];
    let (mut left, mut right) = (0.0_f32, 0.0_f32);
    for seed in 0..4000 {
        let turns = let_out(&mut LegacyRandom::new(seed * 7919));
        counts[turns.len()] += 1;
        for turn in turns {
            (left, right) = (left.min(turn), right.max(turn));
        }
    }
    assert!((3500..3700).contains(&counts[0]), "{counts:?}");
    assert!(counts[1] > 150 && counts[2] > 150, "{counts:?}");
    let quarter = std::f32::consts::FRAC_PI_2;
    assert!(left >= -quarter && left < -1.4 && right <= quarter && right > 1.4);
}

#[test]
fn it_leaves_along_the_look_of_its_host() {
    let near = |yaw, pitch, turn, wanted: [f64; 3]| {
        let got = leap(yaw, pitch, turn);
        let off = (0..3).map(|i| (got[i] - wanted[i]).abs());
        assert!(off.fold(0.0, f64::max) < 1.0e-3, "{got:?} {wanted:?}");
    };
    near(0.0, 0.0, 0.0, [0.0, 0.0, 0.3]);
    near(90.0, 0.0, 0.0, [-0.3, 0.0, 0.0]);
    near(0.0, -90.0, 0.0, [0.0, 0.45, 0.0]);
    near(0.0, 90.0, 0.0, [0.0, -0.45, 0.0]);
    near(0.0, 0.0, std::f32::consts::FRAC_PI_2, [0.3, 0.0, 0.0]);
}

#[test]
fn every_host_has_its_infested_block_and_back() {
    let hosts = [Block::STONE, Block::COBBLESTONE, Block::STONE_BRICKS];
    for stone in hosts {
        assert_eq!(host(infested(stone).unwrap()), Some(stone));
    }
    assert_eq!(infested(Block::DIRT), None);
    assert_eq!(host(Block::STONE), None);
}
