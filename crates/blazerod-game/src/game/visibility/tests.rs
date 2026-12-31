//! Who sees whom, and when. The content of each tick's packets is compared with `ServerEntity`
//! outside the repository (PR for #15).

use crate::entity_data::INVISIBLE;
use std::sync::Arc;

use blazerod_data::{Item, MobEffect};
use blazerod_nbt::Compound;
use blazerod_protocol::common::serverbound::{ChatVisibility, ParticleStatus};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::serverbound::PlayerActionKind;
use blazerod_protocol::{BlockPos, McString};
use blazerod_world::save::{Difficulty, Spawn};

use super::*;
use crate::effect::Instance;
use crate::game::tests::advance;
use crate::game::{Arrival, CommandRules, Input, Rules};
use crate::inventory::{Slot, Stack};
use crate::player::JoinRules;

mod equipment;

const SPAWN: [f64; 3] = [0.5, -60.0, 0.5];

/// No creature comes by itself in it ([`crate::game::tests::wild`]).
pub(in crate::game) fn game(view_distance: i32, percentage: i32) -> Game {
    let rules = Rules {
        hardcore: false,
        difficulty: Difficulty::Easy,
        difficulty_locked: false,
        online_mode: false,
        max_players: 20,
        view_distance,
        simulation_distance: 10,
        entity_broadcast_range_percentage: percentage,
        spawn: Spawn::default(),
        allow_flight: false,
        player_idle_timeout: 0,
        max_world_size: 29_999_984,
        max_chained_neighbor_updates: 1_000_000,
        spawn_protection: 16,
        game_mode: GameType::Survival,
        keep_inventory: false,
        server_data: None,
    };
    crate::game::tests::tame(Game::new(rules, 0))
}

/// Arrived, with no chunk sent yet.
fn join(game: &mut Game, uuid: u128, mode: GameType) -> i32 {
    arrive(game, uuid, mode, None)
}

fn arrive(game: &mut Game, uuid: u128, mode: GameType, file: Option<Compound>) -> i32 {
    let rules = JoinRules {
        default_game_mode: mode,
        forced_game_mode: Some(mode),
        dimensions: &[],
        spawn: &Spawn::default(),
        random_yaw: 0.0,
    };
    let client = ClientInformation {
        language: McString("en_us".into()),
        view_distance: 32,
        chat_visibility: ChatVisibility::Full,
        chat_colors: true,
        model_customisation: 0,
        main_hand: MainHand::Right,
        text_filtering: false,
        allows_listing: true,
        particle_status: ParticleStatus::All,
    };
    let player = Player::join(file, &rules, |_, _| SPAWN).unwrap();
    let arrival = Arrival {
        player: Box::new(player),
        uuid,
        name: format!("p{uuid}"),
        properties: Default::default(),
        client,
        latency: 0,
        transferred: false,
    };
    game.join(arrival).unwrap()
}

/// Ticks until the pending chunks of `id` have gone out.
pub(in crate::game) fn send_chunks(game: &mut Game, id: i32) {
    for _ in 0..200 {
        advance(game);
        game.input(id, Input::ChunkBatch(64.0)).unwrap();
    }
    for id in game.ids() {
        game.take_out(id);
    }
}

/// Joined, loaded, chunks received.
pub(in crate::game) fn enter(game: &mut Game, uuid: u128, mode: GameType) -> i32 {
    let id = join(game, uuid, mode);
    game.input(id, Input::Loaded).unwrap();
    let accept = Input::AcceptTeleport {
        id: 1,
        position: SPAWN,
        rotation: [0.0; 2],
    };
    game.input(id, accept).unwrap();
    send_chunks(game, id);
    id
}

/// One step, preceded by a placement if the goal is far: validation is not the subject.
fn walk(game: &mut Game, id: i32, position: [f64; 3], on_ground: bool) {
    let playing = game.players.get_mut(&id).unwrap();
    let from = playing.player.position;
    if (from[0] - position[0]).abs() > 1.0 {
        playing.place(position);
    }
    let input = Input::Move {
        position: Some(position),
        rotation: None,
        on_ground,
    };
    game.input(id, input).unwrap();
    game.input(id, Input::TickEnd).unwrap();
    game.update_view(id);
}

