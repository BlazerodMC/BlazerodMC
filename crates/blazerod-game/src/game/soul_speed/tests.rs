//! Soul Speed: when it quickens, what it costs and what it raises.

use blazerod_data::{Block, Item};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::collision::BlockView;
use crate::game::movement::tests::{packets, world};
use crate::inventory::{Slot, Stack};
use crate::player::index_of;
use crate::world_change::UPDATE_ALL;

/// The cell under the feet of the player of [`world`].
const FLOOR: [i32; 3] = [0, -61, 0];

fn floor(game: &mut Game, block: Block) {
    for x in -2..=12 {
        // Stone is there already.
        let state = block.default_state();
        game.chunks.change_block([x, -61, 0], state, UPDATE_ALL);
        assert_eq!(game.chunks.block_state(x, -61, 0), Some(state));
    }
}

fn boots(level: i32) -> Stack {
    let mut levels = Compound::new();
    levels.insert("minecraft:soul_speed", Tag::Int(level));
    Stack::plain(Item::DIAMOND_BOOTS, 1).with_component("enchantments", Some(Tag::Compound(levels)))
}

fn wear(game: &mut Game, id: i32, stack: Option<Stack>) {
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.inventory_mut().slots[36] = stack.map_or(Slot::Empty, Slot::Stack);
    playing.refresh_equipment();
}

/// A player standing on `block` in boots of `level`.
fn booted(block: Block, level: i32) -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.entities.random = LegacyRandom::new(7);
    floor(&mut game, block);
    wear(&mut game, id, Some(boots(level)));
    stand(&mut game, id, [0.5, -60.0, 0.5], true);
    (game, id)
}

fn stand(game: &mut Game, id: i32, at: [f64; 3], grounded: bool) {
    let playing = game.players.get_mut(&id).unwrap();
    (playing.player.position, playing.player.on_ground) = (at, grounded);
    game.tick_soul_speed();
}

/// The speed and the movement efficiency.
fn speeds(game: &Game, id: i32) -> [f64; 2] {
    ["minecraft:movement_speed", "minecraft:movement_efficiency"]
        .map(|name| game.players[&id].player.value(index_of(name)))
}

fn quick(game: &Game, id: i32, level: i32) -> bool {
    let [speed, efficiency] = speeds(game, id);
    let wanted = 0.1_f64 + f64::from(0.0405_f32 + 0.0105 * (level - 1) as f32);
    (speed - wanted).abs() < 1.0e-6 && efficiency == 1.0
}

fn plain(game: &Game, id: i32) -> bool {
    let [speed, efficiency] = speeds(game, id);
    (speed - 0.1).abs() < 1.0e-6 && efficiency == 0.0
}

#[test]
fn soul_sand_and_soul_soil_quicken_by_the_level() {
    for (block, level, works) in [
        (Block::SOUL_SAND, 1, true),
        (Block::SOUL_SOIL, 3, true),
        (Block::STONE, 3, false),
    ] {
        let (game, id) = booted(block, level);
        assert_eq!(quick(&game, id, level), works, "{block:?} {level}");
        assert_eq!(plain(&game, id), !works);
    }
}

#[test]
fn it_lasts_through_a_jump_and_ends_on_other_ground_or_without_the_boots() {
    let (mut game, id) = booted(Block::SOUL_SOIL, 2);
    stand(&mut game, id, [0.5, -59.0, 0.5], false);
    assert!(quick(&game, id, 2));
    let state = Block::STONE.default_state();
    assert!(game.chunks.change_block(FLOOR, state, UPDATE_ALL));
    stand(&mut game, id, [0.5, -60.0, 0.5], true);
    assert!(plain(&game, id));
    // Nothing begins in the air.
    stand(&mut game, id, [1.5, -59.0, 0.5], false);
    assert!(plain(&game, id));
    stand(&mut game, id, [1.5, -60.0, 0.5], true);
    assert!(quick(&game, id, 2));
    // Nor while flying.
    game.players.get_mut(&id).unwrap().player.abilities.flying = true;
    stand(&mut game, id, [2.5, -60.0, 0.5], true);
    assert!(plain(&game, id));
    game.players.get_mut(&id).unwrap().player.abilities.flying = false;
    stand(&mut game, id, [3.5, -60.0, 0.5], true);
    assert!(quick(&game, id, 2));
    wear(&mut game, id, None);
    stand(&mut game, id, [3.5, -60.0, 0.5], true);
    assert!(plain(&game, id));
}

