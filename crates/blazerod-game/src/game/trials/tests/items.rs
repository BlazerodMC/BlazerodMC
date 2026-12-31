//! The items of an ominous spawner.

use blazerod_data::Item;
use blazerod_worldgen::random::LegacyRandom;

use super::super::items::coarse;
use super::*;
use crate::arrow::Arrow;
use crate::game::drops::TABLES;
use crate::inventory::Stack;
use crate::item_entity::ItemEntity;
use crate::loot::Context;
use crate::ominous_item::OminousItem;
use crate::rocket::Rocket;
use crate::thrown::Thrown;
use std::collections::BTreeSet;

const FLOORS: i32 = FLOOR as i32;

/// An ominous spawner which makes no creature and drops dirt, with its player in sight.
fn raining() -> (Game, i32) {
    let (mut game, id) = spawner(GameType::Survival);
    let mut config = Compound::new();
    for key in ["simultaneous_mobs", "simultaneous_mobs_added_per_player"] {
        config.insert(key, Tag::Float(0.0));
    }
    let mut zombie = Compound::new();
    zombie.insert("id", Tag::String("minecraft:zombie".into()));
    let mut data = Compound::new();
    data.insert("entity", Tag::Compound(zombie));
    let mut potential = Compound::new();
    potential.insert("data", Tag::Compound(data));
    potential.insert("weight", Tag::Int(1));
    config.insert(
        "spawn_potentials",
        Tag::List(vec![Tag::Compound(potential)]),
    );
    let table = "minecraft:blocks/dirt";
    config.insert("items_to_drop_when_ominous", Tag::String(table.into()));
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("ominous_config", Tag::Compound(config));
    });
    let block = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    let block = block.set(properties::OMINOUS, true).unwrap();
    assert!(game.chunks.change_block(AT, block, UPDATE_ALL));
    stand(&mut game, id, [5.5, FLOOR, 2.5]);
    (game, id)
}

fn hanging(game: &Game) -> Vec<OminousItem> {
    let spawners = game.entities.store.of::<OminousItem>();
    spawners.iter().cloned().collect()
}

/// Hangs one at `at`, holding `held` for `after` ticks, and its ID.
fn hang(game: &mut Game, at: [f64; 3], held: Option<Stack>, after: i64) -> i32 {
    game.last_entity_id += 1;
    let id = game.last_entity_id;
    let uuid = game.random_uuid();
    game.add_entity(OminousItem::new(id, uuid, at, held, after));
    id
}

fn dirt() -> Stack {
    crate::crafting::stack(Item::DIRT, 1, None)
}

/// The sounds and the level events told to `id`.
fn sent(game: &mut Game, id: i32) -> Vec<i32> {
    let told = |packet| match packet {
        Clientbound::Sound(sound) => sound.sound.registered(),
        Clientbound::LevelEvent(event) => Some(event.event),
        _ => None,
    };
    packets(game, id).into_iter().filter_map(told).collect()
}

#[test]
fn it_hangs_an_item_over_a_player_of_the_fight_every_eight_seconds() {
    let (mut game, id) = raining();
    packets(&mut game, id);
    until(&mut game, |game| !hanging(game).is_empty());
    let start = game.time;
    let first = hanging(&game).remove(0);
    let [x, y, z] = first.position;
    assert_eq!([x, z], [5.5, 2.5]);
    let above = y - f64::from(FLOORS);
    assert!([2.5, 3.5, 4.5, 5.5].contains(&above), "{above}");
    assert!((60..=120).contains(&first.after), "{}", first.after);
    assert_eq!(first.item.as_ref().map(|s| s.kind.item), Some(Item::DIRT));
    assert_eq!(data(&game).cooldown_ends_at, start + 160);
    let begun = i32::from(SoundEvent::BLOCK_TRIAL_SPAWNER_SPAWN_ITEM_BEGIN.id());
    assert!(sent(&mut game, id).contains(&begun));
    ticks(&mut game, 159);
    assert!(hanging(&game).is_empty());
    // Whom it hangs over is drawn anew each tick until there is somebody there.
    until(&mut game, |game| !hanging(game).is_empty());
    assert!(game.time >= start + 160);
}

#[test]
fn an_item_hangs_from_three_to_six_seconds() {
    let (mut game, _) = raining();
    until(&mut game, |game| !hanging(game).is_empty());
    let mut data = data(&game);
    for _ in 0..1000 {
        data.cooldown_ends_at = 0;
        game.hang_item(AT, 6, &mut data);
    }
    let after = hanging(&game)
        .iter()
        .map(|one| one.after)
        .collect::<Vec<_>>();
    let ends = (after.iter().min(), after.iter().max());
    assert_eq!(ends, (Some(&60), Some(&120)));
}

