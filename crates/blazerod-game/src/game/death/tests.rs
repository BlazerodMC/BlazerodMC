use blazerod_data::MobEffect;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use blazerod_data::synced::DAMAGE_TYPE;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::VarInt;
use blazerod_protocol::play::serverbound::PlayerActionKind;
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::effect::Instance;
use crate::game::movement::tests::{FLOOR, SPAWN, advance, arrive, go, packets, world, world_of};
use crate::game::{Arrival, Input, Out};
use crate::inventory::{Inventory, Slot};
use crate::player::{JoinRules, Player};

fn kill(game: &mut Game, id: i32) {
    assert!(game.hurt(id, "minecraft:generic_kill", 1000.0));
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        advance(game, &[]);
    }
}

/// Respawn asked, then enough ticks for the chunks of the spawn.
fn respawned(game: &mut Game, id: i32) {
    game.input(id, Input::ClientCommand(0)).unwrap();
    ticks(game, 3);
    assert_eq!(game.players[&id].player.health, 20.0);
}

fn compound(entries: Vec<(&str, Tag)>) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

/// Puts one stack of `item` in the slot `slot`, with this enchantment.
fn give(game: &mut Game, id: i32, slot: usize, item: &str, enchantment: Option<&str>) {
    let mut entry = vec![
        ("Slot", Tag::Byte(0)),
        ("id", Tag::String(item.into())),
        ("count", Tag::Int(1)),
    ];
    if let Some(name) = enchantment {
        let levels = Tag::Compound(compound(vec![(name, Tag::Int(1))]));
        let components = compound(vec![("minecraft:enchantments", levels)]);
        entry.push(("components", Tag::Compound(components)));
    }
    let list = Tag::List(vec![Tag::Compound(compound(entry))]);
    let file = compound(vec![("Inventory", list)]);
    let read = Inventory::read(&file).slots[0].clone();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.inventory_mut().slots[slot] = read;
}

fn filled(game: &Game, id: i32) -> Vec<usize> {
    let slots = game.players[&id].player.inventory().slots;
    let full = |(_, slot): &(usize, &Slot)| !matches!(slot, Slot::Empty);
    slots.iter().enumerate().filter(full).map(|s| s.0).collect()
}

fn thrown(game: &Game) -> usize {
    game.items().iter().count()
}

/// The translation key of each `player_combat_kill`.
pub(in crate::game) fn kill_messages(packets: &[Clientbound]) -> Vec<String> {
    let key = |p: &Clientbound| match p {
        Clientbound::PlayerCombatKill(kill) => {
            let mut bytes = Vec::new();
            blazerod_protocol::Encode::encode(&kill.message, &mut bytes).unwrap();
            let (tag, _) = blazerod_nbt::read_network(&bytes, u64::MAX).unwrap();
            let Some(Tag::Compound(text)) = tag else {
                panic!("not a compound");
            };
            match text.get("translate") {
                Some(Tag::String(key)) => Some(key.to_string_lossy()),
                _ => panic!("no key"),
            }
        }
        _ => None,
    };
    packets.iter().filter_map(key).collect()
}

fn name(packet: &Clientbound) -> Option<&'static str> {
    Some(match packet {
        Clientbound::PlayerAbilities(_) => "abilities",
        Clientbound::Respawn(_) => "respawn",
        Clientbound::PlayerPosition(_) => "position",
        Clientbound::SetExperience(_) => "experience",
        Clientbound::ContainerSetContent(_) => "content",
        Clientbound::SetHealth(_) => "set_health",
        Clientbound::PlayerCombatKill(_) => "combat_kill",
        Clientbound::RemoveEntities(_) => "remove",
        Clientbound::AddEntity(_) => "add",
        Clientbound::EntityEvent(event) if event.event == DEATH_EVENT => "death_event",
        Clientbound::EntityEvent(event) if event.event == POOF_EVENT => "poof",
        _ => return None,
    })
}

fn told(game: &mut Game, id: i32) -> Vec<&'static str> {
    packets(game, id).iter().filter_map(name).collect()
}

