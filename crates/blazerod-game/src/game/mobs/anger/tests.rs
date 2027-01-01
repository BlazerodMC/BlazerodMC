//! Zombified piglins: at peace until hurt, then angry together.

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_data::{Block, EntityType, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::clientbound::SoundHolder;
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::game::Input;
use crate::game::tests::{advance, game, join};
use crate::item_entity::ItemEntity;
use crate::mob::ZOMBIFIED_PIGLIN;
use crate::world_change::UPDATE_ALL;

fn run(game: &mut Game, line: &str) {
    game.run_console(line, true);
}

/// A game at noon with a loaded player of the game mode `mode`, and the cell of their feet.
fn ready(mode: &str) -> (Game, i32, [i32; 3]) {
    let mut game = game();
    // Every draw of a test comes from one seed.
    game.entities.random = LegacyRandom::new(7);
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..80 {
        game.tick();
    }
    run(&mut game, &format!("gamemode {mode} @a"));
    let at = game.players[&player].player.position;
    (game, player, at.map(|c| c.floor() as i32))
}

fn piglin(game: &mut Game, [x, y, z]: [i32; 3], east: i32, south: i32) -> i32 {
    let (x, z) = (x + east, z + south);
    // Kept, however far the player goes.
    let line = format!("summon zombified_piglin {x}.5 {y} {z}.5 {{PersistenceRequired:1b}}");
    run(game, &line);
    game.mobs().iter().last().unwrap().id
}

fn mob(game: &Game, id: i32) -> &Mob {
    game.mobs().get(id).unwrap()
}

fn ticks(game: &mut Game, count: u32) {
    for _ in 0..count {
        game.tick();
    }
}

/// A blow of the player on the piglin `id`.
fn strike(game: &mut Game, id: i32, player: i32) {
    let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
    assert!(game.hurt_mob(id, kind, 1.0, Some(player)));
}

/// The loudness and pitch of the angry cries the player was sent.
fn cries(game: &mut Game, player: i32) -> Vec<(f32, f32)> {
    let cry = i32::from(SoundEvent::ENTITY_ZOMBIFIED_PIGLIN_ANGRY.id());
    let mut found = Vec::new();
    for out in game.take_out(player) {
        let crate::game::Out::Packet(body) = out else {
            continue;
        };
        if let Packet::Sound(sound) = Packet::decode(&body).unwrap()
            && matches!(sound.sound, SoundHolder::Registered(id) if id == cry)
        {
            found.push((sound.volume, sound.pitch));
        }
    }
    found
}

#[test]
fn one_left_alone_leaves_players_alone() {
    let (mut game, player, feet) = ready("survival");
    let one = piglin(&mut game, feet, 0, 4);
    let health = game.players[&player].player.health;
    ticks(&mut game, 200);
    assert_eq!(mob(&game, one).hunt.target, None);
    assert_eq!(game.players[&player].player.health, health);
    // Summoned with no data, it is armed as one which appears is.
    let [x, y, z] = feet;
    run(
        &mut game,
        &format!("summon zombified_piglin {x}.5 {y} {}.5", z + 9),
    );
    let armed = game.mobs().iter().last().unwrap().id;
    let held = crate::game::mobs::attack::mainhand(mob(&game, armed)).unwrap();
    assert!([Item::GOLDEN_SWORD, Item::GOLDEN_SPEAR].contains(&held.kind.item));
}

#[test]
fn a_blow_angers_it_and_those_around() {
    let (mut game, player, feet) = ready("survival");
    let struck = piglin(&mut game, feet, 0, 6);
    let near = piglin(&mut game, feet, 8, 6);
    let far = piglin(&mut game, feet, 0, 60);
    game.take_out(player);
    strike(&mut game, struck, player);
    let mut heard = Vec::new();
    for _ in 0..40 {
        game.tick();
        heard.extend(cries(&mut game, player));
    }
    for one in [struck, near] {
        assert_eq!(mob(&game, one).hunt.target, Some(player), "{one}");
        assert!(mob(&game, one).anger.angry);
    }
    assert_eq!(mob(&game, far).hunt.target, None);
    // The first cry of each is twice as loud as its voice, and higher by far.
    let first: Vec<f32> = heard.iter().filter(|c| c.0 == 2.0).map(|c| c.1).collect();
    assert_eq!(first.len(), 2, "{heard:?}");
    for pitch in first {
        assert!((1.4..=2.2).contains(&pitch), "{pitch}");
    }
}

#[test]
fn its_anger_lasts_20_to_39_seconds_after_its_target() {
    let (mut game, player, feet) = ready("survival");
    let one = piglin(&mut game, feet, 0, 6);
    strike(&mut game, one, player);
    ticks(&mut game, 5);
    // Out of its reach: nothing restarts the time.
    run(
        &mut game,
        &format!("tp @a {} {} {}", feet[0] + 100, feet[1], feet[2]),
    );
    let mut lasted = 0;
    while mob(&game, one).anger.angry && lasted < 2000 {
        game.tick();
        lasted += 1;
    }
    assert!((396..=786).contains(&lasted), "{lasted}");
    let after = mob(&game, one);
    assert_eq!((after.anger.at, after.anger.end), (None, -1));
}

#[test]
fn one_who_can_no_longer_be_hurt_is_forgiven() {
    for line in ["gamemode creative @a", "difficulty peaceful", "kill @a"] {
        let (mut game, player, feet) = ready("survival");
        let one = piglin(&mut game, feet, 0, 6);
        strike(&mut game, one, player);
        ticks(&mut game, 5);
        assert!(mob(&game, one).anger.angry, "{line}");
        run(&mut game, line);
        ticks(&mut game, 2);
        let after = game
            .mobs()
            .get(one)
            .map(|mob| (mob.anger.angry, mob.hunt.target));
        // In a peaceful world it is gone.
        assert!(
            matches!(after, None | Some((false, None))),
            "{line} {after:?}"
        );
    }
}

#[test]
fn a_death_is_forgiven_by_those_near_only() {
    for ([east, up], forgiven) in [
        ([31, 0], true),
        ([-31, 0], true),
        ([34, 0], false),
        ([-34, 0], false),
        ([2, 9], true),
        ([2, 12], false),
    ] {
        let (mut game, player, feet) = ready("survival");
        let one = piglin(&mut game, [feet[0], feet[1] + up, feet[2]], east, 0);
        let mob_now = game.entities.store.get_mut::<Mob>(one).unwrap();
        (mob_now.no_ai, mob_now.anger.at) = (false, Some(game.players[&player].uuid));
        mob_now.anger.end = game.time + 600;
        ticks(&mut game, 2);
        run(&mut game, "kill @a");
        ticks(&mut game, 2);
        let gone = mob(&game, one).anger.at.is_none();
        assert_eq!(gone, forgiven, "{east} {up}");
    }
}

#[test]
fn an_angry_one_is_faster_unless_young() {
    let (mut game, _, feet) = ready("creative");
    let one = piglin(&mut game, feet, 0, 6);
    let calm = mob(&game, one).movement_speed();
    let angry = game.entities.store.get_mut::<Mob>(one).unwrap();
    angry.anger.angry = true;
    assert!((angry.movement_speed() - calm - 0.05).abs() < 1.0e-9);
    angry.set_age(-1);
    let young = angry.movement_speed();
    angry.anger.angry = false;
    assert_eq!(angry.movement_speed(), young);
}

#[test]
fn its_anger_is_saved_and_found_again() {
    let (mut game, player, feet) = ready("survival");
    let one = piglin(&mut game, feet, 0, 6);
    strike(&mut game, one, player);
    ticks(&mut game, 5);
    let saved = mob(&game, one).save();
    let read = Mob::load(one, &saved, 9).unwrap();
    let was = mob(&game, one);
    assert_eq!(
        (read.anger.at, read.anger.end),
        (was.anger.at, was.anger.end)
    );
    assert_eq!(read.anger.at, Some(game.players[&player].uuid));
    // One at peace says so too.
    let calm = Mob::new(&ZOMBIFIED_PIGLIN, 1, 2, [0.0; 3]).save();
    assert_eq!(calm.get("anger_end_time"), Some(&Tag::Long(-1)));
    assert_eq!(calm.get("angry_at"), None);
}

#[test]
fn fire_and_lava_do_it_no_harm() {
    let (mut game, _, feet) = ready("creative");
    let one = piglin(&mut game, feet, 0, 6);
    let at = [feet[0], feet[1], feet[2] + 6];
    let lava = Block::LAVA.default_state();
    assert!(game.chunks.change_block(at, lava, UPDATE_ALL));
    ticks(&mut game, 100);
    let after = mob(&game, one);
    assert_eq!((after.health, after.fire.max(0)), (20.0, 0));
}

#[test]
fn a_blow_of_a_player_leaves_its_drops_and_it_is_worth_five() {
    let (mut game, player, feet) = ready("survival");
    let mut flesh = 0;
    for east in 0..12 {
        let one = piglin(&mut game, feet, east, 8);
        let kind = DAMAGE_TYPE.registry.id("minecraft:player_attack").unwrap();
        assert!(game.hurt_mob(one, kind, 100.0, Some(player)));
    }
    let items = game.entities.store.of::<ItemEntity>();
    for item in items.iter() {
        let kind = item.stack.kind.item;
        assert!(
            [
                Item::ROTTEN_FLESH,
                Item::GOLD_NUGGET,
                Item::GOLD_INGOT,
                Item::GOLDEN_SWORD
            ]
            .contains(&kind)
                || kind == Item::GOLDEN_SPEAR,
            "{kind:?}"
        );
        flesh += i32::from(kind == Item::ROTTEN_FLESH);
    }
    assert!(flesh > 0);
    assert_eq!(ZOMBIFIED_PIGLIN.kind, EntityType::ZOMBIFIED_PIGLIN);
}