/// The names of the packets about other entities that `id` receives.
fn seen(game: &mut Game, id: i32) -> Vec<String> {
    const NAMES: [&str; 12] = [
        "BundleDelimiter",
        "AddEntity",
        "SetEntityData",
        "UpdateAttributes",
        "RemoveEntities",
        "MoveEntityPos",
        "MoveEntityPosRot",
        "MoveEntityRot",
        "EntityPositionSync",
        "RotateHead",
        "SetEntityMotion",
        "SwingAnimation",
    ];
    let out = game.take_out(id);
    let name = |out: &Out| {
        let Out::Packet(body) = out else {
            return None;
        };
        let packet = format!("{:?}", Clientbound::decode(body).unwrap());
        let end = packet.find(['(', ' ']).unwrap_or(packet.len());
        NAMES
            .contains(&&packet[..end])
            .then(|| packet[..end].to_owned())
    };
    out.iter().filter_map(name).collect()
}

fn appears(packets: &[String]) -> bool {
    packets.iter().any(|p| p == "AddEntity")
}

fn removed(packets: &[String]) -> bool {
    packets.iter().any(|p| p == "RemoveEntities")
}

#[test]
fn a_newcomer_appears_at_once_and_sees_the_others_once_its_chunks_are_sent() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = join(&mut game, 2, GameType::Survival);
    let shown = seen(&mut game, alice);
    assert_eq!(shown[0], "BundleDelimiter");
    assert_eq!(shown[1], "AddEntity");
    assert_eq!(shown.last().unwrap(), "BundleDelimiter");
    assert_eq!(seen(&mut game, bob), Vec::<String>::new());

    game.input(bob, Input::Loaded).unwrap();
    send_chunks(&mut game, bob);
    // With nobody moving, vanilla does not re-examine either.
    advance(&mut game);
    assert!(!appears(&seen(&mut game, bob)));
    walk(&mut game, alice, SPAWN, true);
    assert!(appears(&seen(&mut game, bob)));
}

#[test]
fn a_player_leaves_sight_beyond_the_view_and_comes_back() {
    // View distance 2: 32 blocks.
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    walk(&mut game, bob, [32.5, -60.0, 0.5], true);
    advance(&mut game);
    assert!(!removed(&seen(&mut game, alice)));
    walk(&mut game, bob, [33.0, -60.0, 0.5], true);
    assert!(removed(&seen(&mut game, alice)));
    // Each one stops seeing the other.
    assert!(removed(&seen(&mut game, bob)));
    advance(&mut game);
    assert_eq!(seen(&mut game, alice), Vec::<String>::new());
    walk(&mut game, bob, [4000.0, -60.0, 0.5], true);
    walk(&mut game, bob, SPAWN, true);
    assert!(appears(&seen(&mut game, alice)));
}

#[test]
fn the_broadcast_range_percentage_shortens_the_sight() {
    // 10% of 512 blocks: 51, under the view of 10 chunks.
    let mut game = game(10, 10);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    walk(&mut game, bob, [51.4, -60.0, 0.5], true);
    assert!(!removed(&seen(&mut game, alice)));
    walk(&mut game, bob, [51.6, -60.0, 0.5], true);
    assert!(removed(&seen(&mut game, alice)));
}

#[test]
fn spectators_are_only_seen_by_spectators() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let ghost = join(&mut game, 2, GameType::Spectator);
    assert!(!appears(&seen(&mut game, alice)));
    let other = enter(&mut game, 3, GameType::Spectator);
    game.input(ghost, Input::Loaded).unwrap();
    let accept = Input::AcceptTeleport {
        id: 1,
        position: SPAWN,
        rotation: [0.0; 2],
    };
    game.input(ghost, accept).unwrap();
    walk(&mut game, ghost, SPAWN, false);
    assert!(appears(&seen(&mut game, other)));
    assert!(!appears(&seen(&mut game, alice)));
}

#[test]
fn a_departure_takes_the_player_out_of_sight_on_both_sides() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    game.leave(bob);
    assert_eq!(seen(&mut game, alice), ["RemoveEntities"]);
    advance(&mut game);
    assert_eq!(seen(&mut game, alice), Vec::<String>::new());
}