/// Two players in view of each other.
fn pair() -> (Game, i32, i32) {
    let (mut game, id) = world(GameType::Survival, &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    for _ in 0..20 {
        game.input(other, Input::ChunkBatch(64.0)).unwrap();
        game.input(id, Input::ChunkBatch(64.0)).unwrap();
        advance(&mut game, &[]);
    }
    go(&mut game, id, SPAWN, true);
    game.update_view(id);
    assert!(game.tracker.seen_by(id).any(|viewer| viewer == other));
    game.take_out(id);
    game.take_out(other);
    (game, id, other)
}

#[test]
fn a_death_is_told_and_the_body_leaves_after_twenty_ticks() {
    let (mut game, id, other) = pair();
    kill(&mut game, id);
    let own = packets(&mut game, id);
    assert_eq!(kill_messages(&own), ["death.attack.genericKill"]);
    let told_self: Vec<_> = own.iter().filter_map(name).collect();
    assert_eq!(told_self, ["combat_kill", "death_event"]);
    let chat = |p: &Clientbound| matches!(p, Clientbound::SystemChat(_));
    assert!(own.iter().any(chat));
    let seen = packets(&mut game, other);
    assert!(seen.iter().any(chat));
    assert!(seen.iter().filter_map(name).any(|n| n == "death_event"));
    let last = game.players[&id].player.last_death.clone().unwrap();
    assert_eq!(last.position, BlockPos { x: 0, y: -60, z: 0 });

    ticks(&mut game, 19);
    assert!(!told(&mut game, other).contains(&"remove"));
    ticks(&mut game, 1);
    assert_eq!(told(&mut game, other), ["poof", "remove"]);
    // The dead player loses sight of the others too.
    let own = told(&mut game, id);
    assert!(own.contains(&"poof") && own.contains(&"remove"), "{own:?}");
    // Nobody who arrives now sees the body.
    let third = arrive(&mut game, GameType::Survival, 3);
    ticks(&mut game, 5);
    assert!(!game.tracker.seen_by(id).any(|viewer| viewer == third));
    // Nor does the body follow the world again, whatever its client says.
    game.take_out(id);
    game.update_view(id);
    for _ in 0..3 {
        game.input(id, Input::ChunkBatch(64.0)).unwrap();
        advance(&mut game, &[]);
    }
    let world = |p: &Clientbound| matches!(p, Clientbound::SetChunkCacheCenter(_));
    let sent = game.take_out(id);
    assert!(!sent.iter().any(|out| matches!(out, Out::Chunk(_))));
    let decoded = sent.into_iter().filter_map(|out| match out {
        Out::Packet(body) => Clientbound::decode(body.to_vec().leak()).ok(),
        _ => None,
    });
    assert!(!decoded.into_iter().any(|p| world(&p)));
}

#[test]
fn a_fall_that_kills_is_told_as_one() {
    for (height, health, key) in [
        (4.0, 1.0, "death.attack.fall"),
        (30.0, 20.0, "death.fell.accident.generic"),
    ] {
        let (mut game, id) = world(GameType::Survival, &[]);
        let player = &mut game.players.get_mut(&id).unwrap().player;
        player.health = health;
        player.position = [SPAWN[0], FLOOR + height, SPAWN[2]];
        player.on_ground = false;
        // The movement is validated from where the tick started.
        advance(&mut game, &[]);
        game.take_out(id);
        let mut left = height;
        while left > 8.0 {
            left -= 8.0;
            go(&mut game, id, [SPAWN[0], FLOOR + left, SPAWN[2]], false);
            advance(&mut game, &[]);
        }
        go(&mut game, id, SPAWN, true);
        assert_eq!(kill_messages(&packets(&mut game, id)), [key]);
    }
}

#[test]
fn a_hit_resisted_whole_is_no_part_of_a_later_fall() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.add_effect(id, MobEffect::RESISTANCE, Instance::new(100, 4));
    assert!(game.hurt(id, "minecraft:magic", 10.0));
    game.clear_effects(id);
    // Past the hurt cooldown, within the time the tracker remembers.
    ticks(&mut game, 20);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.position = [SPAWN[0], FLOOR + 30.0, SPAWN[2]];
    player.on_ground = false;
    advance(&mut game, &[]);
    game.take_out(id);
    for left in [22.0, 14.0, 6.0, 0.0] {
        go(
            &mut game,
            id,
            [SPAWN[0], FLOOR + left, SPAWN[2]],
            left == 0.0,
        );
        advance(&mut game, &[]);
    }
    let messages = kill_messages(&packets(&mut game, id));
    assert_eq!(messages, ["death.fell.accident.generic"]);
}

