use crate::mob::Mob;
use blazerod_data::{Block, EntityType, Item, SoundEvent};
use blazerod_protocol::BlockPos;
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::game::breaking::tests::hold;
use crate::game::movement::tests::{FLOOR, advance, arrive, packets, world};
use crate::game::{GameType, Input};
use crate::inventory::Slot;
use crate::thrown::Thrown;

/// A player with a stack of `count` of `item` in hand, looking south and down at `pitch`.
fn thrower(mode: GameType, item: &str, count: i32, pitch: f32) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    advance(&mut game, &[]);
    hold(&mut game, id, 0, item, None);
    let playing = game.players.get_mut(&id).unwrap();
    let slots = &mut playing.player.inventory_mut().slots;
    if let Slot::Stack(stack) = &slots[0] {
        slots[0] = Slot::Stack(stack.with_count(count));
    }
    (playing.loading, playing.player.pitch) = (0, pitch);
    packets(&mut game, id);
    (game, id)
}

fn throw(game: &mut Game, id: i32, offhand: bool) {
    let player = &game.players[&id].player;
    let input = Input::UseItem {
        sequence: 1,
        offhand,
        rotation: [player.yaw, player.pitch],
    };
    game.input(id, input).unwrap();
}

fn run(game: &mut Game, ticks: usize) {
    for _ in 0..ticks {
        advance(game, &[]);
    }
}

fn held(game: &mut Game, id: i32) -> i32 {
    let player = &mut game.players.get_mut(&id).unwrap().player;
    match &player.inventory_mut().slots[0] {
        Slot::Stack(stack) => stack.count,
        _ => 0,
    }
}

#[test]
fn a_snowball_is_thrown_from_below_the_eyes_with_its_sound_and_one_is_spent() {
    let (mut game, id) = thrower(GameType::Survival, "minecraft:snowball", 3, 0.0);
    let feet = game.players[&id].player.position;
    throw(&mut game, id, false);
    assert_eq!(held(&mut game, id), 2);
    let one = game.thrown().iter().next().unwrap();
    assert_eq!(one.kind, EntityType::SNOWBALL);
    let eyes = feet[1] + f64::from(1.62_f32);
    assert_eq!(one.position[1], eyes - f64::from(0.1_f32));
    let along = one.velocity[2];
    assert!((along - 1.5).abs() < 0.05, "{along}");
    assert_eq!((one.owner_id, one.owner.is_some()), (id, true));
    let sent = packets(&mut game, id);
    let spawned = sent.iter().any(|packet| {
        matches!(
            packet,
            Clientbound::AddEntity(add) if add.kind.0 == EntityType::SNOWBALL && add.data.0 == id
        )
    });
    assert!(spawned);
    let sound = i32::from(SoundEvent::ENTITY_SNOWBALL_THROW.id());
    assert!(sent.iter().any(|packet| matches!(
        packet,
        Clientbound::Sound(heard) if heard.sound.registered().unwrap() == sound && heard.volume == 0.5
    )));
}

#[test]
fn creative_spends_none_and_an_egg_is_an_egg() {
    let (mut game, id) = thrower(GameType::Creative, "minecraft:egg", 1, 0.0);
    throw(&mut game, id, false);
    assert_eq!(held(&mut game, id), 1);
    let one = game.thrown().iter().next().unwrap();
    assert_eq!(
        (one.kind, one.stack.kind.item),
        (EntityType::EGG, Item::EGG)
    );
}

#[test]
fn the_other_hand_throws_its_own() {
    let (mut game, id) = thrower(GameType::Survival, "minecraft:egg", 2, 0.0);
    let other = crate::game::eating::OFF_HAND_SLOT;
    let player = &mut game.players.get_mut(&id).unwrap().player;
    let slots = &mut player.inventory_mut().slots;
    slots[other] = std::mem::replace(&mut slots[0], Slot::Empty);
    throw(&mut game, id, true);
    assert_eq!(game.thrown().len(), 1);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    let left = &player.inventory_mut().slots[other];
    assert!(matches!(left, Slot::Stack(stack) if stack.count == 1));
}

#[test]
fn it_breaks_on_the_floor_with_its_pieces_told() {
    let (mut game, id) = thrower(GameType::Survival, "minecraft:snowball", 1, 80.0);
    throw(&mut game, id, false);
    let entity = game.thrown().iter().next().unwrap().id;
    packets(&mut game, id);
    run(&mut game, 3);
    assert_eq!(game.thrown().len(), 0);
    let sent = packets(&mut game, id);
    assert!(sent.iter().any(|packet| matches!(
        packet,
        Clientbound::EntityEvent(event) if event.entity_id == entity && event.event == 3
    )));
}

