use std::collections::HashMap;

use blazerod_data::Item;
use blazerod_protocol::play::Clientbound;
use blazerod_world::save::GameType;

use crate::collision::BlockView;
use crate::game::movement::tests::{advance, arrive, go as walk, packets, world};
use crate::game::{CommandRules, Game, Input};
use crate::inventory::{Slot, Stack};

const NETHER: &str = "minecraft:the_nether";
const OVERWORLD: &str = "minecraft:overworld";

/// A world with an operator, `p1`, and the nether open.
fn two_dimensions() -> (Game, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.set_command_rules(CommandRules {
        operators: HashMap::from([(1, 4)]),
        ..CommandRules::default()
    });
    assert!(game.open_dimension(NETHER));
    game.take_out(id);
    (game, id)
}

fn console(game: &mut Game, command: &str) -> String {
    format!("{:?}", game.run_console(command, true).lines)
}

/// Sends `p1` there from where they are, by a command of their own.
fn go(game: &mut Game, id: i32, dimension: &str, to: &str) {
    let command = format!("execute in {dimension} run tp @s {to}");
    game.input(id, Input::ChatCommand(command)).unwrap();
}

/// The position of the player `id`, and the dimension which has them.
fn whereabouts(game: &mut Game, id: i32) -> (usize, [f64; 3]) {
    let dimension = game.elsewhere(id).unwrap_or(game.dimension);
    let at = game.in_level(dimension, |game| game.players[&id].player.position);
    (dimension, at.unwrap())
}

#[test]
fn a_command_takes_a_player_to_another_dimension_with_what_they_have() {
    let (mut game, id) = two_dimensions();
    let watcher = arrive(&mut game, GameType::Survival, 2);
    let stick = Stack::new(Item::STICK, 3, Default::default());
    let inventory = game.players.get_mut(&id).unwrap().player.inventory_mut();
    assert!(inventory.replace(36, stick.clone()));
    console(&mut game, "effect give p1 minecraft:speed 100 1");
    // The two are shown to each other, once the chunks are sent.
    for _ in 0..3 {
        game.tick();
        game.take_out(id);
        game.take_out(watcher);
    }
    // A step of the watcher's has them looked at again.
    walk(&mut game, watcher, [1.5, -60.0, 0.5], true);
    game.update_view(watcher);
    assert_eq!(game.tracker.seen_by(id).collect::<Vec<_>>(), [watcher]);
    game.take_out(id);
    game.take_out(watcher);
    go(&mut game, id, NETHER, "10.5 40 -3.5");
    assert_eq!(whereabouts(&mut game, id), (1, [10.5, 40.0, -3.5]));
    // The fields are the overworld's again, and the player is in neither list of it.
    assert_eq!(game.dimension, 0);
    assert!(!game.players.contains_key(&id) && !game.listed.contains(&id));
    let told = packets(&mut game, id);
    let respawn = told
        .iter()
        .position(|p| matches!(p, Clientbound::Respawn(_)));
    let moved = told
        .iter()
        .position(|p| matches!(p, Clientbound::PlayerPosition(_)));
    assert!(respawn.unwrap() < moved.unwrap(), "{told:?}");
    let Some(Clientbound::Respawn(respawn)) = told.get(respawn.unwrap()) else {
        unreachable!();
    };
    assert_eq!(respawn.data_to_keep, 3);
    assert_eq!(respawn.spawn.dimension.as_str(), NETHER);
    assert_eq!(
        respawn.spawn.dimension_type.0,
        1.max(respawn.spawn.dimension_type.0)
    );
    for wanted in [
        "ChangeDifficulty",
        "PlayerAbilities",
        "InitializeBorder",
        "ContainerSetContent",
        "SetHeldSlot",
        "UpdateMobEffect",
        "SystemChat",
    ] {
        let there = told.iter().any(|p| format!("{p:?}").starts_with(wanted));
        assert!(there, "{wanted}: {told:?}");
    }
    // Who stayed no longer sees them.
    let seen = packets(&mut game, watcher);
    assert!(
        seen.iter()
            .any(|p| matches!(p, Clientbound::RemoveEntities(_))),
        "{seen:?}"
    );
    // Their chunks are the nether's now.
    assert_eq!(game.tickets.centers().count(), 1);
    let centers = game.in_dimension(NETHER, |nether| {
        let player = &nether.players[&id];
        assert_eq!(player.player.dimension.as_str(), NETHER);
        assert_eq!(
            player.player.inventory().slots[36],
            Slot::Stack(stick.clone())
        );
        assert_eq!(player.player.effects.iter().count(), 1);
        nether.tickets.centers().collect::<Vec<_>>()
    });
    assert_eq!(centers.map(|c| (c.len(), c[0].x, c[0].z)), Some((1, 0, -1)));
    // Ticked there, and health and experience told again.
    game.tick();
    let told = packets(&mut game, id);
    assert!(told.iter().any(|p| matches!(p, Clientbound::SetHealth(_))));
    assert!(!game.is_empty() && game.len() == 2);
    assert_eq!(game.players().count(), 2);
    assert!(game.ids().contains(&id));
    assert_eq!(game.entity_id(1), Some(id));
    let saved: Vec<_> = game.save_players().collect();
    let there = saved.iter().find(|(uuid, ..)| *uuid == 1).unwrap();
    assert_eq!(there.2.dimension.as_str(), NETHER);
    let (uuid, player) = game.leave(id).unwrap();
    assert_eq!((uuid, player.position), (1, [10.5, 40.0, -3.5]));
    assert_eq!(game.len(), 1);
    let gone = game.in_dimension(NETHER, |nether| nether.tickets.is_empty());
    assert_eq!(gone, Some(true));
}