#[test]
fn a_fall_off_a_ladder_names_it() {
    let ladder = [0, FLOOR as i32 + 12, 0];
    let (mut game, id) = world(GameType::Survival, &[(ladder, Block::LADDER)]);
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.position = [0.5, FLOOR + 14.0, 0.5];
    player.on_ground = false;
    advance(&mut game, &[]);
    for height in [12.0, 6.0] {
        go(&mut game, id, [0.5, FLOOR + height, 0.5], false);
    }
    game.players.get_mut(&id).unwrap().player.fall_distance = 40.0;
    go(&mut game, id, SPAWN, true);
    let messages = kill_messages(&packets(&mut game, id));
    assert_eq!(messages, ["death.fell.accident.ladder"]);
}

/// The key of the message of a death after these hits.
fn message_key(entries: &[Entry]) -> String {
    let message = death_message(entries, Text::literal("Alex"), None, |_| None);
    match message.to_nbt() {
        Tag::Compound(message) => match message.get("translate") {
            Some(Tag::String(key)) => key.to_string_lossy(),
            other => panic!("no key: {other:?}"),
        },
        other => panic!("not a message: {other:?}"),
    }
}

#[test]
fn the_keys_of_death_messages_are_vanillas() {
    let mut death = Death::default();
    let mut tick = 0;
    let mut checked = 0;
    for line in include_str!("messages.txt").lines() {
        if line.starts_with('#') {
            continue;
        }
        if line == "new" {
            death = Death::default();
            tick = 0;
            continue;
        }
        let mut fields = line.split(' ');
        let mut next = || fields.next().unwrap();
        tick += next().parse::<u32>().unwrap();
        let kind = DAMAGE_TYPE.registry.id(next()).unwrap();
        let damage = next().parse().unwrap();
        let fall_distance = next().parse().unwrap();
        let climbed = next();
        let from = (climbed != "-").then(|| {
            let block = Block::REGISTRY.id(climbed).unwrap();
            let state = (0..=u16::MAX)
                .map_while(BlockState::from_id)
                .find(|state| state.block().id() == block);
            fell_from(state.unwrap())
        });
        let entry = Entry {
            kind,
            damage,
            fall_distance,
            fell_from: from,
            attacker: None,
        };
        death.record(tick, entry);
        assert_eq!(message_key(&death.tracker.entries), next(), "{line}");
        checked += 1;
    }
    assert_eq!(checked, 2000);
}

#[test]
fn the_inventory_is_scattered_and_the_cursed_is_destroyed() {
    let (mut game, id) = world(GameType::Survival, &[]);
    // Keeps the chunk loaded without picking anything up.
    arrive(&mut game, GameType::Spectator, 2);
    give(&mut game, id, 0, "minecraft:stone", None);
    give(&mut game, id, 20, "minecraft:dirt", None);
    give(&mut game, id, 36, "minecraft:iron_boots", None);
    give(&mut game, id, 37, "minecraft:iron_leggings", None);
    give(&mut game, id, 38, "minecraft:iron_chestplate", None);
    give(&mut game, id, 39, "minecraft:iron_helmet", None);
    give(
        &mut game,
        id,
        40,
        "minecraft:shield",
        Some("minecraft:vanishing_curse"),
    );
    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.xp_level, player.xp_total) = (7, 91);
    kill(&mut game, id);
    assert_eq!(filled(&game, id), Vec::<usize>::new());
    assert_eq!(thrown(&game), 6);
    for item in game.items().iter() {
        assert_eq!(item.pickup_delay, 40);
        assert_eq!(item.thrower, None);
        assert_eq!(item.velocity[1], f64::from(0.2_f32));
        let [x, _, z] = item.velocity;
        assert!(x.hypot(z) < 0.5);
    }
    // The dead do not pick up what they dropped.
    ticks(&mut game, 60);
    assert_eq!(thrown(&game), 6);
    clear_orbs(&mut game);
    respawned(&mut game, id);
    let player = &game.players[&id].player;
    assert_eq!((player.xp_level, player.xp_total), (0, 0));
}

