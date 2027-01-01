//! Husks: what they do besides being zombies.

use blazerod_data::synced::TAGS;
use blazerod_data::{Block, EntityType, MobEffect};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::*;
use crate::game::Input;
use crate::game::tests::{advance, game, join};
use crate::mob::convert::Tracker;
use crate::mob::{HUSK, SPECIES, VILLAGER, ZOMBIE};
use crate::world_change::UPDATE_ALL;

pub(super) fn run(game: &mut Game, line: &str) {
    game.run_console(line, true);
}

/// A game at `time` with a loaded player of the game mode `mode`.
pub(super) fn ready(time: &str, mode: &str) -> (Game, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    run(&mut game, &format!("time set {time}"));
    run(&mut game, &format!("gamemode {mode} @a"));
    (game, player)
}

/// The block `east` of and `south` of the player, at its feet.
pub(super) fn beside(game: &Game, player: i32, east: i32, south: i32) -> [i32; 3] {
    let at = game.players[&player].player.position;
    let [x, y, z] = at.map(|c| c.floor() as i32);
    [x + east, y, z + south]
}

pub(super) fn summon(game: &mut Game, kind: &str, [x, y, z]: [i32; 3], data: &str) -> i32 {
    let line = format!("summon {kind} {x}.5 {y} {z}.5 {data}");
    run(game, line.trim_end());
    game.mobs().iter().last().unwrap().id
}

pub(super) fn set(game: &mut Game, pos: [i32; 3], block: Block) {
    let state = block.default_state();
    assert!(game.chunks.change_block(pos, state, UPDATE_ALL));
}

/// The one creature of the game, whatever took whose place.
pub(super) fn last(game: &Game) -> Mob {
    game.mobs().iter().last().unwrap().clone()
}

pub(super) fn conversions(game: &Game) -> [Tracker; 2] {
    last(game).converting
}

/// A husk in a pit of stone two deep, filled with `fill`.
pub(super) fn pit(fill: Block, data: &str) -> (Game, i32, i32) {
    pit_of("husk", fill, data)
}

/// The same with a creature of another kind.
pub(super) fn pit_of(kind: &str, fill: Block, data: &str) -> (Game, i32, i32) {
    let (mut game, player) = ready("midnight", "spectator");
    let at = beside(&game, player, 0, 4);
    for dx in -1..=1 {
        for dz in -1..=1 {
            for dy in 0..3 {
                let pos = [at[0] + dx, at[1] + dy, at[2] + dz];
                let block = match (dx, dz) {
                    (0, 0) => fill,
                    _ => Block::STONE,
                };
                if block != Block::AIR {
                    set(&mut game, pos, block);
                }
            }
        }
    }
    let id = summon(&mut game, kind, at, data);
    (game, player, id)
}

/// The values of the field `at` which the player was told of.
pub(super) fn told(game: &mut Game, player: i32, at: u8) -> Vec<bool> {
    let mut found = Vec::new();
    for out in game.take_out(player) {
        let crate::game::Out::Packet(body) = out else {
            continue;
        };
        let packet = Packet::decode(&body).unwrap();
        if let Clientbound::SetEntityData(data) = packet {
            let fields = data.values.iter().filter(|field| field.0 == at);
            found.extend(fields.filter_map(|field| match field.1 {
                EntityValue::Boolean(value) => Some(value),
                _ => None,
            }));
        }
    }
    found
}