/// `execute in` counts one block of the nether for eight of the overworld.
#[test]
fn the_position_follows_the_scale_of_the_dimensions() {
    let (mut game, id) = two_dimensions();
    console(&mut game, "tp p1 80.0 -50 -160.0");
    go(&mut game, id, NETHER, "~ ~ ~");
    assert_eq!(whereabouts(&mut game, id), (1, [10.0, -50.0, -20.0]));
    go(&mut game, id, OVERWORLD, "~1 ~ ~-1");
    assert_eq!(whereabouts(&mut game, id), (0, [81.0, -50.0, -161.0]));
    // Where they are already, nothing is scaled.
    go(&mut game, id, OVERWORLD, "~ ~ ~");
    assert_eq!(whereabouts(&mut game, id), (0, [81.0, -50.0, -161.0]));
}

#[test]
fn what_is_the_servers_reaches_every_dimension_and_the_weather_its_own() {
    let (mut game, id) = two_dimensions();
    let other = arrive(&mut game, GameType::Survival, 2);
    go(&mut game, id, NETHER, "0 40 0");
    game.take_out(id);
    game.take_out(other);
    console(&mut game, "say hello");
    let told = packets(&mut game, id);
    let chats = told
        .iter()
        .filter(|p| matches!(p, Clientbound::DisguisedChat(_)));
    assert_eq!(chats.count(), 1, "{told:?}");
    console(&mut game, "weather rain");
    for _ in 0..5 {
        game.tick();
    }
    let weather = |game: &mut Game, id| {
        let told = packets(game, id);
        told.iter()
            .filter(|p| matches!(p, Clientbound::GameEvent(_)))
            .count()
    };
    assert_eq!(weather(&mut game, id), 0);
    assert_ne!(weather(&mut game, other), 0);
    assert!(console(&mut game, "list").contains("p1"));
    // A movement kept for the next tick stays theirs.
    game.queue.push_back(id);
    game.in_dimension(NETHER, |nether| {
        nether.players.get_mut(&id).unwrap().travel.waits = true;
    });
    game.tick();
    assert_eq!(game.turn, Some(id));
}

/// With no anchor, who dies in the nether respawns in the overworld.
#[test]
fn a_death_elsewhere_ends_in_the_overworld() {
    let (mut game, id) = two_dimensions();
    go(&mut game, id, NETHER, "0 40 0");
    // Nothing hurts who has not loaded.
    for _ in 0..70 {
        game.tick();
    }
    console(&mut game, "kill p1");
    // A command from the console acts on the overworld's: theirs does it.
    game.input(id, Input::ChatCommand("kill @s".into()))
        .unwrap();
    for _ in 0..25 {
        game.tick();
    }
    game.take_out(id);
    game.input(id, Input::ClientCommand(0)).unwrap();
    // Taken to the overworld, whose chunks are then loaded for them.
    for _ in 0..3 {
        advance(&mut game, &[]);
    }
    assert_eq!(game.elsewhere(id), None);
    let player = &game.players[&id];
    assert_eq!(player.player.dimension.as_str(), OVERWORLD);
    assert!(player.player.health > 0.0);
    let told = packets(&mut game, id);
    let respawned = told.iter().any(|p| match p {
        Clientbound::Respawn(r) => r.spawn.dimension.as_str() == OVERWORLD,
        _ => false,
    });
    assert!(respawned, "{told:?}");
}