#[test]
fn the_scattering_is_vanillas() {
    let mut vanilla = HashMap::new();
    for line in include_str!("scatter.txt").lines() {
        if !line.starts_with('#') {
            let mut fields = line.split(' ');
            let seed: i64 = fields.next().unwrap().parse().unwrap();
            let velocity: Vec<f64> = fields.map(|f| f.parse().unwrap()).collect();
            vanilla.insert(seed, velocity);
        }
    }
    assert_eq!(vanilla.len(), 200);
    let (mut game, id) = world(GameType::Survival, &[]);
    for (seed, velocity) in vanilla {
        game.players.get_mut(&id).unwrap().player.health = 20.0;
        give(&mut game, id, 0, "minecraft:stone", None);
        game.entities.random = LegacyRandom::new(seed);
        let before: Vec<i32> = game.items().iter().map(|item| item.id).collect();
        game.drop_inventory(id);
        let mut new = game.items().iter();
        let item = new.find(|item| !before.contains(&item.id)).unwrap();
        assert_eq!(item.velocity.as_slice(), velocity, "{seed}");
    }
}

#[test]
fn keep_inventory_and_spectators_drop_nothing() {
    for keep in [true, false] {
        let (mut game, id) = world(GameType::Survival, &[]);
        game.rules.keep_inventory = keep;
        if !keep {
            game.players.get_mut(&id).unwrap().player.game_mode = GameType::Spectator;
        }
        give(
            &mut game,
            id,
            3,
            "minecraft:stone",
            Some("minecraft:vanishing_curse"),
        );
        kill(&mut game, id);
        respawned(&mut game, id);
        assert_eq!((thrown(&game), filled(&game, id)), (0, vec![3]));
    }
}

#[test]
fn the_cursor_is_dropped_when_the_body_leaves() {
    for wait in [20, 0] {
        let (mut game, id) = world(GameType::Survival, &[]);
        give(&mut game, id, 0, "minecraft:stone", None);
        let player = &mut game.players.get_mut(&id).unwrap().player;
        let Slot::Stack(stack) =
            std::mem::replace(&mut player.inventory_mut().slots[0], Slot::Empty)
        else {
            panic!("no stack");
        };
        player.inventory_mut().cursor = Some(stack);
        kill(&mut game, id);
        assert_eq!(thrown(&game), 0);
        ticks(&mut game, wait);
        if wait == 0 {
            respawned(&mut game, id);
        }
        assert_eq!(thrown(&game), 1, "after {wait}");
        assert!(game.players[&id].player.inventory().cursor.is_none());
    }
}

#[test]
fn a_respawn_is_for_the_dead_and_happens_once() {
    let (mut game, id, other) = pair();
    game.input(id, Input::ClientCommand(0)).unwrap();
    ticks(&mut game, 2);
    assert_eq!(told(&mut game, id), Vec::<&str>::new());
    // Nor is it remembered for their next death.
    kill(&mut game, id);
    ticks(&mut game, 3);
    assert_eq!(game.players[&id].player.health, 0.0);
    respawned(&mut game, id);
    game.input(id, Input::Loaded).unwrap();

    for wait in [0, 25] {
        let playing = game.players.get_mut(&id).unwrap();
        playing.travel.support_sent = 9;
        let player = &mut playing.player;
        // Starving, so that the timer of the dead is not reset by their food tick.
        (player.exhaustion, player.food_timer, player.food) = (3.0, 5, 0);
        player.position = [3.5, FLOOR, 3.5];
        (player.fall_distance, player.portal_cooldown) = (30.0, 7);
        (player.invulnerable, player.selected_slot) = (true, 5);
        kill(&mut game, id);
        ticks(&mut game, wait);
        game.take_out(id);
        game.take_out(other);
        game.input(id, Input::ClientCommand(0)).unwrap();
        game.input(id, Input::ClientCommand(0)).unwrap();
        ticks(&mut game, 1);
        // Read before the next food tick, which would reset the timer anyway.
        assert_eq!(game.players[&id].player.food_timer, 0);
        ticks(&mut game, 2);
        let own = told(&mut game, id);
        let wanted = ["abilities", "respawn", "position", "experience", "content"];
        let at = own.iter().position(|&n| n == "abilities").unwrap();
        assert_eq!(own[at..at + 5], wanted, "{own:?}");
        assert_eq!(own.iter().filter(|&&n| n == "respawn").count(), 1);
        assert!(own.contains(&"set_health"), "{own:?}");
        let player = &game.players[&id].player;
        assert_eq!((player.health, player.death_time), (20.0, 0));
        assert_eq!((player.fall_distance, player.portal_cooldown), (0.0, 0));
        assert_eq!((player.invulnerable, player.selected_slot), (false, 0));
        assert_eq!((player.exhaustion, player.food_timer), (0.0, 0));
        assert_eq!(game.players[&id].travel.support_sent, 9);
        assert!((player.position[0] - 0.5).abs() <= 10.0);
        assert!(told(&mut game, other).contains(&"add"));
        // The client is not loaded yet: nothing hurts it.
        assert!(!game.hurt(id, "minecraft:generic_kill", 1.0));
        game.input(id, Input::Loaded).unwrap();
        // Nor is the cooldown of the death left.
        assert!(game.hurt(id, "minecraft:cactus", 1.0));
        assert_eq!(game.players[&id].player.health, 19.0);
    }
}