#[test]
fn a_change_is_encoded_once_and_shared() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    let carol = enter(&mut game, 3, GameType::Survival);
    for id in game.ids() {
        game.take_out(id);
    }
    game.input(carol, Input::Punch).unwrap();
    let body = |out: Vec<Out>| match out.as_slice() {
        [Out::Packet(body)] => body.clone(),
        other => panic!("{other:?}"),
    };
    let (to_alice, to_bob) = (body(game.take_out(alice)), body(game.take_out(bob)));
    assert!(Arc::ptr_eq(&to_alice, &to_bob));
    // Not to the one who swings, and not twice in a row (`SwingState`).
    assert!(game.take_out(carol).is_empty());
}

#[test]
fn an_arm_swings_again_only_past_half_of_the_swing() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    let mut shown = Vec::new();
    for tick in 0..10 {
        game.input(bob, Input::Punch).unwrap();
        advance(&mut game);
        if seen(&mut game, alice).iter().any(|p| p == "SwingAnimation") {
            shown.push(tick);
        }
    }
    // A 6-tick swing: refused until it is more than 3 ticks into it.
    assert_eq!(shown, [0, 4, 8]);
}

fn flags(game: &mut Game, id: i32) -> Vec<(u8, EntityValue<'static>)> {
    let mut values = Vec::new();
    for out in game.take_out(id) {
        let Out::Packet(body) = out else { continue };
        if let Clientbound::SetEntityData(data) = Clientbound::decode(&body).unwrap() {
            values.extend(data.values.into_iter().filter_map(|(i, v)| match v {
                EntityValue::Byte(v) => Some((i, EntityValue::Byte(v))),
                EntityValue::Pose(v) => Some((i, EntityValue::Pose(v))),
                _ => None,
            }));
        }
    }
    values
}

#[test]
fn sneaking_and_sprinting_wait_for_the_client_to_have_loaded() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = join(&mut game, 2, GameType::Survival);
    send_chunks(&mut game, bob);
    // `send_chunks` exceeds the 60 ticks: another player, without them.
    let carol = join(&mut game, 3, GameType::Survival);
    advance(&mut game);
    game.take_out(alice);
    game.input(carol, Input::Sneak(true)).unwrap();
    let sprint = Input::Command(PlayerCommandAction::StartSprinting);
    game.input(carol, sprint).unwrap();
    advance(&mut game);
    advance(&mut game);
    assert_eq!(flags(&mut game, alice), []);
    game.input(carol, Input::Loaded).unwrap();
    game.input(carol, Input::Sneak(true)).unwrap();
    advance(&mut game);
    // The flag on the tick it arrives, the pose after `doTick`.
    assert_eq!(flags(&mut game, alice), [(0, EntityValue::Byte(2))]);
    advance(&mut game);
    let crouching = [(6, EntityValue::Pose(Pose::Crouching))];
    assert_eq!(flags(&mut game, alice), crouching);
}

#[test]
fn a_jump_is_sent_at_once_with_its_speed() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    for _ in 0..3 {
        walk(&mut game, bob, SPAWN, true);
        advance(&mut game);
    }
    seen(&mut game, alice);
    // Two jumps one tick apart in parity: both go out immediately.
    let mut shown = Vec::new();
    for y in [-59.6, -60.0, -60.0, -59.6] {
        walk(&mut game, bob, [0.5, y, 0.5], y == -60.0);
        advance(&mut game);
        shown.push(seen(&mut game, alice));
    }
    assert_eq!(shown[0], ["SetEntityMotion", "EntityPositionSync"]);
    assert_eq!(shown[3], ["EntityPositionSync"]);
}

#[test]
fn the_pitch_is_bounded() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let input = Input::Move {
        position: None,
        rotation: Some([540.0, 120.0]),
        on_ground: true,
    };
    game.input(alice, input).unwrap();
    let (_, player) = game.leave(alice).unwrap();
    assert_eq!((player.yaw, player.pitch), (-180.0, 90.0));
}

#[test]
fn a_spawn_position_reaches_the_newcomer() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    join(&mut game, 2, GameType::Survival);
    let out = game.take_out(alice);
    let add = out.iter().find_map(|out| {
        let Out::Packet(body) = out else { return None };
        match Clientbound::decode(body).unwrap() {
            Clientbound::AddEntity(add) => Some(add),
            _ => None,
        }
    });
    let add = add.unwrap();
    assert_eq!([add.position.x, add.position.y, add.position.z], SPAWN);
}

