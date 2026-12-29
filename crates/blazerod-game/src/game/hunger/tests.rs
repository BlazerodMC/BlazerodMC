use blazerod_data::Block;
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::{PlayerActionKind as Kind, PlayerCommandAction};
use blazerod_world::save::GameType;

use super::*;
use crate::entity_data::{SPRINT, SWIMMING};
use crate::game::Input;
use crate::game::breaking::tests::{AT, dig, hold, mine};
use crate::game::movement::tests::{FLOOR, SPAWN, advance, go, packets, world};
use crate::player::{JoinRules, Player};

fn player(game: &mut Game, id: i32) -> &mut Player {
    &mut game.players.get_mut(&id).unwrap().player
}

fn exhaustion(game: &Game, id: i32) -> f32 {
    game.players[&id].player.exhaustion
}

/// Ticks, returning the `set_health` sent meanwhile as health, food and saturation.
fn ticks(game: &mut Game, id: i32, count: usize) -> Vec<(f32, i32, f32)> {
    let mut sent = Vec::new();
    for _ in 0..count {
        advance(game, &[]);
        sent.extend(packets(game, id).into_iter().filter_map(|p| match p {
            Clientbound::SetHealth(h) => Some((h.health, h.food.0, h.saturation)),
            _ => None,
        }));
    }
    sent
}

fn difficulty(name: &str) -> Difficulty {
    match name {
        "peaceful" => Difficulty::Peaceful,
        "easy" => Difficulty::Easy,
        "normal" => Difficulty::Normal,
        _ => Difficulty::Hard,
    }
}

#[test]
fn the_food_and_the_healing_are_vanillas_tick_for_tick() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let player = player(&mut game, id);
    let (mut level, mut natural, mut tick) = (Difficulty::Normal, true, 0);
    let mut checked = 0;
    for line in include_str!("food.txt").lines() {
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(' ').collect();
        let float = |i: usize| fields[i].parse::<f32>().unwrap();
        let int = |i: usize| fields[i].parse::<i32>().unwrap();
        if fields[0] == "new" {
            (player.food, player.saturation) = (int(1), float(2));
            (player.exhaustion, player.food_timer) = (float(3), int(4));
            player.health = float(5);
            level = difficulty(fields[6]);
            natural = fields[7].parse().unwrap();
            tick = 0;
            continue;
        }
        tick += 1;
        player.exhaust(float(0));
        player.regenerate(tick, level, natural);
        if player.tick_food(level, natural) {
            player.health = (player.health - 1.0).max(0.0);
        }
        let state = (player.food, player.saturation, player.exhaustion);
        assert_eq!(state, (int(1), float(2), float(3)), "{checked}: {line}");
        let healing = (player.food_timer, player.health);
        assert_eq!(healing, (int(4), float(5)), "{checked}: {line}");
        checked += 1;
    }
    assert_eq!(checked, 6000);
}

#[test]
fn the_exhaustion_of_a_movement_is_vanillas() {
    let ladder = [0, FLOOR as i32, 0];
    let (mut game, id) = world(GameType::Survival, &[(ladder, Block::LADDER)]);
    let mut checked = 0;
    for line in include_str!("moves.txt").lines() {
        if line.starts_with('#') {
            continue;
        }
        let mut fields = line.split(' ');
        let mut next = || fields.next().unwrap();
        let flags: u8 = next().parse().unwrap();
        let moved = [(); 3].map(|()| next().parse::<f64>().unwrap());
        let wanted: f32 = next().parse().unwrap();
        let chunks = &game.chunks;
        let playing = game.players.get_mut(&id).unwrap();
        let flag = |bit| flags & bit != 0;
        playing.body.data.set_flag(SWIMMING, flag(1));
        (playing.body.wet.eyes, playing.body.wet.water) = (flag(2), flag(4));
        // On the ladder, or one block beside it.
        playing.player.position = [if flag(8) { 0.5 } else { 2.5 }, FLOOR, 0.5];
        playing.player.on_ground = flag(16);
        playing.body.data.set_flag(SPRINT, flag(32));
        playing.player.exhaustion = 0.0;
        playing.exhaust_by_distance(chunks, moved);
        assert_eq!(playing.player.exhaustion, wanted, "{line}");
        checked += 1;
    }
    assert_eq!(checked, 500);
}