/// The client confirms the position of the respawn before the next tick: it did not walk there
/// from where it died.
#[test]
fn a_respawn_far_from_the_death_is_confirmed_at_once() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.players
        .get_mut(&id)
        .unwrap()
        .place([40.5, FLOOR, 40.5]);
    kill(&mut game, id);
    ticks(&mut game, 25);
    game.take_out(id);
    game.input(id, Input::ClientCommand(0)).unwrap();
    let position = |packet| match packet {
        Clientbound::PlayerPosition(at) => Some(at),
        _ => None,
    };
    let sent = |game: &mut Game| packets(game, id).into_iter().find_map(position);
    let mut told = None;
    for _ in 0..5 {
        advance(&mut game, &[]);
        told = sent(&mut game);
        if told.is_some() {
            break;
        }
    }
    let told = told.expect("no respawn");
    let at = [told.position.x, told.position.y, told.position.z];
    let accept = Input::AcceptTeleport {
        id: told.teleport_id.0,
        position: at,
        rotation: [told.y_rot, told.x_rot],
    };
    game.input(id, accept).unwrap();
    assert!(!game.players[&id].awaiting_teleport());
    assert!(sent(&mut game).is_none(), "teleported again");
    assert_eq!(game.players[&id].player.position, at);
}

/// A player who joins with this file.
fn join_from(game: &mut Game, data: Compound, uuid: u128) -> i32 {
    let spawn = blazerod_world::save::Spawn::default();
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &spawn,
        random_yaw: 0.0,
    };
    let player = Player::join(Some(data), &rules, |_, _| SPAWN).unwrap();
    let arrival = Arrival {
        player: Box::new(player),
        uuid,
        name: "p1".to_owned(),
        properties: Default::default(),
        client: blazerod_protocol::common::serverbound::ClientInformation {
            language: blazerod_protocol::McString("en_us".into()),
            view_distance: 2,
            chat_visibility: blazerod_protocol::common::serverbound::ChatVisibility::Full,
            chat_colors: true,
            model_customisation: 0,
            main_hand: blazerod_protocol::common::serverbound::MainHand::Right,
            text_filtering: false,
            allows_listing: true,
            particle_status: blazerod_protocol::common::serverbound::ParticleStatus::All,
        },
        latency: 0,
        transferred: false,
    };
    game.join(arrival).unwrap()
}

#[test]
fn a_dead_client_is_not_heard_and_a_reconnection_finds_them_dead() {
    let (mut game, id) = world(GameType::Survival, &[]);
    kill(&mut game, id);
    game.input(id, Input::Loaded).unwrap();
    go(&mut game, id, [2.5, FLOOR, 0.5], true);
    assert_eq!(game.players[&id].player.position, SPAWN);
    ticks(&mut game, 7);
    let (uuid, saved) = game.leave(id).unwrap();
    let data = saved.save(uuid);
    assert_eq!(data.get("Health"), Some(&Tag::Float(0.0)));
    assert_eq!(data.get("DeathTime"), Some(&Tag::Short(7)));

    let id = join_from(&mut game, data, uuid);
    ticks(&mut game, 1);
    game.input(id, Input::Loaded).unwrap();
    assert!(!game.hurt(id, "minecraft:generic_kill", 1.0));
    let health = packets(&mut game, id).into_iter().find_map(|p| match p {
        Clientbound::SetHealth(sent) => Some(sent.health),
        _ => None,
    });
    assert_eq!(health, Some(0.0));
    respawned(&mut game, id);
}