#[test]
fn only_an_open_dimension_is_gone_to_and_only_by_a_teleport() {
    let (mut game, id) = two_dimensions();
    let end = "minecraft:the_end";
    let told = console(&mut game, &format!("execute in {end} run tp p1 0 0 0"));
    assert!(told.contains("Unknown dimension"), "{told}");
    assert_eq!(game.elsewhere(id), None);
    // Any command acts there, where no chunk is loaded yet: nothing is done here.
    let placed = format!("execute in {NETHER} run setblock 0 -50 0 minecraft:stone");
    let told = console(&mut game, &placed);
    assert!(told.contains("That position is not loaded"), "{told}");
    let here = game.chunks.block_state(0, -50, 0);
    assert_eq!(here, Some(blazerod_data::Block::AIR.default_state()));
}

/// The server calls `update_view` after each movement, the overworld in the fields.
#[test]
fn a_player_who_travelled_walks_on_and_is_followed_there() {
    let (mut game, id) = two_dimensions();
    let other = arrive(&mut game, GameType::Survival, 2);
    go(&mut game, id, NETHER, "0.5 40 0.5");
    console(
        &mut game,
        &format!("execute in {NETHER} run tp p2 0.5 40 0.5"),
    );
    assert_eq!(game.elsewhere(other), Some(1));
    let centers = |game: &mut Game| {
        let all = game.in_dimension(NETHER, |nether| {
            let mut centers: Vec<_> = nether.tickets.centers().map(|c| (c.x, c.z)).collect();
            centers.sort_unstable();
            centers
        });
        all.unwrap()
    };
    assert_eq!(centers(&mut game), [(0, 0)]);
    game.in_dimension(NETHER, |nether| {
        let player = &mut nether.players.get_mut(&id).unwrap();
        player.player.position = [48.5, 40.0, 0.5];
    });
    game.update_view(id);
    assert_eq!(centers(&mut game), [(0, 0), (3, 0)]);
    let told = packets(&mut game, id);
    let center = told
        .iter()
        .any(|p| matches!(p, Clientbound::SetChunkCacheCenter(c) if c.x.0 == 3));
    assert!(center, "{told:?}");
}

/// A dead player is not taken anywhere: no ticket of theirs stays behind.
#[test]
fn a_teleport_leaves_the_dead_where_they_are() {
    let (mut game, id) = two_dimensions();
    game.players.get_mut(&id).unwrap().player.health = 0.0;
    console(&mut game, &format!("execute in {NETHER} run tp p1 0 40 0"));
    assert_eq!(game.elsewhere(id), None);
    let nether = game.in_dimension(NETHER, |nether| nether.tickets.is_empty());
    assert_eq!(nether, Some(true));
    for _ in 0..25 {
        game.tick();
    }
    assert!(game.leave(id).is_some());
    assert_eq!(game.tickets.centers().count(), 0);
}

#[test]
fn counts_and_modes_are_those_of_every_dimension() {
    let (mut game, id) = two_dimensions();
    let other = arrive(&mut game, GameType::Survival, 2);
    go(&mut game, id, NETHER, "0 40 0");
    let told = console(&mut game, "list");
    assert!(
        told.contains("of a max of 200") && told.contains("2 "),
        "{told}"
    );
    let mut rules = CommandRules {
        operators: HashMap::from([(1, 4)]),
        ..CommandRules::default()
    };
    rules.forced_game_mode = true;
    game.set_command_rules(rules);
    game.take_out(id);
    game.take_out(other);
    console(&mut game, "defaultgamemode creative");
    let mode = game.in_dimension(NETHER, |nether| nether.players[&id].player.game_mode);
    assert_eq!(mode, Some(GameType::Creative));
    assert_eq!(game.players[&other].player.game_mode, GameType::Creative);
    game.take_out(id);
    game.take_out(other);
    console(&mut game, "random roll 1..6");
    for one in [id, other] {
        let told = packets(&mut game, one);
        let rolled = told.iter().any(|p| matches!(p, Clientbound::SystemChat(_)));
        assert!(rolled, "{told:?}");
    }
}

/// Alone in the overworld, a player leaves no ticket there, and hears who leaves it.
#[test]
fn nothing_is_left_behind_and_what_is_sent_to_all_arrives() {
    let (mut game, id) = two_dimensions();
    go(&mut game, id, NETHER, "0 40 0");
    assert_eq!(game.tickets.centers().count(), 0);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.take_out(id);
    game.leave(other).unwrap();
    let told = packets(&mut game, id);
    let removed = told
        .iter()
        .any(|p| matches!(p, Clientbound::PlayerInfoRemove(_)));
    assert!(removed, "{told:?}");
}

#[test]
fn nobody_is_taken_out_of_the_world() {
    let (mut game, id) = two_dimensions();
    let told = console(
        &mut game,
        &format!("execute in {NETHER} run tp p1 0 30000000 0"),
    );
    assert!(told.contains("Invalid position"), "{told}");
    assert_eq!(game.elsewhere(id), None);
}