#[test]
fn a_jump_and_a_sprint_exhaust_and_a_walk_does_not() {
    for (sprinting, wanted) in [(false, [0.05, 0.0]), (true, [0.2, 0.1])] {
        let (mut game, id) = world(GameType::Survival, &[]);
        go(&mut game, id, SPAWN, true);
        if sprinting {
            let command = Input::Command(PlayerCommandAction::StartSprinting);
            game.input(id, command).unwrap();
        }
        go(&mut game, id, [0.5, FLOOR + 0.42, 0.5], false);
        assert_eq!(exhaustion(&game, id), wanted[0]);
        go(&mut game, id, SPAWN, true);
        player(&mut game, id).exhaustion = 0.0;
        advance(&mut game, &[]);
        go(&mut game, id, [1.5, FLOOR, 0.5], true);
        assert!((exhaustion(&game, id) - wanted[1]).abs() < 1.0e-6);
    }
}

#[test]
fn a_refused_movement_costs_no_distance() {
    let (mut game, id) = world(GameType::Survival, &[]);
    go(&mut game, id, SPAWN, true);
    let command = Input::Command(PlayerCommandAction::StartSprinting);
    game.input(id, command).unwrap();
    go(&mut game, id, [90.0, FLOOR, 0.5], true);
    assert_eq!(exhaustion(&game, id), 0.0);
}

#[test]
fn breaking_a_block_one_can_harvest_exhausts() {
    for (block, tool, wanted) in [
        (Block::DIRT, None, 0.005),
        (Block::STONE, None, 0.0),
        (Block::STONE, Some("minecraft:diamond_pickaxe"), 0.005),
    ] {
        let (mut game, miner, _) = mine(GameType::Survival, block);
        if let Some(tool) = tool {
            hold(&mut game, miner, 0, tool, None);
        }
        dig(&mut game, miner, Kind::StartDestroyBlock, AT, 1);
        for _ in 0..200 {
            game.tick();
        }
        dig(&mut game, miner, Kind::StopDestroyBlock, AT, 2);
        for _ in 0..200 {
            game.tick();
        }
        assert_eq!(game.state_at(AT).block(), Block::AIR, "{block:?}");
        assert_eq!(exhaustion(&game, miner), wanted, "{block:?} {tool:?}");
    }
}

#[test]
fn damage_exhausts_as_its_type_says_and_nothing_tires_who_cannot_be_hurt() {
    for (kind, wanted) in [("minecraft:cactus", 0.1), ("minecraft:fall", 0.0)] {
        let (mut game, id) = world(GameType::Survival, &[]);
        assert!(game.hurt(id, kind, 1.0));
        assert_eq!(exhaustion(&game, id), wanted, "{kind}");
    }
    let (mut game, id) = world(GameType::Creative, &[]);
    go(&mut game, id, SPAWN, true);
    go(&mut game, id, [0.5, FLOOR + 0.42, 0.5], false);
    assert_eq!(exhaustion(&game, id), 0.0);
}

#[test]
fn the_client_is_told_of_food_and_of_saturation_running_out() {
    let (mut game, id) = world(GameType::Survival, &[]);
    ticks(&mut game, id, 1);
    player(&mut game, id).saturation = 2.0;
    player(&mut game, id).exhaustion = 4.5;
    // A point of saturation gone, but some left: nothing to say.
    assert_eq!(ticks(&mut game, id, 1), []);
    player(&mut game, id).exhaustion = 4.5;
    assert_eq!(ticks(&mut game, id, 1), [(20.0, 20, 0.0)]);
    player(&mut game, id).exhaustion = 4.5;
    assert_eq!(ticks(&mut game, id, 1), [(20.0, 19, 0.0)]);
}