#[test]
fn a_hardcore_respawn_is_as_a_spectator() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let other = arrive(&mut game, GameType::Survival, 2);
    game.rules.hardcore = true;
    kill(&mut game, id);
    game.take_out(other);
    respawned(&mut game, id);
    let told = packets(&mut game, other);
    assert!(
        told.iter()
            .any(|p| matches!(p, Clientbound::PlayerInfoUpdate(u)
        if u.actions == player_info::UPDATE_GAME_MODE))
    );
    let player = &game.players[&id].player;
    assert_eq!(player.game_mode, GameType::Spectator);
    assert_eq!(player.previous_game_mode, Some(GameType::Survival));
    assert!(player.abilities.may_fly);
    let changed = packets(&mut game, id).into_iter().any(
        |p| matches!(p, Clientbound::GameEvent(e) if e.event == GameEventKind::ChangeGameMode),
    );
    assert!(changed);
}

#[test]
fn the_dead_lose_sight_of_the_items_and_leave_the_block_they_mined() {
    let (mut game, id, other) = pair();
    give(&mut game, id, 0, "minecraft:stone", None);
    let floor = BlockPos {
        x: 1,
        y: FLOOR as i32 - 1,
        z: 0,
    };
    // Slow enough to mine that the cracks still change long after.
    let at = [floor.x, floor.y, floor.z];
    advance(&mut game, &[(at, Block::STONE.default_state())]);
    let start = Input::Action {
        action: PlayerActionKind::StartDestroyBlock,
        position: floor,
        face: 1,
        sequence: 1,
    };
    game.input(id, start).unwrap();
    kill(&mut game, id);
    ticks(&mut game, 1);
    let item = game.items().iter().next().unwrap().id;
    let removed = |packets: &[Clientbound]| {
        packets.iter().any(|p| {
            matches!(p, Clientbound::RemoveEntities(r) if r.entity_ids.0.contains(&VarInt(item)))
        })
    };
    assert!(!removed(&packets(&mut game, id)));
    ticks(&mut game, 25);
    assert!(removed(&packets(&mut game, id)));
    game.take_out(other);
    ticks(&mut game, 40);
    let cracks = |p: &Clientbound| matches!(p, Clientbound::BlockDestruction(_));
    assert!(!packets(&mut game, other).iter().any(cracks));
}

#[test]
fn a_removed_body_which_leaves_gives_back_no_ticket_twice() {
    let (mut game, id, other) = pair();
    let chunk = game.players[&other].chunk_pos();
    kill(&mut game, id);
    ticks(&mut game, 25);
    game.leave(id).unwrap();
    assert!(game.tickets.centers().any(|center| center == chunk));
}

#[test]
fn a_landing_leaves_nothing_of_the_climb_to_the_next_one() {
    let ladder = [0, FLOOR as i32, 0];
    let trapdoor = Block::OAK_TRAPDOOR
        .default_state()
        .with_property("open", "true")
        .unwrap();
    let edits = [
        (ladder, Block::LADDER.default_state()),
        ([0, FLOOR as i32 + 1, 0], trapdoor),
    ];
    let (mut game, id) = world_of(GameType::Survival, &edits);
    let playing = game.players.get_mut(&id).unwrap();
    playing.player.position = [0.5, FLOOR + 2.0, 0.5];
    playing.player.on_ground = false;
    advance(&mut game, &[]);
    // What was climbed in the air is forgotten on landing.
    go(&mut game, id, [0.5, FLOOR + 1.5, 0.5], false);
    assert!(game.players[&id].damage.climbed.is_some());
    go(&mut game, id, [0.5, FLOOR + 1.0, 0.5], true);
    assert!(game.players[&id].damage.climbed.is_none());
    advance(&mut game, &[]);
    game.take_out(id);
    // On the ground, nothing is climbed.
    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.fall_distance, player.health) = (40.0, 1.0);
    go(&mut game, id, [0.5, FLOOR + 1.0, 0.5], true);
    let messages = kill_messages(&packets(&mut game, id));
    assert_eq!(messages, ["death.fell.accident.generic"]);
}