#[test]
fn a_husk_long_under_water_shakes_then_is_a_zombie() {
    let data = r#"{InWaterTime:598,PersistenceRequired:1b,CustomName:"Dry",IsBaby:1b,data:{quest:1},
        AbsorptionAmount:3f,
        equipment:{mainhand:{id:"minecraft:iron_sword",count:1}},
        active_effects:[{id:"minecraft:speed",duration:5000}]}"#;
    let (mut game, player, husk) = pit(Block::WATER, &data.replace('\n', ""));
    game.tick();
    assert_eq!(conversions(&game)[0].afflicted, 599);
    assert_eq!(conversions(&game)[0].left, None);
    game.take_out(player);
    game.tick();
    assert_eq!(conversions(&game)[0].left, Some(300));
    assert!(told(&mut game, player, 18).contains(&true));
    for _ in 0..300 {
        game.tick();
    }
    assert_eq!(
        (last(&game).id, conversions(&game)[0].left),
        (husk, Some(0))
    );
    game.take_out(player);
    game.tick();
    let zombie = last(&game);
    assert_eq!(zombie.species.kind, ZOMBIE.kind);
    assert_eq!(game.mobs().iter().count(), 1);
    assert!(zombie.id != husk && zombie.persistent && zombie.baby());
    assert!(zombie.tag("CustomName").is_some());
    assert!(zombie.tag("data").is_some());
    assert_eq!(zombie.tag("AbsorptionAmount"), Some(&Tag::Float(3.0)));
    assert!(zombie.tag("equipment").is_some());
    assert!(zombie.effects.get(MobEffect::SPEED).is_some());
    let event = |out: &crate::game::Out| match out {
        crate::game::Out::Packet(body) => {
            let packet = Packet::decode(body).unwrap();
            matches!(packet, Clientbound::LevelEvent(event) if event.event == 1041)
        }
        _ => false,
    };
    assert!(game.take_out(player).iter().any(event));
}

#[test]
fn a_silent_one_turns_without_a_sound() {
    let data = "{DrownedConversionTime:0,Silent:1b}";
    let (mut game, player, _) = pit(Block::WATER, data);
    game.take_out(player);
    game.tick();
    assert_eq!(last(&game).species.kind, ZOMBIE.kind);
    let heard = format!("{:?}", received(&mut game, player));
    assert!(!heard.contains("LevelEvent"), "{heard}");
}

fn received(game: &mut Game, player: i32) -> Vec<String> {
    let out = game.take_out(player);
    let bodies = out.iter().filter_map(|out| match out {
        crate::game::Out::Packet(body) => {
            let packet = Packet::decode(body);
            Some(format!("{:?}", packet.unwrap()))
        }
        _ => None,
    });
    bodies.collect()
}

#[test]
fn out_of_the_water_it_starts_over() {
    let data = "{InWaterTime:500,DrownedConversionTime:5}";
    let (mut game, _, _) = pit(Block::AIR, data);
    assert_eq!(conversions(&game)[0].afflicted, 500);
    assert_eq!(conversions(&game)[0].left, Some(5));
    game.tick();
    let over = Tracker {
        afflicted: -1,
        left: None,
    };
    assert_eq!(conversions(&game)[0], over);
}

#[test]
fn how_far_it_has_come_is_saved() {
    let data = "{InWaterTime:123,FreezingTime:7}";
    let (game, _, husk) = pit(Block::WATER, data);
    let saved = game.mobs().get(husk).unwrap().save();
    let int = |key| saved.get(key).and_then(Tag::as_int);
    assert_eq!(int("InWaterTime"), Some(123));
    assert_eq!(int("DrownedConversionTime"), Some(-1));
    assert_eq!(int("FreezingTime"), Some(7));
    assert_eq!(int("FrostbiteConversionTime"), Some(-1));
}

#[test]
fn powder_snow_makes_a_zombie_too_unless_dressed_warm() {
    let (mut game, _, _) = pit(Block::POWDER_SNOW, "{FreezingTime:139}");
    game.tick();
    assert_eq!(conversions(&game)[1].left, Some(300));
    assert_eq!(conversions(&game)[0].left, None);
    let boots = r#"{FreezingTime:139,equipment:{feet:{id:"minecraft:leather_boots",count:1}}}"#;
    let (mut game, _, _) = pit(Block::POWDER_SNOW, boots);
    game.tick();
    assert_eq!(conversions(&game)[1].left, None);
}

#[test]
fn one_which_is_not_moved_by_itself_turns_into_nothing() {
    let (mut game, _, _) = pit(Block::WATER, "{DrownedConversionTime:0,NoAI:1b}");
    game.tick();
    assert_eq!(last(&game).species.kind, HUSK.kind);
}