#[test]
fn the_head_follows_a_tick_later() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    let input = Input::Move {
        position: None,
        rotation: Some([90.0, 0.0]),
        on_ground: true,
    };
    game.input(bob, input).unwrap();
    let mut shown = Vec::new();
    for _ in 0..4 {
        advance(&mut game);
        shown.extend(seen(&mut game, alice));
    }
    let turned = shown.iter().position(|p| p == "MoveEntityRot").unwrap();
    let head = shown.iter().position(|p| p == "RotateHead").unwrap();
    assert!(turned < head, "{shown:?}");
}

#[test]
fn a_flying_player_does_not_crouch() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Creative);
    game.input(bob, Input::Flying(true)).unwrap();
    game.input(bob, Input::Sneak(true)).unwrap();
    advance(&mut game);
    advance(&mut game);
    assert_eq!(flags(&mut game, alice), [(0, EntityValue::Byte(2))]);
}

/// Leaves the view and comes back: the others' appearance is sent to them again.
fn look_again(game: &mut Game, id: i32) -> Vec<Clientbound<'static>> {
    // Out of range, but close enough that the already received chunks stay tracked.
    walk(game, id, [-32.5, -60.0, 0.5], true);
    game.take_out(id);
    walk(game, id, SPAWN, true);
    packets(game, id)
}

fn packets(game: &mut Game, id: i32) -> Vec<Clientbound<'static>> {
    let decode = |out| match out {
        Out::Packet(body) | Out::Signed(body, _) => {
            Some(Clientbound::decode(body.to_vec().leak()).unwrap())
        }
        Out::Chunk(_) => None,
    };
    game.take_out(id).into_iter().filter_map(decode).collect()
}

fn appeared_at(packets: &[Clientbound]) -> [f64; 3] {
    let add = packets.iter().find_map(|packet| match packet {
        Clientbound::AddEntity(add) => Some(add.position),
        _ => None,
    });
    let at = add.unwrap();
    [at.x, at.y, at.z]
}

#[test]
fn an_appearance_after_an_announced_move_is_at_the_new_position() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    let moved = [2.5, -60.0, 0.5];
    walk(&mut game, bob, moved, true);
    // Before the announcement: still where the others know them to be.
    assert_eq!(appeared_at(&look_again(&mut game, alice)), SPAWN);
    advance(&mut game);
    assert_eq!(appeared_at(&look_again(&mut game, alice)), moved);
}

#[test]
fn an_appearance_after_a_command_carries_it_before_any_tick() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    let sprinting = |packets: &[Clientbound]| {
        packets.iter().any(|packet| {
            matches!(packet, Clientbound::UpdateAttributes(update)
                if update.attributes.0.iter().any(|a| !a.modifiers.0.is_empty()))
        })
    };
    assert!(!sprinting(&look_again(&mut game, alice)));
    let sprint = Input::Command(PlayerCommandAction::StartSprinting);
    game.input(bob, sprint).unwrap();
    assert!(sprinting(&look_again(&mut game, alice)));
}

/// The velocities that `id` receives.
fn pushes(game: &mut Game, id: i32) -> Vec<[f64; 3]> {
    let push = |packet| match packet {
        Clientbound::SetEntityMotion(motion) => {
            let v = motion.movement;
            Some([v.x, v.y, v.z])
        }
        _ => None,
    };
    packets(game, id).into_iter().filter_map(push).collect()
}

#[test]
fn a_sprinting_jump_pushes_along_the_yaw_before_the_packet() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    let turned = Input::Move {
        position: None,
        rotation: Some([90.0, 0.0]),
        on_ground: true,
    };
    game.input(bob, turned).unwrap();
    let sprint = Input::Command(PlayerCommandAction::StartSprinting);
    game.input(bob, sprint).unwrap();
    advance(&mut game);
    game.take_out(alice);
    let jump = Input::Move {
        position: Some([0.5, -59.6, 0.5]),
        rotation: Some([0.0, 0.0]),
        on_ground: false,
    };
    game.input(bob, jump).unwrap();
    advance(&mut game);
    let [[x, y, z]] = pushes(&mut game, alice)[..] else {
        panic!("an expected velocity");
    };
    // Toward -x: the yaw of 90 degrees from before the packet.
    assert!((x + 0.2).abs() < 0.001, "{x}");
    assert!((y - 0.42).abs() < 0.001 && z.abs() < 0.001, "{y} {z}");
}

#[test]
fn leaving_the_ground_downwards_is_not_a_jump() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    walk(&mut game, bob, SPAWN, true);
    advance(&mut game);
    game.take_out(alice);
    walk(&mut game, bob, [0.5, -60.5, 0.5], false);
    advance(&mut game);
    assert_eq!(pushes(&mut game, alice), Vec::<[f64; 3]>::new());
}

