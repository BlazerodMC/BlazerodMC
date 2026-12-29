use blazerod_data::Block;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;

use super::*;
use crate::effect::Instance;
use crate::game::movement::View;
use crate::game::movement::tests::{advance, packets, world};
use crate::inventory::Inventory;
use crate::player::index_of;
use crate::world_change::UPDATE_ALL;

const FEET: [i32; 3] = [0, -60, 0];
const EYES: [i32; 3] = [0, -59, 0];

fn set(game: &mut Game, at: [i32; 3], block: Block) {
    let state = block.default_state();
    assert!(game.chunks.change_block(at, state, UPDATE_ALL));
}

fn player(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    game.set_natural_regeneration(false);
    ticks(&mut game, 30);
    (game, id)
}

fn in_snow(mode: GameType) -> (Game, i32) {
    let (mut game, id) = player(mode);
    set(&mut game, FEET, Block::POWDER_SNOW);
    (game, id)
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        advance(game, &[]);
    }
}

fn health(game: &Game, id: i32) -> f32 {
    game.players[&id].player.health
}

fn frozen(game: &Game, id: i32) -> i32 {
    game.players[&id].player.ticks_frozen
}

fn speed(game: &Game, id: i32) -> f64 {
    let player = &game.players[&id].player;
    player.value(index_of("minecraft:movement_speed"))
}

fn wear(game: &mut Game, id: i32, slot: usize, item: &str) {
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(0));
    entry.insert("id", Tag::String(item.into()));
    entry.insert("count", Tag::Int(1));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    let read = Inventory::read(&file).slots[0].clone();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[slot] = read;
}

#[test]
fn powder_snow_freezes_through_slows_and_then_hurts() {
    let (mut game, id) = in_snow(GameType::Survival);
    let walking = speed(&game, id);
    ticks(&mut game, 70);
    assert_eq!(frozen(&game, id), 70);
    let synced = game.players[&id].body.data.for_newcomer();
    assert!(synced.iter().any(|v| v.0 == FROZEN));
    assert!((walking - speed(&game, id) - 0.025).abs() < 1e-6);
    assert_eq!(health(&game, id), 20.0);
    ticks(&mut game, 170);
    assert_eq!(frozen(&game, id), FULLY_FROZEN);
    // Every 40 ticks, once frozen through.
    let lost = 20.0 - health(&game, id);
    assert!((2.0..=3.0).contains(&lost), "{lost}");
    ticks(&mut game, 40);
    assert_eq!(20.0 - health(&game, id), lost + 1.0);

    set(&mut game, FEET, Block::AIR);
    ticks(&mut game, 10);
    assert_eq!(frozen(&game, id), 120);
    ticks(&mut game, 60);
    assert_eq!(frozen(&game, id), 0);
    assert_eq!(speed(&game, id), walking);
}

#[test]
fn leather_spectators_and_the_game_rule_spare() {
    let (mut game, id) = in_snow(GameType::Survival);
    wear(&mut game, id, 36, "minecraft:leather_boots");
    ticks(&mut game, 20);
    assert_eq!(frozen(&game, id), 0);
    // Iron is no help.
    wear(&mut game, id, 36, "minecraft:iron_boots");
    ticks(&mut game, 20);
    assert_eq!(frozen(&game, id), 20);

    // A spectator thaws, the effect notwithstanding.
    let (mut game, id) = in_snow(GameType::Spectator);
    let playing = game.players.get_mut(&id).unwrap();
    let effect = Instance::new(10_000, 0);
    playing.player.effects.add(MobEffect::FREEZING, effect);
    playing.set_frozen(100);
    ticks(&mut game, 20);
    assert_eq!(frozen(&game, id), 60);

    let (mut game, id) = in_snow(GameType::Survival);
    game.set_damage_rules(true, true, true, false);
    ticks(&mut game, 250);
    assert_eq!(health(&game, id), 20.0);
    assert_eq!(frozen(&game, id), FULLY_FROZEN);
}

#[test]
fn the_freezing_effect_freezes_and_hurts_more() {
    let (mut game, id) = player(GameType::Survival);
    let effects = &mut game.players.get_mut(&id).unwrap().player.effects;
    effects.add(MobEffect::FREEZING, Instance::new(10_000, 0));
    ticks(&mut game, 140);
    assert_eq!(frozen(&game, id), FULLY_FROZEN);
    let before = health(&game, id);
    ticks(&mut game, 40);
    assert_eq!(before - health(&game, id), 1.5);
}

#[test]
fn fire_and_death_thaw() {
    for block in [Block::FIRE, Block::LAVA] {
        let (mut game, id) = player(GameType::Survival);
        game.players.get_mut(&id).unwrap().set_frozen(100);
        set(&mut game, FEET, block);
        ticks(&mut game, 1);
        assert_eq!(frozen(&game, id), 0, "{block:?}");
    }
    let (mut game, id) = player(GameType::Survival);
    game.players.get_mut(&id).unwrap().set_frozen(100);
    assert!(game.hurt(id, "minecraft:generic_kill", f32::MAX));
    assert_eq!(frozen(&game, id), 0);
}

#[test]
fn what_is_frozen_is_kept_in_the_player_file_and_a_huge_number_is_cut() {
    let (mut game, id) = in_snow(GameType::Survival);
    // The head out of the snow.
    assert!(!View::new(&game.chunks).state(EYES).suffocating());
    ticks(&mut game, 10);
    let saved = game.players[&id].player.save(1);
    assert_eq!(saved.get("TicksFrozen"), Some(&Tag::Int(10)));
    game.players.get_mut(&id).unwrap().set_frozen(i32::MAX);
    ticks(&mut game, 1);
    assert_eq!(frozen(&game, id), FULLY_FROZEN);
    let (game, id) = player(GameType::Survival);
    let saved = game.players[&id].player.save(1);
    assert_eq!(saved.get("TicksFrozen"), None);
}

/// The amount of the powder snow modifier of each movement speed the client is told of.
fn told(game: &mut Game, id: i32) -> Vec<Option<f64>> {
    let speed = |packet| {
        let Clientbound::UpdateAttributes(update) = packet else {
            return None;
        };
        let held = update.attributes.0.into_iter();
        let mut held = held.filter(|a| a.attribute.0.name() == "minecraft:movement_speed");
        let mut modifiers = held.next()?.modifiers.0.into_iter();
        let snow = modifiers.find(|m| m.id.as_str() == "minecraft:powder_snow");
        Some(snow.map(|m| m.amount))
    };
    packets(game, id).into_iter().filter_map(speed).collect()
}

#[test]
fn the_client_is_told_of_the_slowness_and_of_its_end() {
    let (mut game, id) = in_snow(GameType::Survival);
    packets(&mut game, id);
    ticks(&mut game, 71);
    // The values of the tick before: 70 of 140 is half of 0.05.
    let last = told(&mut game, id).pop().flatten().unwrap();
    assert!((last + 0.025).abs() < 1e-6, "{last}");
    set(&mut game, FEET, Block::AIR);
    ticks(&mut game, 80);
    assert_eq!(told(&mut game, id).pop(), Some(None));
}