#[test]
fn its_bare_hand_makes_hungry() {
    for (kind, held, hungry) in [
        ("husk", "{}", Some(279)),
        (
            "husk",
            r#"{equipment:{mainhand:{id:"minecraft:stick",count:1}}}"#,
            None,
        ),
        ("zombie", "{}", None),
    ] {
        let (mut game, player) = ready("midnight", "survival");
        run(&mut game, "difficulty hard");
        let at = beside(&game, player, 0, 1);
        summon(&mut game, kind, at, held);
        // It looks for a target every other tick, one time in five: 100 ticks are too few about
        // once in 2000 runs.
        for _ in 0..400 {
            game.tick();
            if game.players[&player].player.health < 20.0 {
                break;
            }
        }
        assert!(
            game.players[&player].player.health < 20.0,
            "{kind}: no blow"
        );
        let effects = &game.players[&player].player.effects;
        let got = effects.get(MobEffect::HUNGER).map(|one| one.duration);
        assert_eq!(got, hungry, "{kind} {held}");
    }
}

#[test]
fn it_does_not_burn_in_the_sun() {
    let (mut game, player) = ready("noon", "spectator");
    let at = beside(&game, player, 0, 3);
    let husk = summon(&mut game, "husk", at, "");
    let at = beside(&game, player, 3, 3);
    let zombie = summon(&mut game, "zombie", at, "");
    let mut burnt = false;
    for _ in 0..200 {
        game.tick();
        let fire = |id| game.mobs().get(id).map_or(1, |mob| mob.fire);
        assert!(fire(husk) <= 0);
        burnt |= fire(zombie) > 0;
    }
    assert!(burnt);
}

#[test]
fn it_appears_by_itself_only_under_the_open_sky() {
    let (mut game, player) = ready("midnight", "spectator");
    let at = beside(&game, player, 0, 3);
    let holds = |game: &mut Game, species| (0..200).any(|_| game.rule_holds(species, at));
    assert!(holds(&mut game, &HUSK));
    // In a hole in the ground, where no light of the sky is.
    let hole = [at[0], at[1] - 2, at[2]];
    set(&mut game, hole, Block::AIR);
    assert!((0..200).any(|_| game.rule_holds(&ZOMBIE, hole)));
    assert!(!(0..200).any(|_| game.rule_holds(&HUSK, hole)));
}

#[test]
fn a_new_one_draws_once_more_than_a_zombie() {
    let (mut game, player) = ready("midnight", "spectator");
    let at = beside(&game, player, 0, 3).map(f64::from);
    let mut after = |species, more: bool| {
        game.entities.random = LegacyRandom::new(7);
        game.new_mob(species, at);
        if more {
            game.entities.random.next_float();
        }
        format!("{:?}", game.entities.random)
    };
    assert_eq!(after(&HUSK, false), after(&ZOMBIE, true));
}

#[test]
fn a_zombie_calls_a_husk_and_a_husk_no_zombie() {
    for (hurt, other, comes) in [("zombie", "husk", true), ("husk", "zombie", false)] {
        let (mut game, player) = ready("midnight", "survival");
        // The other is behind a wall: it sees nobody by itself.
        for south in -8..=16 {
            for up in 0..4 {
                let [x, y, z] = beside(&game, player, 4, south);
                set(&mut game, [x, y + up, z], Block::STONE);
            }
        }
        let at = beside(&game, player, 0, 2);
        let first = summon(&mut game, hurt, at, "");
        let at = beside(&game, player, 8, 2);
        let second = summon(&mut game, other, at, "");
        game.attack_packet(player, first);
        game.tick();
        game.tick();
        let called = game.mobs().get(second).unwrap().hunt.called();
        assert_eq!(called, comes, "{hurt} hurt");
    }
}