/// Whichever way it goes, a creature flinches and takes no harm.
#[test]
fn a_snowball_pushes_a_creature_north_south_east_and_west_without_harm() {
    let ways: [([f64; 2], f32); 4] = [
        ([0.0, 1.0], 0.0),
        ([0.0, -1.0], 180.0),
        ([1.0, 0.0], -90.0),
        ([-1.0, 0.0], 90.0),
    ];
    for ([dx, dz], yaw) in ways {
        let (mut game, id) = thrower(GameType::Survival, "minecraft:snowball", 1, 0.0);
        let at = [0.5 + 6.0 * dx, FLOOR, 0.5 + 6.0 * dz];
        let line = format!("summon cow {} {} {} {{NoAI:1b}}", at[0], at[1], at[2]);
        game.run_console(&line, true);
        advance(&mut game, &[]);
        let cow = game.mobs().iter().next().unwrap().id;
        game.players.get_mut(&id).unwrap().player.yaw = yaw;
        throw(&mut game, id, false);
        run(&mut game, 8);
        let cow = game.entities.store.get::<Mob>(cow).unwrap();
        assert_eq!(cow.health, 10.0);
        let pushed = cow.velocity[0] * dx + cow.velocity[2] * dz;
        assert!(pushed > 0.0, "{dx} {dz}: {:?}", cow.velocity);
        assert_eq!(game.thrown().len(), 0);
    }
}

#[test]
fn a_snowball_breaks_on_a_player_without_harm() {
    let (mut game, id) = thrower(GameType::Survival, "minecraft:snowball", 1, 0.0);
    let other = arrive(&mut game, GameType::Survival, 2);
    let playing = game.players.get_mut(&other).unwrap();
    playing.player.position = [0.5, FLOOR, 5.5];
    playing.loading = 0;
    throw(&mut game, id, false);
    run(&mut game, 6);
    assert_eq!(game.thrown().len(), 0);
    assert_eq!(game.players[&other].player.health, 20.0);
}

/// Whoever sees it is told its item, the plain default too, without what others must not see.
#[test]
fn whoever_sees_a_thrown_item_is_told_it() {
    for name in ["minecraft:snowball", "minecraft:ender_pearl"] {
        let (mut game, id) = thrower(GameType::Survival, name, 1, 0.0);
        packets(&mut game, id);
        throw(&mut game, id, false);
        run(&mut game, 3);
        let told = packets(&mut game, id).into_iter().filter(|packet| {
            matches!(packet, Clientbound::SetEntityData(data)
            if matches!(data.values[..], [(DATA_ITEM, EntityValue::ItemStack(_))]))
        });
        // As it appears, and again on its first tick.
        assert_eq!(told.count(), 2, "{name}");
    }
}

/// A hundred uses in a tick throw no more than there is.
#[test]
fn no_more_are_thrown_than_are_held() {
    let (mut game, id) = thrower(GameType::Survival, "minecraft:snowball", 3, 0.0);
    for _ in 0..100 {
        throw(&mut game, id, false);
    }
    assert_eq!((game.thrown().len(), held(&mut game, id)), (3, 0));
}

/// The movement of the shooter goes with the throw, the height of it only in the air.
#[test]
fn the_shooters_movement_is_carried() {
    for (on_ground, lift) in [(true, 0.0), (false, 0.5)] {
        let (mut game, id) = thrower(GameType::Survival, "minecraft:snowball", 1, 0.0);
        let playing = game.players.get_mut(&id).unwrap();
        playing.known_movement = [0.5, 0.5, 0.0];
        playing.player.on_ground = on_ground;
        throw(&mut game, id, false);
        let velocity = game.thrown().iter().next().unwrap().velocity;
        assert!((velocity[0] - 0.5).abs() < 0.05, "{velocity:?}");
        assert!((velocity[1] - lift).abs() < 0.05, "{velocity:?}");
    }
}

#[test]
fn a_summoned_snowball_flies() {
    let (mut game, _) = thrower(GameType::Survival, "minecraft:snowball", 1, 0.0);
    game.run_console(&format!("summon snowball 0.5 {} 5.5", FLOOR + 3.0), true);
    let start = game.thrown().iter().next().unwrap().position;
    run(&mut game, 2);
    assert!(game.thrown().iter().next().unwrap().position[1] < start[1]);
}