#[test]
fn every_command_of_the_client_is_an_action() {
    for action in 0..3 {
        let (mut game, id) = world(GameType::Survival, &[]);
        let long_ago = Instant::now() - Duration::from_secs(60);
        game.players.get_mut(&id).unwrap().watch.last_action = long_ago;
        game.input(id, Input::ClientCommand(action)).unwrap();
        assert!(game.players[&id].watch.last_action > long_ago, "{action}");
    }
}

#[test]
fn a_reborn_player_keeps_nothing_of_the_file_of_the_dead() {
    let modifier = compound(vec![
        ("id", Tag::String("test:more".into())),
        ("operation", Tag::String("add_value".into())),
        ("amount", Tag::Double(10.0)),
    ]);
    let max_health = compound(vec![
        ("id", Tag::String("minecraft:max_health".into())),
        ("base", Tag::Double(30.0)),
        ("modifiers", Tag::List(vec![Tag::Compound(modifier)])),
    ]);
    let gone = [
        ("AbsorptionAmount", Tag::Float(4.0)),
        ("active_effects", Tag::List(Vec::new())),
        ("Invulnerable", Tag::Byte(1)),
    ];
    let mut data = compound(gone.to_vec());
    data.insert("Fire", Tag::Short(100));
    data.insert("Air", Tag::Short(3));
    data.insert("Health", Tag::Float(0.0));
    data.insert("attributes", Tag::List(vec![Tag::Compound(max_health)]));
    let spawn = blazerod_world::save::Spawn::default();
    let rules = JoinRules {
        default_game_mode: GameType::Survival,
        forced_game_mode: None,
        dimensions: &[],
        spawn: &spawn,
        random_yaw: 0.0,
    };
    let mut player = Player::join(Some(data), &rules, |_, _| SPAWN).unwrap();
    assert_eq!(player.max_health, 40.0);
    player.reborn();
    assert_eq!(player.max_health, 30.0);
    let saved = player.save(1);
    for (key, _) in gone {
        assert_eq!(saved.get(key), None, "{key}");
    }
    // Always written, as vanilla: the new entity does not burn.
    assert_eq!(saved.get("Fire"), Some(&Tag::Short(0)));
    assert_eq!(saved.get("Air"), Some(&Tag::Short(300)));
    let Some(Tag::List(attributes)) = saved.get("attributes") else {
        panic!("no attributes");
    };
    let Tag::Compound(entry) = &attributes[0] else {
        panic!("not a compound");
    };
    assert_eq!(entry.get("base"), Some(&Tag::Double(30.0)));
    assert_eq!(entry.get("modifiers"), None);
}

#[test]
fn what_the_dead_put_back_in_their_inventory_goes_with_it() {
    let (mut game, id) = world(GameType::Survival, &[]);
    kill(&mut game, id);
    give(&mut game, id, 8, "minecraft:stone", None);
    respawned(&mut game, id);
    assert_eq!(filled(&game, id), Vec::<usize>::new());
}

#[test]
fn a_respawn_gives_the_health_of_the_base_attribute() {
    let (mut game, _) = world(GameType::Survival, &[]);
    let max_health = compound(vec![
        ("id", Tag::String("minecraft:max_health".into())),
        ("base", Tag::Double(30.0)),
    ]);
    let data = compound(vec![
        ("Health", Tag::Float(0.0)),
        ("attributes", Tag::List(vec![Tag::Compound(max_health)])),
    ]);
    let id = join_from(&mut game, data, 2);
    ticks(&mut game, 1);
    game.input(id, Input::ClientCommand(0)).unwrap();
    ticks(&mut game, 3);
    assert_eq!(game.players[&id].player.health, 30.0);
}

/// Without the orbs of the death: thrown at random, one may be where the respawned player takes
/// it back.
fn clear_orbs(game: &mut Game) {
    let ids: Vec<i32> = game.orbs().iter().map(|orb| orb.id).collect();
    game.remove_entities(&ids);
}