#[test]
fn the_boots_wear_as_one_goes_over_the_souls() {
    let worn = |block| {
        let (mut game, id) = booted(block, 3);
        for step in 0..200 {
            let x = f64::from(step % 10) + 0.5;
            stand(&mut game, id, [x, -60.0, 0.5], true);
        }
        match &game.players[&id].player.inventory().slots[36] {
            Slot::Stack(stack) => stack.durability().map(|(damage, _)| damage),
            _ => None,
        }
    };
    // Twelve in a hundred of the steps, about.
    let damage = worn(Block::SOUL_SOIL).unwrap();
    assert!((10..=45).contains(&damage), "{damage}");
    assert_eq!(worn(Block::STONE), Some(0));
}

#[test]
fn souls_rise_behind_one_who_goes() {
    let (mut game, id) = booted(Block::SOUL_SOIL, 1);
    packets(&mut game, id);
    let souls = |game: &mut Game, moved: [f64; 3]| {
        let (mut particles, mut sounds) = (0, 0);
        for _ in 0..100 {
            game.players.get_mut(&id).unwrap().known_movement = moved;
            game.tick_count = game.tick_count.wrapping_add(1);
            stand(game, id, [0.5, -60.0, 0.5], true);
        }
        for packet in packets(game, id) {
            match packet {
                Clientbound::LevelParticles(_) => particles += 1,
                Clientbound::Sound(_) => sounds += 1,
                _ => {}
            }
        }
        (particles, sounds)
    };
    assert_eq!(souls(&mut game, [0.0; 3]), (0, 0));
    let (particles, sounds) = souls(&mut game, [0.1, 0.0, 0.0]);
    assert_eq!(particles, 20);
    assert!((1..20).contains(&sounds), "{sounds}");
}

#[test]
fn it_makes_up_what_soul_sand_takes_of_the_speed() {
    for (level, factor) in [(0, Block::SOUL_SAND.speed_factor()), (1, 1.0)] {
        let (mut game, id) = booted(Block::SOUL_SAND, 1);
        if level == 0 {
            wear(&mut game, id, None);
            stand(&mut game, id, [0.5, -60.0, 0.5], true);
        }
        let playing = &game.players[&id];
        assert_eq!(playing.speed_factor(&game.chunks), factor, "{level}");
    }
}

/// The modifiers of the speed in each telling of the player's attributes.
fn told(game: &mut Game, id: i32) -> Vec<usize> {
    packets(game, id)
        .into_iter()
        .filter_map(|packet| match packet {
            Clientbound::UpdateAttributes(update) if update.entity_id.0 == id => update
                .attributes
                .0
                .iter()
                .find(|one| one.attribute.0.name() == "minecraft:movement_speed")
                .map(|one| one.modifiers.0.len()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_tick_quickens_and_the_client_is_told_once() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.entities.random = LegacyRandom::new(7);
    floor(&mut game, Block::SOUL_SOIL);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.on_ground = true;
    playing.player.inventory_mut().slots[36] = Slot::Stack(boots(2));
    packets(&mut game, id);
    let ticks = |game: &mut Game| {
        for _ in 0..5 {
            game.players.get_mut(&id).unwrap().player.on_ground = true;
            game.tick();
        }
    };
    ticks(&mut game);
    assert!(quick(&game, id, 2));
    assert_eq!(told(&mut game, id), [1]);
    ticks(&mut game);
    assert_eq!(told(&mut game, id), [0_usize; 0]);
    game.players
        .get_mut(&id)
        .unwrap()
        .player
        .inventory_mut()
        .slots[36] = Slot::Empty;
    ticks(&mut game);
    assert!(plain(&game, id));
    assert_eq!(told(&mut game, id), [0]);
}

#[test]
fn one_born_again_in_the_air_is_not_quickened() {
    let (mut game, id) = booted(Block::SOUL_SOIL, 2);
    game.players.get_mut(&id).unwrap().player.reborn();
    let playing = game.players.get_mut(&id).unwrap();
    playing.refresh_equipment();
    stand(&mut game, id, [0.5, -55.0, 0.5], false);
    assert!(plain(&game, id));
}