#[test]
fn a_hurt_player_heals_and_the_others_see_it() {
    let (mut game, id) = world(GameType::Survival, &[]);
    player(&mut game, id).health = 10.0;
    ticks(&mut game, id, 10);
    let health = game.players[&id].player.health;
    assert_eq!(health, 10.0 + 5.0 / 6.0);
    let data = &mut game.players.get_mut(&id).unwrap().body.data;
    let changes = data.take_changes();
    assert!(changes.contains(&(HEALTH, EntityValue::Float(health))));
    // Not without the game rule.
    game.set_natural_regeneration(false);
    ticks(&mut game, id, 100);
    assert_eq!(game.players[&id].player.health, health);
}

#[test]
fn starving_stops_where_the_difficulty_says() {
    for (level, left) in [
        (Difficulty::Easy, 10.0),
        (Difficulty::Normal, 1.0),
        (Difficulty::Hard, 0.0),
    ] {
        let (mut game, id) = world(GameType::Survival, &[]);
        game.rules.difficulty = level;
        (player(&mut game, id).food, player(&mut game, id).saturation) = (0, 0.0);
        ticks(&mut game, id, 80 * 22);
        assert_eq!(game.players[&id].player.health, left, "{level:?}");
    }
}

#[test]
fn the_dead_neither_heal_nor_starve() {
    let (mut game, id) = world(GameType::Survival, &[]);
    assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
    ticks(&mut game, id, 200);
    assert_eq!(game.players[&id].player.health, 0.0);
    (player(&mut game, id).food, player(&mut game, id).saturation) = (0, 0.0);
    game.rules.difficulty = Difficulty::Hard;
    ticks(&mut game, id, 100);
    assert_eq!(game.players[&id].player.health, 0.0);
}

#[test]
fn a_sprint_on_an_empty_stomach_is_the_clients_business() {
    let (mut game, id) = world(GameType::Survival, &[]);
    player(&mut game, id).food = 3;
    let command = Input::Command(PlayerCommandAction::StartSprinting);
    game.input(id, command).unwrap();
    ticks(&mut game, id, 1);
    assert!(game.players[&id].body.data.flag(SPRINT));
}

#[test]
fn eating_is_bounded_by_the_food() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let player = player(&mut game, id);
    (player.food, player.saturation) = (10, 1.0);
    player.eat(4, 30.0);
    assert_eq!((player.food, player.saturation), (14, 14.0));
    player.eat(100, 1.0);
    assert_eq!((player.food, player.saturation), (20, 15.0));
    player.eat(i32::MIN, f32::INFINITY);
    assert_eq!((player.food, player.saturation), (0, 0.0));
    player.exhaust(100.0);
    assert_eq!(player.exhaustion, 40.0);
}

fn read(entries: &[(&str, Tag)]) -> Player {
    let mut data = blazerod_nbt::Compound::new();
    for (key, value) in entries {
        data.insert(*key, value.clone());
    }
    let spawn = blazerod_world::save::Spawn::default();
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &spawn,
        random_yaw: 0.0,
    };
    Player::join(Some(data), &rules, |_, _| SPAWN).unwrap()
}

#[test]
fn the_food_is_saved_and_read_back_whatever_its_values() {
    let saved = read(&[
        ("foodLevel", Tag::Int(7)),
        ("foodSaturationLevel", Tag::Float(2.5)),
        ("foodExhaustionLevel", Tag::Float(1.5)),
        ("foodTickTimer", Tag::Int(33)),
    ]);
    let back = saved.save(1);
    assert_eq!(back.get("foodLevel"), Some(&Tag::Int(7)));
    assert_eq!(back.get("foodSaturationLevel"), Some(&Tag::Float(2.5)));
    assert_eq!(back.get("foodExhaustionLevel"), Some(&Tag::Float(1.5)));
    assert_eq!(back.get("foodTickTimer"), Some(&Tag::Int(33)));
    for (food, value, timer) in [
        (i32::MIN, f32::NAN, i32::MAX),
        (i32::MAX, f32::INFINITY, i32::MIN),
        (-5, f32::NEG_INFINITY, -1),
    ] {
        let mut hostile = read(&[
            ("foodLevel", Tag::Int(food)),
            ("foodSaturationLevel", Tag::Float(value)),
            ("foodExhaustionLevel", Tag::Float(value)),
            ("foodTickTimer", Tag::Int(timer)),
            ("Health", Tag::Float(5.0)),
        ]);
        for level in [Difficulty::Peaceful, Difficulty::Hard] {
            for tick in 0..200 {
                hostile.exhaust(1.0);
                hostile.regenerate(tick, level, true);
                hostile.tick_food(level, true);
            }
        }
        hostile.eat(1, 1.0);
        assert!(hostile.health >= 0.0 && hostile.health <= 20.0);
    }
}