/// The experience of the player: level, total and score.
fn experience(game: &Game, id: i32) -> (i32, i32, i32) {
    let player = &game.players[&id].player;
    (player.xp_level, player.xp_total, player.score)
}

#[test]
fn a_death_drops_seven_points_a_level_and_the_respawn_starts_over() {
    // 306,783,379 times 7 does not fit an `int`.
    for (mode, level, dropped) in [
        (GameType::Survival, 0, 0),
        (GameType::Survival, 3, 21),
        (GameType::Survival, 20, 100),
        (GameType::Creative, 20, 100),
        (GameType::Survival, 306_783_378, 100),
        (GameType::Survival, 306_783_379, 0),
    ] {
        let (mut game, id) = world(mode, &[]);
        let player = &mut game.players.get_mut(&id).unwrap().player;
        (player.xp_level, player.xp_total, player.score) = (level, 500, 500);
        player.xp_progress = 0.5;
        let at = player.position;
        packets(&mut game, id);
        kill(&mut game, id);
        let orbs = game.orbs().iter();
        assert_eq!(orbs.map(|o| o.value * o.count).sum::<i32>(), dropped);
        assert!(game.orbs().iter().all(|o| o.position == at));
        // The dead do not take them back.
        ticks(&mut game, 5);
        assert_eq!(experience(&game, id), (level, 500, 500));
        clear_orbs(&mut game);
        respawned(&mut game, id);
        assert_eq!(experience(&game, id), (0, 0, 0));
        assert_eq!(game.players[&id].player.xp_progress, 0.0);
        let told = packets(&mut game, id)
            .into_iter()
            .any(|packet| matches!(packet, Clientbound::SetExperience(sent) if sent.total.0 == 0));
        assert!(told);
    }
}

#[test]
fn keep_inventory_and_spectators_keep_their_experience() {
    for (mode, keep) in [(GameType::Survival, true), (GameType::Spectator, false)] {
        let (mut game, id) = world(mode, &[]);
        game.rules.keep_inventory = keep;
        let player = &mut game.players.get_mut(&id).unwrap().player;
        (player.xp_level, player.xp_total, player.score) = (20, 500, 500);
        kill(&mut game, id);
        assert!(game.orbs().is_empty(), "{mode:?}");
        respawned(&mut game, id);
        assert_eq!(experience(&game, id), (20, 500, 500), "{mode:?}");
    }
}

#[test]
fn the_first_of_equal_falls_and_of_equal_climbs_is_taken() {
    let entry = |kind, damage, fall_distance, fell_from| Entry {
        kind: DAMAGE_TYPE.registry.id(kind).unwrap(),
        damage,
        fall_distance,
        fell_from,
        attacker: None,
    };
    // The damage of the entry chosen: each case gives its hits different ones.
    let chosen = |entries: &[Entry]| most_significant_fall(entries).map(|entry| entry.damage);
    let magic = |damage| entry("minecraft:magic", damage, 0.0, None);
    let fall = |damage, distance| entry("minecraft:fall", damage, distance, None);
    let void = |damage| entry("minecraft:out_of_world", damage, 0.0, None);
    let climb = |damage, from| entry("minecraft:magic", damage, 0.0, Some(from));
    // The hit before the first of the longest falls.
    let falls = [magic(1.0), fall(2.0, 10.0), magic(3.0), fall(4.0, 10.0)];
    assert_eq!(chosen(&falls), Some(1.0));
    let voids = [magic(1.0), void(2.0), magic(3.0), void(4.0)];
    assert_eq!(chosen(&voids), Some(1.0));
    // The first entry has none before it.
    assert_eq!(chosen(&[fall(2.0, 10.0), magic(3.0)]), Some(2.0));
    let climbs = [climb(6.0, "ladder"), climb(6.0, "vines")];
    let first = most_significant_fall(&climbs).and_then(|entry| entry.fell_from);
    assert_eq!(first, Some("ladder"));
    // Five is not enough, for a fall or a climb.
    assert_eq!(chosen(&[magic(1.0), fall(2.0, 5.0)]), None);
    assert_eq!(chosen(&[climb(5.0, "ladder")]), None);
    assert_eq!(chosen(&[fall(1.0, 5.0), climb(6.0, "ladder")]), Some(6.0));
}