#[test]
fn it_warns_then_lets_its_item_go() {
    let (mut game, id) = spawner(GameType::Survival);
    let at = [5.5, FLOOR + 3.5, 2.5];
    stand(&mut game, id, [5.5, FLOOR, 4.5]);
    for held in [Some(dirt()), None] {
        let kept = held.is_some();
        packets(&mut game, id);
        hang(&mut game, at, held, 40);
        let warning = i32::from(SoundEvent::BLOCK_TRIAL_SPAWNER_ABOUT_TO_SPAWN_ITEM.id());
        ticks(&mut game, 3);
        assert!(!sent(&mut game, id).contains(&warning));
        ticks(&mut game, 1);
        assert!(sent(&mut game, id).contains(&warning));
        ticks(&mut game, 35);
        assert_eq!(hanging(&game).len(), 1);
        assert_eq!(game.items().len(), 0);
        ticks(&mut game, 1);
        assert!(hanging(&game).is_empty());
        assert_eq!(game.items().len(), usize::from(kept));
        assert_eq!(sent(&mut game, id).contains(&3021), kept);
        let ids: Vec<i32> = game.items().iter().map(|i: &ItemEntity| i.id).collect();
        game.remove_entities(&ids);
    }
}

#[test]
fn what_flies_is_shot_down_and_what_the_server_lacks_left_out() {
    let (mut game, _) = spawner(GameType::Survival);
    let at = [5.5, FLOOR + 6.0, 2.5];
    let of = |item| crate::crafting::stack(item, 1, None);
    game.let_go(at, of(Item::ARROW));
    game.let_go(at, of(Item::SPLASH_POTION));
    game.let_go(at, of(Item::FIRE_CHARGE));
    game.let_go(at, of(Item::WIND_CHARGE));
    let arrows: Vec<f64> = game
        .entities
        .store
        .of::<Arrow>()
        .iter()
        .map(|a| a.velocity[1])
        .collect();
    let thrown: Vec<f64> = game
        .entities
        .store
        .of::<Thrown>()
        .iter()
        .map(|t| t.velocity[1])
        .collect();
    assert!(matches!(arrows[..], [down] if down < -0.8), "{arrows:?}");
    assert!(matches!(thrown[..], [down] if down < -1.25), "{thrown:?}");
    assert_eq!(game.items().len(), 0);
    game.let_go(at, of(Item::DIRT));
    assert_eq!(game.items().len(), 1);
}

#[test]
fn only_those_of_the_fight_who_can_be_harmed_and_are_near_are_under_fire() {
    let (mut game, id) = spawner(GameType::Survival);
    let uuid = game.players[&id].uuid;
    let data = Data {
        players: vec![uuid],
        ..Data::default()
    };
    stand(&mut game, id, [8.2, FLOOR, 2.5]);
    let found = game.under_fire(AT, 6, &data);
    assert_eq!(found.len(), 1);
    assert!((found[0].1 - 1.8).abs() < 1e-3);
    assert!(game.under_fire(AT, 6, &Data::default()).is_empty());
    stand(&mut game, id, [8.4, FLOOR, 2.5]);
    assert!(game.under_fire(AT, 6, &data).is_empty());
    stand(&mut game, id, [5.5, FLOOR, 2.5]);
    for mode in [GameType::Creative, GameType::Spectator] {
        game.players.get_mut(&id).unwrap().player.game_mode = mode;
        assert!(game.under_fire(AT, 6, &data).is_empty());
    }
    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.game_mode, player.health) = (GameType::Survival, 0.0);
    assert!(game.under_fire(AT, 6, &data).is_empty());
}

#[test]
fn it_appears_just_under_what_is_in_the_way_and_not_in_a_block() {
    let (mut game, _) = spawner(GameType::Survival);
    let data = Data::default();
    let players = vec![([5.5, FLOOR, 2.5], 1.8_f32)];
    let place = |game: &mut Game| {
        let players = players.clone();
        let data = data.clone();
        game.entities.random = LegacyRandom::new(1);
        let found = |_| game.place_above(AT, 6, &data, players.clone());
        (0..40).filter_map(found).collect::<Vec<_>>()
    };
    let ceiling = [5, FLOORS + 2, 2];
    let stone = Block::STONE.default_state();
    assert!(game.chunks.change_block(ceiling, stone, UPDATE_ALL));
    let under: Vec<f64> = place(&mut game).iter().map(|at| at[1]).collect();
    assert!(!under.is_empty());
    assert!(under.iter().all(|&y| y == FLOOR + 1.5), "{under:?}");
    // Glass is seen through, and nothing hangs inside it.
    let glass = Block::GLASS.default_state();
    assert!(game.chunks.change_block(ceiling, glass, UPDATE_ALL));
    let over = [5, FLOORS + 3, 2];
    assert!(game.chunks.change_block(over, stone, UPDATE_ALL));
    assert_eq!(place(&mut game), Vec::<[f64; 3]>::new());
}