#[test]
fn it_hunts_villagers_which_flee_it() {
    let (mut game, player) = ready("midnight", "spectator");
    let at = beside(&game, player, 0, 8);
    let husk = summon(&mut game, "husk", at, "");
    let at = beside(&game, player, 0, 13);
    let villager = summon(&mut game, "villager", at, "");
    assert_eq!(last(&game).species.kind, VILLAGER.kind);
    let start = game.mobs().get(villager).unwrap().position;
    let mut hunted = false;
    // One chance in a few at each look: long enough that no seed misses them all.
    for _ in 0..300 {
        game.tick();
        let husk = game.mobs().get(husk).unwrap();
        hunted |= husk.hunt.target == Some(villager);
    }
    assert!(hunted);
    let now = game.mobs().get(villager).unwrap().position;
    assert!(now != start);
}

/// A difficulty high enough for a leader to be sure.
#[test]
fn a_new_leader_has_all_its_health_and_a_converted_one_what_it_had() {
    let (mut game, player) = ready("midnight", "spectator");
    let at = beside(&game, player, 0, 3).map(f64::from);
    let mut mob = game.new_mob(&ZOMBIE, at);
    let before = mob.health;
    let leader = crate::mob::handle_attributes(&mut mob, &mut game.entities.random, 30.0);
    assert!(leader && mob.max_health() > before);
    assert_eq!(mob.health, before);
    let mut mob = game.new_mob(&ZOMBIE, at);
    let spawn = ZOMBIE.spawn.unwrap();
    spawn(
        &mut mob,
        &mut game.entities.random,
        30.0,
        &mut Pack::default(),
    );
    assert!(mob.max_health() > 20.0);
    assert_eq!(mob.health, mob.max_health());
}

/// Every kind the server has, its head under water: the air of those of vanilla's tag stays,
/// that of the others goes.
#[test]
fn only_those_of_the_tag_breathe_under_water() {
    let tagged = |kind: EntityType| {
        TAGS.iter()
            .filter(|registry| registry.registry == EntityType::REGISTRY.name)
            .flat_map(|registry| registry.tags)
            .any(|(name, ids)| {
                *name == "minecraft:can_breathe_under_water" && ids.contains(&kind.id())
            })
    };
    let mut spared = 0;
    for &species in SPECIES {
        let kind = species.kind.name();
        let (mut game, _, id) = pit_of(kind, Block::WATER, "{NoAI:1b,PersistenceRequired:1b}");
        // Before a witch has drunk her potion of water breathing. Held there: an enderman,
        // which water hurts, would leave.
        let mut place = game.mobs().get(id).unwrap().position;
        // One whose eyes are over the pit, as the dragon's, is held lower.
        let eyes = game.mobs().get(id).unwrap().eye_height();
        place[1] -= (eyes - 2.6).max(0.0);
        for _ in 0..20 {
            let held = game.entities.store.get_mut::<Mob>(id).unwrap();
            held.set_down_at(place);
            game.tick();
        }
        let air = game.mobs().get(id).unwrap().air;
        assert_eq!(air == 300, tagged(species.kind), "{kind}: {air}");
        spared += usize::from(tagged(species.kind));
    }
    assert!(spared > 0 && spared < SPECIES.len());
}

/// From its first tick under water to the zombie it becomes, and unharmed.
#[test]
fn a_husk_lives_under_water_until_it_is_a_zombie() {
    for (fill, ticks) in [(Block::WATER, 600 + 300), (Block::POWDER_SNOW, 140 + 300)] {
        let (mut game, _, _) = pit(fill, "{PersistenceRequired:1b}");
        let health = last(&game).health;
        for _ in 0..ticks + 5 {
            game.tick();
        }
        let now = last(&game);
        assert_eq!(now.species.kind, EntityType::ZOMBIE, "{fill:?}");
        assert!(
            now.health > 0.0 && !now.dead(),
            "{fill:?}: {} of {health}",
            now.health
        );
    }
}

#[test]
fn a_skeleton_lives_in_powder_snow_until_it_is_a_stray() {
    let (mut game, _, _) = pit_of("skeleton", Block::POWDER_SNOW, "{PersistenceRequired:1b}");
    for _ in 0..140 + 300 + 5 {
        game.tick();
    }
    let now = last(&game);
    assert_eq!(now.species.kind, EntityType::STRAY);
    assert!(!now.dead(), "{}", now.health);
}