/// The thrower and a player five blocks south, who faces them.
fn pair(mode: GameType, item: &str) -> (Game, i32, i32) {
    let (mut game, id) = thrower(GameType::Survival, item, 1, 0.0);
    let other = arrive(&mut game, mode, 2);
    let playing = game.players.get_mut(&other).unwrap();
    playing.player.position = [0.5, FLOOR, 5.5];
    (playing.loading, playing.player.yaw) = (0, 180.0);
    packets(&mut game, other);
    (game, id, other)
}

/// Whether `id` was told that they were hurt, and that they are pushed.
fn felt(sent: &[Clientbound<'static>], id: i32) -> (bool, bool) {
    let hurt = sent
        .iter()
        .any(|packet| matches!(packet, Clientbound::DamageEvent(event) if event.entity_id.0 == id));
    let pushed = sent.iter().any(
        |packet| matches!(packet, Clientbound::SetEntityMotion(motion) if motion.entity_id.0 == id),
    );
    (hurt, pushed)
}

/// A snowball knocks a player back without harm, an egg does nothing to them.
#[test]
fn a_snowball_is_felt_by_a_player_and_an_egg_is_not() {
    for (item, expected) in [
        ("minecraft:snowball", true),
        ("minecraft:egg", false),
        ("minecraft:blue_egg", false),
    ] {
        let (mut game, id, other) = pair(GameType::Survival, item);
        throw(&mut game, id, false);
        run(&mut game, 6);
        assert_eq!(game.thrown().len(), 0);
        let sent = packets(&mut game, other);
        assert_eq!(felt(&sent, other), (expected, expected), "{item}");
        assert_eq!(game.players[&other].player.health, 20.0);
        let cooling = game.players[&other].damage.cooldown > 0;
        assert_eq!(cooling, expected, "{item}");
        // The others hear it: the client of the one hurt plays it by itself.
        let hurt = i32::from(SoundEvent::ENTITY_PLAYER_HURT.id());
        let others = packets(&mut game, id);
        let heard = others
            .iter()
            .any(|packet| matches!(packet, Clientbound::Sound(heard) if heard.sound.registered().unwrap() == hurt));
        assert_eq!(heard, expected, "{item}");
    }
}

#[test]
fn creative_players_and_those_without_pvp_feel_no_snowball() {
    for (mode, pvp) in [(GameType::Creative, true), (GameType::Survival, false)] {
        let (mut game, id, other) = pair(mode, "minecraft:snowball");
        game.game_rules.values.pvp = pvp;
        throw(&mut game, id, false);
        run(&mut game, 6);
        let sent = packets(&mut game, other);
        assert_eq!(felt(&sent, other), (false, false), "{pvp}");
    }
}

/// A shield held up stops the push and is not worn by it, but not from behind.
#[test]
fn a_raised_shield_stops_the_push_of_a_snowball_from_the_front_only() {
    for (yaw, felt_it) in [(180.0, false), (0.0, true)] {
        let (mut game, id, other) = pair(GameType::Survival, "minecraft:snowball");
        game.players.get_mut(&other).unwrap().player.yaw = yaw;
        hold(&mut game, other, 0, "minecraft:shield", None);
        let input = Input::UseItem {
            sequence: 1,
            offhand: false,
            rotation: [yaw, 0.0],
        };
        game.input(other, input).unwrap();
        run(&mut game, 10);
        packets(&mut game, other);
        throw(&mut game, id, false);
        run(&mut game, 6);
        let sent = packets(&mut game, other);
        assert_eq!(felt(&sent, other), (felt_it, felt_it), "{yaw}");
        let block = i32::from(SoundEvent::ITEM_SHIELD_BLOCK.id());
        let heard = sent.iter().any(
            |packet| matches!(packet, Clientbound::Sound(heard) if heard.sound.registered().unwrap() == block),
        );
        assert_eq!(heard, !felt_it, "{yaw}");
        let inventory = game.players.get_mut(&other).unwrap().player.inventory_mut();
        let worn = matches!(&inventory.slots[0], Slot::Stack(stack)
        if stack.durability().is_some_and(|(damage, _)| damage > 0));
        assert!(!worn);
    }
}

/// Away from where it came, whichever way that was.
#[test]
fn a_snowball_pushes_a_player_the_way_it_flies() {
    let ways: [([f64; 2], f32); 4] = [
        ([0.0, 1.0], 0.0),
        ([0.0, -1.0], 180.0),
        ([1.0, 0.0], -90.0),
        ([-1.0, 0.0], 90.0),
    ];
    for ([dx, dz], yaw) in ways {
        let (mut game, id, other) = pair(GameType::Survival, "minecraft:snowball");
        game.players.get_mut(&other).unwrap().player.position =
            [0.5 + 5.0 * dx, FLOOR, 0.5 + 5.0 * dz];
        game.players.get_mut(&id).unwrap().player.yaw = yaw;
        throw(&mut game, id, false);
        run(&mut game, 6);
        let pushed = packets(&mut game, other)
            .iter()
            .find_map(|packet| match packet {
                Clientbound::SetEntityMotion(motion) if motion.entity_id.0 == other => {
                    Some(motion.movement.x * dx + motion.movement.z * dz)
                }
                _ => None,
            });
        assert!(pushed.is_some_and(|along| along > 0.0), "{dx} {dz}");
    }
}

/// The item it holds is what knocks: a stone knocks nobody.
#[test]
fn a_snowball_which_holds_another_item_is_not_felt() {
    let (mut game, id, other) = pair(GameType::Survival, "minecraft:snowball");
    throw(&mut game, id, false);
    let one = game
        .entities
        .store
        .live_mut()
        .find_map(|entry| match &mut entry.entity {
            Entity::Thrown(one) => Some(one),
            _ => None,
        });
    one.unwrap().stack = crate::inventory::Stack::plain(Item::STONE, 1);
    run(&mut game, 6);
    assert_eq!(game.thrown().len(), 0);
    assert_eq!(felt(&packets(&mut game, other), other), (false, false));
}

/// All three eggs are thrown, each looking as itself.
#[test]
fn every_egg_is_thrown_and_looks_as_itself() {
    for (name, item) in [
        ("minecraft:egg", Item::EGG),
        ("minecraft:blue_egg", Item::BLUE_EGG),
        ("minecraft:brown_egg", Item::BROWN_EGG),
    ] {
        let (mut game, id) = thrower(GameType::Survival, name, 2, 0.0);
        throw(&mut game, id, false);
        assert_eq!(held(&mut game, id), 1, "{name}");
        let one = game.thrown().iter().next().unwrap();
        assert_eq!((one.kind, one.stack.kind.item), (EntityType::EGG, item));
        assert!(matches!(data(one)[..], [(DATA_ITEM, _)]), "{name}");
    }
}

/// The sound of each throw, on its own source and at a pitch drawn anew, and the stack which
/// is left.
#[test]
fn each_throw_is_heard_and_the_stack_is_sent_back() {
    for (item, sound, source) in [
        (
            "minecraft:snowball",
            SoundEvent::ENTITY_SNOWBALL_THROW,
            NEUTRAL_SOURCE,
        ),
        (
            "minecraft:egg",
            SoundEvent::ENTITY_EGG_THROW,
            PLAYERS_SOURCE,
        ),
        (
            "minecraft:ender_pearl",
            SoundEvent::ENTITY_ENDER_PEARL_THROW,
            NEUTRAL_SOURCE,
        ),
        (
            "minecraft:splash_potion",
            SoundEvent::ENTITY_SPLASH_POTION_THROW,
            PLAYERS_SOURCE,
        ),
    ] {
        let (mut game, id) = thrower(GameType::Survival, item, 2, 0.0);
        throw(&mut game, id, false);
        run(&mut game, 1);
        let sent = packets(&mut game, id);
        let heard = sent.iter().find_map(|packet| match packet {
            Clientbound::Sound(heard)
                if heard.sound.registered().unwrap() == i32::from(sound.id()) =>
            {
                Some(heard)
            }
            _ => None,
        });
        let heard = heard.expect(item);
        assert_eq!(heard.source.0, source, "{item}");
        assert!(
            (0.4 / 1.2..=0.4 / 0.8).contains(&heard.pitch),
            "{}",
            heard.pitch
        );
        assert!(
            sent.iter()
                .any(|packet| matches!(packet, Clientbound::ContainerSetSlot(_))),
            "{item}"
        );
    }
}

/// Thrown straight up it leaves its shooter, then may strike them on the way down.
#[test]
fn a_snowball_thrown_up_falls_on_its_shooter() {
    let (mut game, id) = thrower(GameType::Survival, "minecraft:snowball", 1, -90.0);
    throw(&mut game, id, false);
    let one = game
        .entities
        .store
        .live_mut()
        .find_map(|entry| match &mut entry.entity {
            Entity::Thrown(one) => Some(one),
            _ => None,
        });
    one.unwrap().velocity = [0.0, 0.8, 0.0];
    packets(&mut game, id);
    run(&mut game, 80);
    assert_eq!(game.thrown().len(), 0);
    assert!(felt(&packets(&mut game, id), id).0);
}

fn health(game: &Game, id: i32) -> f32 {
    game.players[&id].player.health
}

/// A survival player who has just thrown a pearl south.
fn pearl(mode: GameType) -> (Game, i32) {
    let (mut game, id) = thrower(mode, "minecraft:ender_pearl", 3, 0.0);
    // What is lost stays lost while the pearl flies.
    game.run_console("gamerule natural_health_regeneration false", true);
    throw(&mut game, id, false);
    (game, id)
}

#[test]
fn a_pearl_brings_its_thrower_where_it_fell_and_hurts_them() {
    let (mut game, id) = pearl(GameType::Survival);
    let sent = packets(&mut game, id);
    let thrown = i32::from(SoundEvent::ENTITY_ENDER_PEARL_THROW.id());
    assert!(sent.iter().any(|packet| matches!(
        packet,
        Clientbound::Sound(heard) if heard.sound.registered().unwrap() == thrown
    )));
    // Where it was before the move which ended its flight.
    let mut before = [0.0; 3];
    for _ in 0..40 {
        if let Some(one) = game.thrown().iter().next() {
            before = one.position;
        }
        run(&mut game, 1);
    }
    assert_eq!(game.thrown().len(), 0);
    let player = &game.players[&id].player;
    assert_eq!(player.position, before);
    assert!(player.position[2] > 10.0, "{:?}", player.position);
    assert!(player.position[1] >= FLOOR, "{:?}", player.position);
    assert_eq!(health(&game, id), 15.0);
    let sent = packets(&mut game, id);
    let arrived = i32::from(SoundEvent::ENTITY_PLAYER_TELEPORT.id());
    assert!(sent.iter().any(|packet| matches!(
        packet,
        Clientbound::PlayerPosition(told) if told.relatives.0 == 1 << 3 | 1 << 4
    )));
    assert!(sent.iter().any(|packet| matches!(
        packet,
        Clientbound::Sound(heard) if heard.sound.registered().unwrap() == arrived
            && heard.source.0 == PLAYERS_SOURCE
            && (heard.volume, heard.pitch) == (1.0, 1.0)
    )));
}

#[test]
fn one_pearl_a_second() {
    let (mut game, id) = pearl(GameType::Survival);
    run(&mut game, 18);
    throw(&mut game, id, false);
    assert_eq!(held(&mut game, id), 2);
    run(&mut game, 2);
    throw(&mut game, id, false);
    assert_eq!(held(&mut game, id), 1);
}

#[test]
fn creative_is_brought_unhurt() {
    let (mut game, id) = pearl(GameType::Creative);
    run(&mut game, 40);
    assert!(game.players[&id].player.position[2] > 10.0);
    assert_eq!(health(&game, id), 20.0);
}

#[test]
fn a_pearl_of_nobody_here_only_breaks() {
    let (mut game, id) = pearl(GameType::Survival);
    let entity = game.thrown().iter().next().unwrap().id;
    game.entities.store.get_mut::<Thrown>(entity).unwrap().owner = Some(12345);
    let start = game.players[&id].player.position;
    run(&mut game, 40);
    assert_eq!(game.thrown().len(), 0);
    assert_eq!(game.players[&id].player.position, start);
    assert_eq!(health(&game, id), 20.0);
}

#[test]
fn the_pearls_of_the_dead_vanish_unless_the_rule_says_no() {
    for (rule, left) in [("true", 0), ("false", 1)] {
        let (mut game, id) = pearl(GameType::Survival);
        let line = format!("gamerule ender_pearls_vanish_on_death {rule}");
        game.run_console(&line, true);
        game.players.get_mut(&id).unwrap().player.health = 0.0;
        run(&mut game, 1);
        assert_eq!(game.thrown().len(), left, "{rule}");
    }
}

/// One asleep stays in their bed, and one dead where they fell.
#[test]
fn a_sleeper_and_the_dead_are_not_brought() {
    for (asleep, health) in [(true, 20.0), (false, 0.0)] {
        let (mut game, id) = thrower(GameType::Survival, "minecraft:ender_pearl", 1, 0.0);
        let playing = game.players.get_mut(&id).unwrap();
        let bed = blazerod_protocol::BlockPos { x: 0, y: 64, z: 0 };
        playing.player.sleeping = asleep.then_some(bed);
        playing.player.health = health;
        let (owner, start) = (playing.uuid, playing.player.position);
        game.bring_thrower(Some(owner), [0.5, FLOOR, 9.5], false);
        assert_eq!(game.players[&id].player.position, start, "{asleep}");
    }
}

/// The damage of a pearl is that of a fall.
#[test]
fn a_pearl_hurts_as_a_fall_does() {
    let (mut game, id) = pearl(GameType::Survival);
    game.run_console("gamerule fall_damage false", true);
    run(&mut game, 40);
    assert!(game.players[&id].player.position[2] > 10.0);
    assert_eq!(health(&game, id), 20.0);
}

/// What one had fallen before is forgotten on arrival.
#[test]
fn a_pearl_ends_the_fall_of_its_thrower() {
    let (mut game, id) = thrower(GameType::Survival, "minecraft:ender_pearl", 1, 0.0);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.fall_distance = 30.0;
    let owner = playing.uuid;
    game.bring_thrower(Some(owner), [0.5, FLOOR, 9.5], false);
    assert_eq!(game.players[&id].player.fall_distance, 0.0);
}

/// One in a boat leaves it for where the pearl lands.
#[test]
fn a_pearl_takes_its_thrower_off_their_boat() {
    let (mut game, id) = thrower(GameType::Survival, "minecraft:ender_pearl", 1, 0.0);
    let playing = game.players.get_mut(&id).unwrap();
    playing.vehicle = Some(999);
    let owner = playing.uuid;
    game.bring_thrower(Some(owner), [0.5, FLOOR, 9.5], false);
    assert_eq!(game.players[&id].riding(), None);
}

/// Who sees whom is looked at again where the thrower arrives, as after `/tp`.
#[test]
fn the_arrival_is_followed_up() {
    let (mut game, id) = thrower(GameType::Survival, "minecraft:ender_pearl", 1, 0.0);
    let playing = game.players.get_mut(&id).unwrap();
    playing.body.moved = false;
    let owner = playing.uuid;
    game.bring_thrower(Some(owner), [0.5, FLOOR, 9.5], false);
    assert!(game.players[&id].body.moved);
}

/// Only the pearls go with the dead.
#[test]
fn the_dead_keep_their_snowballs_in_flight() {
    let (mut game, id) = thrower(GameType::Survival, "minecraft:snowball", 1, -90.0);
    throw(&mut game, id, false);
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    run(&mut game, 1);
    assert_eq!(game.thrown().len(), 1);
}

/// The border of 12 blocks around the origin, and the four ways out of it.
const WAYS: [[f64; 2]; 4] = [[0.0, 1.0], [0.0, -1.0], [1.0, 0.0], [-1.0, 0.0]];

fn inside([x, _, z]: [f64; 3]) -> bool {
    x.abs() <= 6.0 && z.abs() <= 6.0
}

#[test]
fn what_is_thrown_breaks_on_the_world_border() {
    for [dx, dz] in WAYS {
        let (mut game, id) = thrower(GameType::Survival, "minecraft:snowball", 1, 0.0);
        game.run_console("worldborder set 12", true);
        let line = format!(
            "summon snowball 0.5 {} 0.5 {{Motion:[{}d,0.0d,{}d]}}",
            FLOOR + 3.0,
            dx,
            dz
        );
        game.run_console(&line, true);
        let mut last = [0.0; 3];
        for _ in 0..10 {
            if let Some(one) = game.thrown().iter().next() {
                last = one.position;
            }
            run(&mut game, 1);
        }
        assert_eq!(game.thrown().len(), 0, "{dx} {dz}");
        assert!(inside(last) && last != [0.0; 3], "{last:?}");
        let _ = id;
    }
}

/// A pearl thrown at the border leaves its thrower within.
#[test]
fn a_pearl_does_not_bring_past_the_world_border() {
    for yaw in [0.0, 180.0, -90.0, 90.0] {
        let (mut game, id) = thrower(GameType::Survival, "minecraft:ender_pearl", 1, 0.0);
        game.run_console("worldborder set 12", true);
        game.players.get_mut(&id).unwrap().player.yaw = yaw;
        let start = game.players[&id].player.position;
        throw(&mut game, id, false);
        run(&mut game, 40);
        let at = game.players[&id].player.position;
        assert!(at != start && inside(at), "{yaw}: {at:?}");
    }
}

/// An arrow is turned back, a tenth as fast, and falls within.
#[test]
fn an_arrow_bounces_off_the_world_border() {
    for [dx, dz] in WAYS {
        let (mut game, _) = thrower(GameType::Survival, "minecraft:snowball", 1, 0.0);
        game.run_console("worldborder set 12", true);
        let line = format!(
            "summon arrow 0.5 {} 0.5 {{Motion:[{}d,0.0d,{}d]}}",
            FLOOR + 3.0,
            dx * 3.0,
            dz * 3.0
        );
        game.run_console(&line, true);
        let along = |v: [f64; 3]| v[0] * dx + v[2] * dz;
        for _ in 0..5 {
            let arrow = game.arrows().iter().next().unwrap();
            if along(arrow.velocity) < 0.0 {
                break;
            }
            run(&mut game, 1);
        }
        let arrow = game.arrows().iter().next().unwrap();
        let speed = -along(arrow.velocity);
        assert!((0.2..0.35).contains(&speed), "{dx} {dz}: {speed}");
        assert!(!arrow.in_ground);
        run(&mut game, 40);
        let arrow = game.arrows().iter().next().unwrap();
        assert!(arrow.in_ground && arrow.position[1] < FLOOR + 0.5);
        assert!(inside(arrow.position), "{:?}", arrow.position);
    }
}

/// What is already outside is not held there.
#[test]
fn outside_the_border_things_fly_on() {
    let (mut game, _) = thrower(GameType::Survival, "minecraft:snowball", 1, 0.0);
    game.run_console("worldborder set 12", true);
    let line = format!(
        "summon snowball 8.5 {} 0.5 {{Motion:[1.0d,0.0d,0.0d]}}",
        FLOOR + 3.0
    );
    game.run_console(&line, true);
    run(&mut game, 2);
    assert!(game.thrown().iter().next().unwrap().position[0] > 9.5);
}

/// From the bottle to the orbs: thrown high and slow, it falls faster than a snowball, and gives
/// from 3 to 11 points where it breaks.
#[test]
fn a_bottle_of_experience_breaks_into_orbs() {
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..60 {
        let (mut game, id) = thrower(GameType::Survival, "minecraft:experience_bottle", 2, 45.0);
        game.entities.random = LegacyRandom::new(seed);
        throw(&mut game, id, false);
        assert_eq!(held(&mut game, id), 1);
        let one = game.thrown().iter().next().unwrap();
        assert_eq!(one.kind, EntityType::EXPERIENCE_BOTTLE);
        let [_, y, z] = one.velocity;
        // 0.7 along the look, raised by 20 degrees only in height.
        assert!(
            (y + 0.359).abs() < 0.02 && (z - 0.601).abs() < 0.02,
            "{y} {z}"
        );
        assert!((one.next_movement()[1] - (y - 0.07) * f64::from(0.99_f32)).abs() < 1e-9);
        let sound = i32::from(SoundEvent::ENTITY_EXPERIENCE_BOTTLE_THROW.id());
        let mut sent = packets(&mut game, id);
        assert!(sent.iter().any(|packet| matches!(
            packet,
            Clientbound::Sound(heard) if heard.sound.registered().unwrap() == sound
        )));
        // Looked at as it breaks, before somebody can pick an orb up.
        for _ in 0..20 {
            if game.thrown().is_empty() {
                break;
            }
            run(&mut game, 1);
        }
        assert!(game.thrown().is_empty());
        sent = packets(&mut game, id);
        let events: Vec<(i32, i32)> = sent
            .iter()
            .filter_map(|packet| match packet {
                Clientbound::LevelEvent(event) => Some((event.event, event.data)),
                _ => None,
            })
            .collect();
        assert_eq!(events, [(2002, -13_083_194), (1053, 0)]);
        // It tells of itself by those alone, not by the pieces of an item.
        let pieces = |packet: &Clientbound| matches!(packet, Clientbound::EntityEvent(event) if event.event == 3);
        assert!(!sent.iter().any(pieces));
        let orbs: i32 = game.orbs().iter().map(|orb| orb.value * orb.count).sum();
        assert!((3..=11).contains(&orbs), "{orbs}");
        seen.insert(orbs);
    }
    assert!(seen.contains(&3) && seen.contains(&11), "{seen:?}");
}

/// From a body the orbs go back the way the bottle came.
#[test]
fn a_bottle_which_meets_a_creature_sends_the_orbs_back() {
    let (mut game, id) = thrower(GameType::Survival, "minecraft:snowball", 1, 0.0);
    // Far enough for no orb to follow.
    game.players.get_mut(&id).unwrap().player.position = [0.5, FLOOR, 30.5];
    game.run_console(&format!("summon cow 0.5 {FLOOR} 5.5 {{NoAI:1b}}"), true);
    advance(&mut game, &[]);
    game.entities.random = LegacyRandom::new(1);
    let line = format!(
        "summon experience_bottle 0.5 {} 4.0 {{Motion:[0.0d,0.0d,0.6d]}}",
        FLOOR + 1.0
    );
    game.run_console(&line, true);
    for _ in 0..5 {
        if !game.orbs().is_empty() {
            break;
        }
        run(&mut game, 1);
    }
    let speeds: Vec<f64> = game.orbs().iter().map(|orb| orb.body.velocity[2]).collect();
    assert!(!speeds.is_empty());
    assert!(speeds.iter().all(|&speed| speed < 0.0), "{speeds:?}");
}

/// On a wall the orbs start against the face met, where the bottle broke, and leave it.
#[test]
fn a_bottle_which_meets_a_wall_sends_the_orbs_off_it() {
    let wall = FLOOR as i32;
    for seed in 0..8 {
        let blocks = [
            ([0, wall, 5], Block::STONE),
            ([0, wall + 1, 5], Block::STONE),
        ];
        let (mut game, id) = world(GameType::Survival, &blocks);
        advance(&mut game, &[]);
        let playing = game.players.get_mut(&id).unwrap();
        // Far enough for no orb to follow.
        (playing.loading, playing.player.position) = (0, [0.5, FLOOR, 30.5]);
        packets(&mut game, id);
        game.entities.random = LegacyRandom::new(seed);
        let line = format!(
            "summon experience_bottle 0.5 {} 3.5 {{Motion:[0.0d,0.0d,0.6d]}}",
            FLOOR + 1.5
        );
        game.run_console(&line, true);
        for _ in 0..8 {
            if !game.orbs().is_empty() {
                break;
            }
            run(&mut game, 1);
        }
        let cells: Vec<BlockPos> = packets(&mut game, id)
            .iter()
            .filter_map(|packet| match packet {
                Clientbound::LevelEvent(event) => Some(event.position),
                _ => None,
            })
            .collect();
        // Where it broke: on the face of the wall, not a step before.
        let at_the_wall = |cell: &BlockPos| (cell.x, cell.z) == (0, 5);
        assert!(
            cells.len() == 2 && cells.iter().all(at_the_wall),
            "{cells:?}"
        );
        let orbs: Vec<_> = game.orbs().iter().collect();
        assert!(!orbs.is_empty());
        for orb in orbs {
            let (at, speed) = (orb.body.position[2], orb.body.velocity[2]);
            assert!(speed < 0.0 && at > 4.6 && at < 4.9, "{at} {speed}");
        }
    }
}

#[test]
fn a_loaded_stack_of_many_is_one() {
    let stack = Stack::plain(Item::SNOWBALL, 5);
    let one = Thrown::new(9, 5, EntityType::SNOWBALL, [0.5, FLOOR, 0.5], stack);
    assert_eq!(Thrown::load(9, &one.save(), 1).unwrap().stack.count, 1);
}

#[test]
fn a_pearl_which_lands_in_another_dimension_brings_its_thrower_over_and_hurts_them() {
    let (mut game, id) = pearl(GameType::Survival);
    assert!(game.open_dimension("minecraft:the_nether"));
    let health = game.players[&id].player.health;
    let owner = Some(game.players[&id].uuid);
    game.in_dimension("minecraft:the_nether", |level| {
        level.bring_thrower(owner, [4.0, 70.0, 5.0], true);
    });
    game.apply_travels();
    let found = game.in_dimension("minecraft:the_nether", |level| {
        let player = &level.players.get(&id)?.player;
        Some((player.position, player.health, player.portal_cooldown))
    });
    assert_eq!(found, Some(Some(([4.0, 70.0, 5.0], health - 5.0, 10))));
}

#[test]
fn the_pearls_of_who_died_in_another_dimension_vanish_too() {
    let (mut game, id) = pearl(GameType::Survival);
    assert!(game.open_dimension("minecraft:the_nether"));
    let owner = game.players[&id].uuid;
    let pearls = |game: &Game| {
        game.thrown()
            .iter()
            .filter(|one| one.owner == Some(owner))
            .count()
    };
    assert_eq!(pearls(&game), 1);
    let mut playing = game.players.remove(&id).unwrap();
    playing.player.health = 0.0;
    game.in_dimension("minecraft:the_nether", |level| {
        level.players.insert(id, playing);
    });
    game.lose_pearls();
    assert_eq!(pearls(&game), 0);
}