#[test]
fn it_hangs_over_creatures_of_the_fight_too() {
    let (mut game, _) = fight(&[(ZOMBIE, 1)]);
    until(&mut game, |game| !data(game).mobs.is_empty());
    let data = data(&game);
    let mob = game
        .entities
        .store
        .by_uuid(data.mobs[0])
        .unwrap()
        .body()
        .position;
    let player = [0.5, FLOOR, 0.5];
    let mut over = Vec::new();
    game.entities.random = LegacyRandom::new(1);
    for _ in 0..40 {
        if let Some([x, _, z]) = game.place_above(AT, 40, &data, vec![(player, 1.8)]) {
            over.push([x, z]);
        }
    }
    let centre = |[x, _, z]: [f64; 3]| [x.floor() + 0.5, z.floor() + 0.5];
    assert!(over.contains(&centre(mob)), "{over:?}");
    assert!(over.contains(&centre(player)), "{over:?}");
    // A creature out of the range of the spawner gets nothing.
    for _ in 0..40 {
        if let Some([x, _, z]) = game.place_above(AT, 0, &data, vec![(player, 1.8)]) {
            assert_eq!([x, z], centre(player));
        }
    }
}

#[test]
fn its_items_are_rolled_from_the_part_of_the_world_it_is_in() {
    assert_eq!(coarse([29, 19, 0]), [0, 0, 0]);
    assert_eq!(coarse([30, 20, 30]), [1, 1, 1]);
    assert_eq!(coarse([-1, -1, -31]), [-1, -1, -2]);
    let (mut game, _) = raining();
    let item = game.item_to_drop(AT).unwrap();
    assert_eq!((item.kind.item, item.count), (Item::DIRT, 1));
}

/// What can come of the chambers' table rolled with `seed`.
fn can_drop(seed: i64) -> BTreeSet<String> {
    let table = TABLES
        .get("minecraft:spawners/trial_chamber/items_to_drop_when_ominous")
        .unwrap();
    let drops = table.roll(&Context::default(), &mut LegacyRandom::new(seed));
    let stacks = drops.into_iter().map(|drop| {
        let components = drop.components().map(blazerod_nbt::Tag::Compound);
        let stack = crate::crafting::stack(drop.item, 1, components.as_ref());
        format!("{:?}", stack.entry())
    });
    stacks.collect()
}

#[test]
fn the_roll_is_seeded_by_the_world_and_the_place() {
    let (mut game, _) = spawner(GameType::Survival);
    let [x, y, z] = coarse(AT).map(i64::from);
    let place = (x & 0x3ff_ffff) << 38 | (z & 0x3ff_ffff) << 12 | y & 0xfff;
    assert_ne!(place, 0);
    let mut seen = BTreeSet::new();
    for seed in [1, 2, 3, 4, 5, 6, 7, 8] {
        game.loot.world_seed = seed - place;
        let expected = can_drop(seed);
        let drawn: BTreeSet<String> = (0..60)
            .map(|_| format!("{:?}", game.item_to_drop(AT).unwrap().entry()))
            .collect();
        assert_eq!(drawn, expected, "{seed}");
        seen.insert(expected);
    }
    assert!(seen.len() > 3, "{seen:?}");
}

#[test]
fn a_rocket_of_a_table_is_shot_down() {
    let (mut game, _) = spawner(GameType::Survival);
    let rocket = crate::crafting::stack(Item::FIREWORK_ROCKET, 1, None);
    game.let_go([5.5, FLOOR + 6.0, 2.5], rocket);
    let rockets: Vec<f64> = game
        .entities
        .store
        .of::<Rocket>()
        .iter()
        .map(|r| r.velocity[1])
        .collect();
    assert!(matches!(rockets[..], [down] if down < -0.3), "{rockets:?}");
    assert_eq!(game.items().len(), 0);
}

#[test]
fn it_is_saved_with_its_item_until_it_lets_go() {
    let spawner = OminousItem::new(1, 7, [1.5, 2.5, 3.5], Some(dirt()), 90);
    let mut saved = spawner.save();
    saved.insert("Glowing", Tag::Byte(1));
    let mut read = OminousItem::load(2, &saved, 8).unwrap();
    assert_eq!((read.uuid, read.after), (7, 90));
    assert_eq!(read.position, [1.5, 2.5, 3.5]);
    assert_eq!(read.item, spawner.item);
    assert_eq!(read.save(), saved);
    read.item = None;
    let mut saved = read.save();
    assert_eq!(saved.get("item"), None);
    assert_eq!(saved.get("Glowing"), Some(&Tag::Byte(1)));
    let mut unknown = Compound::new();
    unknown.insert("id", Tag::String("minecraft:not_an_item".into()));
    unknown.insert("count", Tag::Int(1));
    saved.insert("item", Tag::Compound(unknown));
    assert!(OminousItem::load(2, &saved, 8).is_none());
}

#[test]
fn those_who_see_it_are_told_its_item() {
    let (mut game, id) = spawner(GameType::Survival);
    stand(&mut game, id, [5.5, FLOOR, 4.5]);
    packets(&mut game, id);
    let shown = hang(&mut game, [5.5, FLOOR + 3.5, 2.5], Some(dirt()), 90);
    ticks(&mut game, 1);
    let told = packets(&mut game, id)
        .into_iter()
        .filter_map(|packet| match packet {
            Clientbound::SetEntityData(data) if data.entity_id == shown => {
                Some(data.values.first()?.0)
            }
            _ => None,
        });
    assert_eq!(told.collect::<Vec<_>>(), [8]);
}