#[test]
fn two_punches_in_the_same_tick_both_swing() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    game.take_out(alice);
    game.input(bob, Input::Punch).unwrap();
    game.input(bob, Input::Punch).unwrap();
    // `SwingState.startIfAble`: a swing that has not yet lived a tick refuses nothing.
    assert_eq!(seen(&mut game, alice), ["SwingAnimation"; 2]);
}

#[test]
fn a_drop_swings_the_arm() {
    let mut game = game(2, 100);
    let alice = enter(&mut game, 1, GameType::Survival);
    let bob = enter(&mut game, 2, GameType::Survival);
    let stack = Stack::new(
        Item::from_name("minecraft:stone").unwrap(),
        1,
        Compound::new(),
    );
    let playing = game.players.get_mut(&bob).unwrap();
    playing.player.inventory_mut().slots[0] = Slot::Stack(stack);
    game.take_out(alice);
    let drop = Input::Action {
        action: PlayerActionKind::DropItem,
        position: BlockPos { x: 0, y: 0, z: 0 },
        face: 0,
        sequence: 0,
    };
    game.input(bob, drop).unwrap();
    assert!(seen(&mut game, alice).contains(&"SwingAnimation".to_owned()));
}

#[test]
fn a_spectator_is_shown_invisible_to_the_others() {
    let mut game = game(2, 100);
    let ghost = enter(&mut game, 1, GameType::Spectator);
    let other = enter(&mut game, 2, GameType::Spectator);
    let invisible = |packets: Vec<Clientbound>| {
        packets.into_iter().any(|packet| {
            matches!(packet, Clientbound::SetEntityData(data)
                if data.entity_id == ghost
                    && data.values.contains(&(FLAGS, EntityValue::Byte(INVISIBLE as i8))))
        })
    };
    assert!(invisible(look_again(&mut game, other)));
}

#[test]
fn gamemode_hides_a_new_spectator_at_the_next_movement_and_shows_them_again() {
    let mut game = game(2, 100);
    game.set_command_rules(CommandRules {
        operators: [(1, 2)].into(),
        ..CommandRules::default()
    });
    let changing = enter(&mut game, 1, GameType::Creative);
    let watching = enter(&mut game, 2, GameType::Survival);
    walk(&mut game, watching, SPAWN, true);
    walk(&mut game, watching, [0.55, SPAWN[1], SPAWN[2]], true);
    assert!(seen(&mut game, watching).contains(&"AddEntity".to_owned()));
    // Who sees whom is examined again when one of them moves, as in vanilla.
    let change = |game: &mut Game, mode: &str, x: f64| {
        let command = Input::ChatCommand(format!("gamemode {mode}"));
        game.input(changing, command).unwrap();
        advance(game);
        let before = game.take_out(watching);
        walk(game, watching, [x, SPAWN[1], SPAWN[2]], true);
        advance(game);
        (before, game.take_out(watching))
    };
    let (before, moved) = change(&mut game, "spectator", 0.6);
    assert!(!before.iter().any(|out| is(out, "RemoveEntities")));
    assert!(moved.iter().any(|out| is(out, "RemoveEntities")));
    let (_, shown) = change(&mut game, "survival", 0.7);
    assert!(shown.iter().any(|out| is(out, "AddEntity")));
    // Shown again, they are not left invisible.
    let invisible = |out: &Out| match out {
        Out::Packet(body) => matches!(
            Packet::decode(body),
            Ok(Packet::SetEntityData(data))
                if data.values.contains(&(FLAGS, EntityValue::Byte(INVISIBLE as i8)))
        ),
        _ => false,
    };
    advance(&mut game);
    let after = game.take_out(watching);
    assert!(!shown.iter().chain(&after).any(invisible));
}

fn is(out: &Out, name: &str) -> bool {
    matches!(out, Out::Packet(body)
        if format!("{:?}", Packet::decode(body).unwrap()).starts_with(name))
}