#[test]
fn a_spectator_against_a_missing_chunk_is_not_ticked() {
    for (mode, left) in [(GameType::Spectator, 5.0), (GameType::Survival, 1.0)] {
        let (mut game, id) = world(mode, &[]);
        player(&mut game, id).exhaustion = 5.0;
        player(&mut game, id).position = [5000.0, FLOOR, 0.5];
        game.tick();
        assert_eq!(exhaustion(&game, id), left, "{mode:?}");
    }
}

#[test]
fn a_drop_takes_more_than_four_of_exhaustion() {
    let (mut game, id) = world(GameType::Survival, &[]);
    player(&mut game, id).exhaustion = 4.0;
    game.tick();
    let player = player(&mut game, id);
    assert_eq!((player.exhaustion, player.saturation), (4.0, 5.0));
}

#[test]
fn a_nan_stays_and_a_step_brings_an_excess_down_to_the_cap() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let eater = player(&mut game, id);
    // Saturated healing and slow healing both add to the exhaustion.
    for (food, saturation, timer) in [(20, 6.0, 9), (18, 0.0, 79)] {
        (eater.food, eater.saturation, eater.food_timer) = (food, saturation, timer);
        (eater.exhaustion, eater.health) = (f32::NAN, 10.0);
        eater.tick_food(Difficulty::Normal, true);
        assert!(eater.health > 10.0 && eater.exhaustion.is_nan(), "{food}");
    }
    go(&mut game, id, SPAWN, true);
    player(&mut game, id).exhaustion = f32::INFINITY;
    advance(&mut game, &[]);
    player(&mut game, id).exhaustion = 1000.0;
    go(&mut game, id, [1.5, FLOOR, 0.5], true);
    assert_eq!(exhaustion(&game, id), 40.0);
}

#[test]
fn the_peaceful_regeneration_comes_before_the_food_tick() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.rules.difficulty = Difficulty::Peaceful;
    let playing = game.players.get_mut(&id).unwrap();
    playing.ticks = 10;
    (playing.player.food, playing.player.health) = (17, 10.0);
    game.tick_hunger();
    // The food just given already counts towards the healing.
    assert_eq!(player(&mut game, id).food_timer, 1);
}

#[test]
fn damage_wholly_absorbed_does_not_tire() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let mut levels = blazerod_nbt::Compound::new();
    levels.insert("minecraft:protection", Tag::Int(4));
    let mut components = blazerod_nbt::Compound::new();
    components.insert("minecraft:enchantments", Tag::Compound(levels));
    let mut entry = blazerod_nbt::Compound::new();
    entry.insert("id", Tag::String("minecraft:stone".into()));
    entry.insert("components", Tag::Compound(components));
    let stone = blazerod_data::Item::from_name("minecraft:stone").unwrap();
    let worn = crate::inventory::Stack::new(stone, 1, entry);
    let inventory = player(&mut game, id).inventory_mut();
    for slot in 36..40 {
        inventory.fill(slot, worn.clone());
    }
    // A fifth of the smallest of the floats is nothing.
    assert!(game.hurt(id, "minecraft:cactus", f32::from_bits(1)));
    assert_eq!(exhaustion(&game, id), 0.0);
}

#[test]
fn the_experience_goes_with_the_first_health_only() {
    let (mut game, id) = world(GameType::Survival, &[]);
    player(&mut game, id).food = 19;
    advance(&mut game, &[]);
    packets(&mut game, id);
    player(&mut game, id).food = 18;
    advance(&mut game, &[]);
    let sent = packets(&mut game, id);
    assert!(sent.iter().any(|p| matches!(p, Clientbound::SetHealth(_))));
    assert!(
        !sent
            .iter()
            .any(|p| matches!(p, Clientbound::SetExperience(_)))
    );
}