/// What [`Game::reconsider`] is to apply, asked of every player, as `ChunkMap.move` does.
fn every_pair(game: &Game, id: i32) -> Vec<(i32, i32)> {
    let (range, server_view) = (game.tracking_range(), game.rules.view_distance);
    let mut changed = Vec::new();
    for &other in game.players.keys().filter(|&&other| other != id) {
        for (viewer, target) in [(other, id), (id, other)] {
            let held = game.tracker.sees(viewer).any(|seen| seen == target);
            let (from, to) = (&game.players[&viewer], &game.players[&target]);
            if visible(from, to, range, server_view) != held {
                changed.push((viewer, target));
            }
        }
    }
    changed
}

/// Both ways of finding the players to look at, on random arrivals, departures, deaths,
/// respawns, spectators and movements, grouped then far apart.
#[test]
fn who_sees_whom_is_what_asking_every_player_gives() {
    // Calls which listed the neighbours, and calls which walked the players.
    let mut ways = [0; 2];
    for (seed, side) in [(1u64, 40.0), (2, 90.0), (3, 2000.0)] {
        let mut state = seed;
        let mut random = move |below: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (state >> 33) as usize % below
        };
        let mut game = game(2, 100);
        let (mut ids, mut uuid, mut found) = (Vec::new(), 0, 0);
        for _ in 0..300 {
            if ids.len() < 3 || ids.len() < 14 && random(8) == 0 {
                uuid += 1;
                let id = join(&mut game, uuid, GameType::Survival);
                game.input(id, Input::Loaded).unwrap();
                ids.push(id);
            }
            let id = ids[random(ids.len())];
            let dead = game.players[&id].player.health <= 0.0;
            match random(12) {
                0 if ids.len() > 3 => {
                    game.leave(id);
                    ids.retain(|&other| other != id);
                }
                1 if !dead => {
                    game.hurt(id, "minecraft:generic", 1000.0);
                }
                2 => game.input(id, Input::ClientCommand(0)).unwrap(),
                3 => {
                    let player = &mut game.players.get_mut(&id).unwrap().player;
                    player.game_mode = match player.game_mode {
                        GameType::Spectator => GameType::Survival,
                        _ => GameType::Spectator,
                    };
                }
                4 | 5 => {
                    for _ in 0..25 {
                        advance(&mut game);
                        game.input(id, Input::ChunkBatch(64.0)).unwrap();
                    }
                }
                what if !dead => {
                    let mut to = game.players[&id].player.position;
                    for axis in [0, 2] {
                        to[axis] = if what < 8 {
                            random(side as usize) as f64 + 0.5
                        } else {
                            to[axis] + random(9) as f64 / 10.0 - 0.4
                        };
                    }
                    walk(&mut game, id, to, true);
                }
                _ => {}
            }
            // Not only the one who moved: the others may have changes waiting.
            for &id in &ids {
                let expected = every_pair(&game, id);
                found += expected.len();
                ways[usize::from(game.neighbours(id).is_none())] += 1;
                assert_eq!(game.changed_pairs(id), expected, "seed {seed}");
            }
            for &id in &ids {
                game.take_out(id);
            }
        }
        assert!(found > 100, "seed {seed}: only {found} changes met");
    }
    assert!(ways.iter().all(|&calls| calls > 100), "{ways:?}");
}

#[test]
fn haste_shortens_a_swing_and_mining_fatigue_lengthens_it() {
    for (effects, wanted) in [
        (&[(MobEffect::HASTE, 0)][..], vec![0, 3, 6, 9]),
        (&[(MobEffect::HASTE, 5)][..], (0..10).collect()),
        (&[(MobEffect::MINING_FATIGUE, 0)][..], vec![0, 5]),
        // The strongest of the two, and fatigue counts for nothing against it.
        (
            &[
                (MobEffect::MINING_FATIGUE, 4),
                (MobEffect::HASTE, 0),
                (MobEffect::CONDUIT_POWER, 3),
            ][..],
            vec![0, 2, 4, 6, 8],
        ),
    ] {
        let mut game = game(2, 100);
        let alice = enter(&mut game, 1, GameType::Survival);
        let bob = enter(&mut game, 2, GameType::Survival);
        for &(effect, amplifier) in effects {
            game.add_effect(bob, effect, Instance::new(100, amplifier));
        }
        let mut shown = Vec::new();
        for tick in 0..10 {
            game.input(bob, Input::Punch).unwrap();
            advance(&mut game);
            if seen(&mut game, alice).iter().any(|p| p == "SwingAnimation") {
                shown.push(tick);
            }
        }
        assert_eq!(shown, wanted, "{effects:?}");
    }
}
