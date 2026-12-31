use std::sync::Arc;

use blazerod_data::Block;
use blazerod_protocol::McString;
use blazerod_protocol::common::serverbound::{
    ChatVisibility, ClientInformation, MainHand, ParticleStatus,
};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::Pose;
use blazerod_protocol::play::serverbound::PlayerCommandAction;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::save::{Difficulty, Spawn};

use super::*;

mod hostile;
use crate::entity_data::{SHIFT, SPRINT, SWIMMING};
use crate::game::{Arrival, Game, Input, Out, Rules};
use crate::loaded_chunks::LoadedChunk;
use crate::player::{JoinRules, Player};

/// The top of the ground.
pub(in crate::game) const FLOOR: f64 = -60.0;
pub(in crate::game) const SPAWN: [f64; 3] = [0.5, FLOOR, 0.5];

/// One tick, with the requested flat chunks returned with `edits` placed in them.
pub(in crate::game) fn advance(game: &mut Game, edits: &[([i32; 3], BlockState)]) {
    let stone = vec![Layer {
        height: 4,
        block: Block::STONE,
    }];
    advance_in(game, (stone, 0), edits);
}

/// [`advance`] over these layers.
pub(in crate::game) fn advance_layers(game: &mut Game, layers: Vec<Layer>) {
    advance_in(game, (layers, 0), &[]);
}

/// [`advance`] in the biome of this id.
pub(in crate::game) fn advance_biome(
    game: &mut Game,
    biome: u16,
    edits: &[([i32; 3], BlockState)],
) {
    let stone = vec![Layer {
        height: 4,
        block: Block::STONE,
    }];
    advance_in(game, (stone, biome), edits);
}

fn advance_in(
    game: &mut Game,
    (layers, biome): (Vec<Layer>, u16),
    edits: &[([i32; 3], BlockState)],
) {
    let biomes = blazerod_data::synced::WORLDGEN_BIOME.registry.entries.len() as u16;
    let generator = FlatSettings { layers, biome }.generator(-64, 384, biomes);
    let light = Arc::new(generator.light(true));
    for (pos, wanted) in game.take_chunk_requests() {
        if !wanted {
            continue;
        }
        let mut chunk = generator.generate(pos);
        for &([x, y, z], state) in edits {
            if (x >> 4, z >> 4) == (pos.x, pos.z) {
                chunk.set_block(x, y, z, state);
            }
        }
        let loaded = LoadedChunk::new(chunk, light.clone());
        game.chunk_loaded(pos, Ok(Arc::new(loaded)));
    }
    game.tick();
}

/// A player joined, loaded, their teleport confirmed, in a modified flat world.
pub(in crate::game) fn world(mode: GameType, edits: &[([i32; 3], Block)]) -> (Game, i32) {
    let states: Vec<_> = edits
        .iter()
        .map(|&(at, b)| (at, b.default_state()))
        .collect();
    world_of(mode, &states)
}

pub(in crate::game) fn world_of(mode: GameType, edits: &[([i32; 3], BlockState)]) -> (Game, i32) {
    let (mut game, id) = entered(mode);
    advance(&mut game, edits);
    game.take_out(id);
    (game, id)
}

/// With no chunks yet.
pub(in crate::game) fn entered(mode: GameType) -> (Game, i32) {
    let mut game = game_seeing(2);
    let id = arrive(&mut game, mode, 1);
    (game, id)
}

/// No creature comes by itself in it ([`crate::game::tests::wild`]).
pub(in crate::game) fn game_seeing(view_distance: i32) -> Game {
    crate::game::tests::tame(Game::new(
        Rules {
            hardcore: false,
            difficulty: Difficulty::Easy,
            difficulty_locked: false,
            online_mode: false,
            max_players: 200,
            view_distance,
            simulation_distance: 10,
            entity_broadcast_range_percentage: 100,
            spawn: Spawn::default(),
            allow_flight: false,
            player_idle_timeout: 0,
            max_world_size: 29_999_984,
            max_chained_neighbor_updates: 1_000_000,
            spawn_protection: 16,
            game_mode: GameType::Survival,
            keep_inventory: false,
            server_data: None,
        },
        0,
    ))
}

/// A player joins at spawn, their teleport confirmed and their client loaded.
pub(in crate::game) fn arrive(game: &mut Game, mode: GameType, uuid: u128) -> i32 {
    let spawn = Spawn::default();
    let rules = JoinRules {
        default_game_mode: mode,
        forced_game_mode: Some(mode),
        dimensions: &[],
        spawn: &spawn,
        random_yaw: 0.0,
    };
    let player = Player::join(None, &rules, |_, _| SPAWN).unwrap();
    arrive_as(game, player, uuid)
}

pub(in crate::game) fn arrive_as(game: &mut Game, player: Player, uuid: u128) -> i32 {
    let arrival = Arrival {
        player: Box::new(player),
        uuid,
        name: format!("p{uuid}"),
        properties: Default::default(),
        client: ClientInformation {
            language: McString("en_us".into()),
            view_distance: game.rules.view_distance as i8,
            chat_visibility: ChatVisibility::Full,
            chat_colors: true,
            model_customisation: 0,
            main_hand: MainHand::Right,
            text_filtering: false,
            allows_listing: true,
            particle_status: ParticleStatus::All,
        },
        latency: 0,
        transferred: false,
    };
    let id = game.join(arrival).unwrap();
    let position = game.players[&id].player.position;
    let accept = Input::AcceptTeleport {
        id: 1,
        position,
        rotation: [0.0; 2],
    };
    game.input(id, accept).unwrap();
    game.input(id, Input::Loaded).unwrap();
    id
}

/// A position packet, alone in its client tick.
/// A position packet, alone in its client tick.
pub(in crate::game) fn go(game: &mut Game, id: i32, position: [f64; 3], on_ground: bool) {
    let input = Input::Move {
        position: Some(position),
        rotation: None,
        on_ground,
    };
    game.input(id, input).unwrap();
    game.input(id, Input::TickEnd).unwrap();
}

pub(in crate::game) fn at(game: &Game, id: i32) -> [f64; 3] {
    game.players[&id].player.position
}

/// The pending packets, decoded.
pub(in crate::game) fn packets(game: &mut Game, id: i32) -> Vec<Clientbound<'static>> {
    let decode = |out| match out {
        Out::Packet(body) | Out::Signed(body, _) => {
            Some(Clientbound::decode(body.to_vec().leak()).unwrap())
        }
        Out::Chunk(_) => None,
    };
    game.take_out(id).into_iter().filter_map(decode).collect()
}

fn teleported(game: &mut Game, id: i32) -> bool {
    packets(game, id)
        .iter()
        .any(|p| matches!(p, Clientbound::PlayerPosition(_)))
}

fn along(x: f64) -> [f64; 3] {
    [x, FLOOR, 0.5]
}

#[test]
fn too_fast_a_move_is_undone_and_packets_of_a_tick_add_up() {
    let (mut game, id) = world(GameType::Creative, &[]);
    go(&mut game, id, along(10.4), true);
    assert_eq!(at(&game, id), along(10.4));
    // Two packets in the same server tick: 200, that is 14 blocks from its start.
    go(&mut game, id, along(14.6), true);
    assert_eq!(at(&game, id), along(14.6));
    advance(&mut game, &[]);
    game.take_out(id);
    go(&mut game, id, along(24.7), true);
    assert_eq!(at(&game, id), along(14.6));
    assert!(teleported(&mut game, id));
}

#[test]
fn without_player_movement_check_no_move_is_too_quick() {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.set_movement_check(false);
    go(&mut game, id, along(60.4), true);
    assert_eq!(at(&game, id), along(60.4));
    assert!(!teleported(&mut game, id));
    // Beyond what the server replays along one axis.
    advance(&mut game, &[]);
    game.take_out(id);
    go(&mut game, id, along(124.5), true);
    assert_eq!(at(&game, id), along(60.4));
    assert!(teleported(&mut game, id));
}

#[test]
fn more_than_five_packets_count_as_one() {
    let (mut game, id) = world(GameType::Creative, &[]);
    for _ in 0..5 {
        go(&mut game, id, SPAWN, true);
    }
    // The sixth: only 10 blocks, not 24.
    go(&mut game, id, along(11.0), true);
    assert_eq!(at(&game, id), SPAWN);
}

#[test]
fn a_move_the_blocks_refuse_is_undone() {
    let wall = [([2, -60, 0], Block::STONE), ([2, -59, 0], Block::STONE)];
    let cases = [
        // Through the wall: "moved wrongly", forgiven for creative and spectator.
        (GameType::Survival, 3.5, false),
        (GameType::Creative, 3.5, true),
        (GameType::Spectator, 3.5, true),
        // Into the wall: a new collision, except for those without physics.
        (GameType::Creative, 2.5, false),
        (GameType::Spectator, 2.5, true),
        // A remainder under a quarter block against the wall passes, without going into it.
        (GameType::Survival, 1.69, true),
    ];
    for (mode, x, accepted) in cases {
        let (mut game, id) = world(mode, &wall);
        go(&mut game, id, along(x), true);
        let expected = if accepted { along(x) } else { SPAWN };
        assert_eq!(at(&game, id), expected, "{mode:?} {x}");
        assert_eq!(teleported(&mut game, id), !accepted, "{mode:?} {x}");
    }
}

#[test]
fn who_is_inside_a_block_may_walk_out() {
    let inside = [([0, -60, 0], Block::STONE)];
    let (mut game, id) = world(GameType::Survival, &inside);
    // The block holds back the simulation, but the start was touching it and the target is free.
    go(&mut game, id, along(2.0), true);
    assert_eq!(at(&game, id), along(2.0));
}

#[test]
fn a_chunk_not_arrived_holds_nothing() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let far = [1000.5, FLOOR, 0.5];
    game.players.get_mut(&id).unwrap().place(far);
    // Below the ground: free as long as the chunk is not there, and the fall does not count.
    go(&mut game, id, [1000.5, FLOOR - 3.0, 0.5], false);
    assert_eq!(at(&game, id), [1000.5, FLOOR - 3.0, 0.5]);
    assert_eq!(game.players[&id].player.fall_distance, 0.0);
}

#[test]
fn jumps_add_up_and_a_teleport_stops_them() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let sprint = Input::Command(PlayerCommandAction::StartSprinting);
    game.input(id, sprint).unwrap();
    go(&mut game, id, SPAWN, true);
    let mut z = 0.5;
    let mut jump = |game: &mut Game| {
        // On the ground according to the client, which the server tick had undone.
        go(game, id, [0.5, FLOOR, z], true);
        z += 0.3;
        go(game, id, [0.5, FLOOR + 0.42, z], false);
        advance(game, &[]);
        go(game, id, [0.5, FLOOR, z], true);
        advance(game, &[]);
        game.players[&id].body.velocity
    };
    let first = jump(&mut game);
    let second = jump(&mut game);
    // Yaw 0: toward +z. What remains of a jump adds to the next one.
    assert!(first[2] > 0.04, "{first:?}");
    assert!(second[2] > first[2], "{second:?} {first:?}");
    go(&mut game, id, [30.0, FLOOR, z], true);
    assert_eq!(game.players[&id].body.velocity, [0.0; 3]);
}

#[test]
fn sneaking_does_not_walk_off_an_edge() {
    // No more ground from x = 2.
    let hole: Vec<_> = (2..8)
        .flat_map(|x| (-64..-60).flat_map(move |y| (-2..3).map(move |z| [x, y, z])))
        .map(|pos| (pos, Block::AIR))
        .collect();
    for (sneaking, accepted) in [(false, true), (true, false)] {
        let (mut game, id) = world(GameType::Survival, &hole);
        go(&mut game, id, along(1.5), true);
        game.input(id, Input::Sneak(sneaking)).unwrap();
        go(&mut game, id, along(3.0), true);
        assert_eq!(at(&game, id) == along(3.0), accepted, "{sneaking}");
    }
}

#[test]
fn who_stands_on_air_gets_the_blocks_below_again() {
    let (mut game, id) = world(GameType::Survival, &[]);
    let high = [0.5, -50.0, 0.5];
    game.players.get_mut(&id).unwrap().place(high);
    let updates = |game: &mut Game| {
        go(game, id, high, true);
        let sent = packets(game, id);
        let blocks = sent.into_iter().filter_map(|p| match p {
            Clientbound::BlockUpdate(update) => Some((update.position, update.state)),
            _ => None,
        });
        blocks.collect::<Vec<_>>()
    };
    // `lastSupportedBlocksSend` starts at 0: nothing before 200 ticks.
    assert!(updates(&mut game).is_empty());
    for _ in 0..200 {
        advance(&mut game, &[]);
    }
    let below = BlockPos { x: 0, y: -51, z: 0 };
    assert_eq!(updates(&mut game), [(below, VarInt(0))]);
    assert!(updates(&mut game).is_empty());
}

#[test]
fn the_fall_and_the_speed_leave_with_the_player() {
    let (mut game, id) = world(GameType::Survival, &[]);
    game.players.get_mut(&id).unwrap().place([0.5, -50.0, 0.5]);
    go(&mut game, id, [0.5, -53.0, 0.5], false);
    assert_eq!(game.players[&id].player.fall_distance, 3.0);
    go(&mut game, id, [0.5, FLOOR, 0.5], true);
    assert_eq!(game.players[&id].player.fall_distance, 0.0);
    go(&mut game, id, [0.5, FLOOR + 0.4, 0.5], false);
    let (_, player) = game.leave(id).unwrap();
    assert_eq!(player.motion, [0.0, f64::from(0.42_f32), 0.0]);
}

#[test]
fn lava_halves_a_fall() {
    let lava = [([0, -59, 0], Block::LAVA)];
    let (mut game, id) = world(GameType::Survival, &lava);
    let playing = game.players.get_mut(&id).unwrap();
    playing.place([0.5, -58.0, 0.5]);
    go(&mut game, id, [0.5, -59.0, 0.5], false);
    assert_eq!(game.players[&id].player.fall_distance, 0.5);
}

#[test]
fn an_endless_position_or_speed_never_hangs_the_server() {
    let endless = f64::INFINITY;
    for position in [[endless, FLOOR, 0.5], [0.5, -endless, 0.5]] {
        let (mut game, id) = world(GameType::Survival, &[]);
        go(&mut game, id, position, false);
        assert_eq!(at(&game, id), SPAWN);
        assert!(teleported(&mut game, id));
        let accept = Input::AcceptTeleport {
            id: 2,
            position,
            rotation: [0.0; 2],
        };
        game.input(id, accept).unwrap();
        assert_eq!(at(&game, id), SPAWN);
    }

    let (mut game, id) = world(GameType::Survival, &[]);
    for position in [[f64::NAN, FLOOR, 0.5], [0.5, f64::NAN, 0.5]] {
        let input = Input::Move {
            position: Some(position),
            rotation: None,
            on_ground: true,
        };
        assert!(game.input(id, input).is_err());
    }

    // An oversized velocity, sneaking at the edge: no endless back-off and no sweep.
    let (mut game, id) = world(GameType::Survival, &[]);
    game.input(id, Input::Sneak(true)).unwrap();
    for speed in [endless, f64::NAN, 1.0e12] {
        game.players.get_mut(&id).unwrap().body.velocity = [speed, -0.1, speed];
        game.tick();
        assert_eq!(at(&game, id), SPAWN);
    }
}

/// A line of `vectors.txt`: a world, then packets and what the real server does with them. In the 7
/// worlds with water, the vertical velocity (and `on_ground` for one of them) is ours and not
/// vanilla's, whose swimming movement is not ported (#186).
fn replay(line: &str) -> Result<(), String> {
    let (start, script) = line.split_once(" |").ok_or("line")?;
    let mut fields = start.split(' ');
    let mut next = || fields.next().ok_or("field");
    let double = |t: &str| u64::from_str_radix(t, 16).map(f64::from_bits);
    let number = |t: &str| t.parse::<i64>().map_err(|_| "number");
    let angle = |t: &str| number(t).map(|bits| f32::from_bits(bits as u32));
    let mode = [
        GameType::Survival,
        GameType::Creative,
        GameType::Adventure,
        GameType::Spectator,
    ][number(next()?)? as usize];
    let mut at = [0.0; 3];
    for value in &mut at {
        *value = double(next()?).map_err(|e| e.to_string())?;
    }
    let on_ground = next()? == "1";
    let yaw = angle(next()?)?;
    let mut blocks = Vec::new();
    let state = |id: i64| BlockState::from_id(id as u16).ok_or("state");
    for block in fields {
        // `f,edge,state`: a five by five floor at y = -1, cut off before `x = edge`.
        let floor = block.strip_prefix("f,");
        let p: Vec<i64> = floor
            .unwrap_or(block)
            .split(',')
            .map(number)
            .collect::<Result<_, _>>()?;
        if floor.is_some() {
            for x in (-2..=2).filter(|&x| i64::from(x) < p[0]) {
                for z in -2..=2 {
                    blocks.push(([x, -1, z], state(p[1])?));
                }
            }
        } else {
            blocks.push(([p[0] as i32, p[1] as i32, p[2] as i32], state(p[3])?));
        }
    }

    // An empty world: all its blocks are in the line.
    let (mut game, id) = entered(mode);
    // The recording is of the player alone: no plant of the case grows during the replay.
    game.set_random_tick_speed(0);
    advance_in(&mut game, (Vec::new(), 0), &blocks);
    let playing = game.players.get_mut(&id).unwrap();
    playing.place(at);
    playing.travel = Travel::new(at);
    playing.player.on_ground = on_ground;
    playing.player.yaw = yaw;
    playing.player.pitch = 0.0;
    playing.ticks = 1000;
    playing.body.velocity = [0.0; 3];
    playing.player.fall_distance = 0.0;
    game.take_out(id);

    for (step, op) in script.split_whitespace().enumerate() {
        let (action, expected) = op.split_once('=').ok_or("result")?;
        let (kind, argument) = action.split_at(1);
        let sent_before = game.players[&id].out.len();
        let input = match kind {
            "S" => Some(Input::Sneak(argument == "1")),
            "R" => Some(Input::Command(if argument == "1" {
                PlayerCommandAction::StartSprinting
            } else {
                PlayerCommandAction::StopSprinting
            })),
            "A" => {
                let playing = &game.players[&id];
                Some(Input::AcceptTeleport {
                    id: playing.travel.teleport.id,
                    position: playing.player.position,
                    rotation: [playing.player.yaw, playing.player.pitch],
                })
            }
            "M" => {
                let p: Vec<&str> = argument.split(',').collect();
                let coordinate = |i: usize| double(p[i]).map_err(|e| e.to_string());
                Some(Input::Move {
                    position: Some([coordinate(0)?, coordinate(1)?, coordinate(2)?]),
                    rotation: Some([angle(p[3])?, 0.0]),
                    on_ground: p[4] == "1",
                })
            }
            _ => {
                game.tick();
                None
            }
        };
        if let Some(input) = input {
            game.input(id, input).map_err(|_| "kicked")?;
            game.input(id, Input::TickEnd).map_err(|_| "kicked")?;
        }

        let playing = &game.players[&id];
        let [mut told, mut blocks] = [0, 0];
        for out in &playing.out[sent_before.min(playing.out.len())..] {
            if let Out::Packet(body) = out {
                match Clientbound::decode(body) {
                    Ok(Clientbound::PlayerPosition(_)) => told = 1,
                    Ok(Clientbound::BlockUpdate(_)) => blocks += 1,
                    _ => {}
                }
            }
        }
        let bits = |v: f64| format!("{:x}", v.to_bits());
        let [x, y, z] = playing.player.position;
        let [vx, vy, vz] = playing.body.velocity;
        let found = [
            bits(x),
            bits(y),
            bits(z),
            u8::from(playing.player.on_ground).to_string(),
            bits(vx),
            bits(vy),
            bits(vz),
            bits(playing.player.fall_distance),
            told.to_string(),
            blocks.to_string(),
        ]
        .join(",");
        if found != expected {
            return Err(format!(
                "packet {step} {action}: {found} instead of {expected}"
            ));
        }
    }
    Ok(())
}

#[test]
fn the_vectors_of_vanilla_match_to_the_bit() {
    let lines = include_str!("vectors.txt").lines();
    let failures: Vec<String> = lines
        .enumerate()
        .filter_map(|(n, line)| replay(line).err().map(|e| format!("{}: {e}", n + 1)))
        .collect();
    assert!(
        failures.is_empty(),
        "{} failures, including {:#?}",
        failures.len(),
        &failures[..failures.len().min(8)]
    );
}

fn pose(game: &Game, id: i32) -> Pose {
    game.players[&id].body.pose
}

/// Walks from `from` to `to` step by step, one tick per step, without being set back.
fn walk(game: &mut Game, id: i32, from: f64, to: f64) {
    for step in 1..=10 {
        let x = from + (to - from) * f64::from(step) / 10.0;
        go(game, id, along(x), true);
        game.tick();
        assert_eq!(at(game, id), along(x));
    }
    assert!(!teleported(game, id));
}

/// Top slabs above x 2 to 5: a block and a half of space.
fn low_ceiling() -> Vec<([i32; 3], BlockState)> {
    let slab = Block::STONE_SLAB.default_state();
    let top = slab.with_property("type", "top").unwrap();
    (2..=5).map(|x| ([x, -59, 0], top)).collect()
}

#[test]
fn a_player_stays_crouched_until_there_is_room_to_stand() {
    let (mut game, id) = world_of(GameType::Survival, &low_ceiling());
    game.input(id, Input::Sneak(true)).unwrap();
    game.tick();
    walk(&mut game, id, 0.5, 3.5);
    game.input(id, Input::Sneak(false)).unwrap();
    game.tick();
    assert_eq!(pose(&game, id), Pose::Crouching);
    walk(&mut game, id, 3.5, 4.5);
    walk(&mut game, id, 4.5, 0.5);
    assert_eq!(pose(&game, id), Pose::Standing);
}

#[test]
fn a_player_saved_under_a_low_ceiling_crouches_or_crawls() {
    let low: Vec<_> = low_ceiling()
        .into_iter()
        .map(|([x, y, z], state)| ([x - 3, y, z], state))
        .collect();
    let (mut game, id) = world_of(GameType::Survival, &low);
    assert_eq!(pose(&game, id), Pose::Crouching);
    walk(&mut game, id, 0.5, 1.5);
    let (mut game, id) = world(GameType::Survival, &[([0, -59, 0], Block::STONE)]);
    assert_eq!(pose(&game, id), Pose::Swimming);
    walk(&mut game, id, 0.5, 2.5);
    assert_eq!(pose(&game, id), Pose::Standing);
}

/// A pool of two blocks of water, covered from x 3: a one-block tunnel.
fn pool() -> Vec<([i32; 3], Block)> {
    (-1..=8)
        .flat_map(|x| {
            let above = if x < 3 { Block::WATER } else { Block::STONE };
            [([x, -60, 0], Block::WATER), ([x, -59, 0], above)]
        })
        .collect()
}

#[test]
fn a_sprinting_player_swims_through_a_one_block_tunnel() {
    let (mut game, id) = world(GameType::Survival, &pool());
    assert_eq!(pose(&game, id), Pose::Standing);
    game.input(id, Input::Command(PlayerCommandAction::StartSprinting))
        .unwrap();
    game.tick();
    assert_eq!(pose(&game, id), Pose::Swimming);
    assert!(game.players[&id].body.data.flag(SWIMMING));
    walk(&mut game, id, 0.5, 6.5);
    // Without sprinting they no longer swim, but stay prone for lack of room.
    game.input(id, Input::Command(PlayerCommandAction::StopSprinting))
        .unwrap();
    game.tick();
    assert!(!game.players[&id].body.data.flag(SWIMMING));
    assert_eq!(pose(&game, id), Pose::Swimming);
    walk(&mut game, id, 6.5, 0.5);
    assert_eq!(pose(&game, id), Pose::Standing);
}

#[test]
fn swimming_needs_the_eyes_to_start_and_water_to_go_on() {
    let start = || Input::Command(PlayerCommandAction::StartSprinting);
    // Water at the feet only: one sprints.
    let (mut game, id) = world(GameType::Survival, &[([0, -60, 0], Block::WATER)]);
    game.input(id, start()).unwrap();
    game.tick();
    assert_eq!(pose(&game, id), Pose::Standing);
    // In flight, never.
    let (mut game, id) = world(GameType::Creative, &pool());
    game.input(id, Input::Flying(true)).unwrap();
    game.input(id, start()).unwrap();
    game.tick();
    assert_eq!(pose(&game, id), Pose::Standing);
    // Out of the water, one stands up again.
    let (mut game, id) = world(GameType::Creative, &pool());
    game.input(id, start()).unwrap();
    game.tick();
    go(&mut game, id, [0.5, -55.0, 0.5], false);
    game.tick();
    assert_eq!(pose(&game, id), Pose::Standing);
}

#[test]
fn a_spectator_is_never_on_the_ground() {
    let (mut game, id) = world(GameType::Spectator, &[]);
    go(&mut game, id, along(1.0), true);
    game.tick();
    assert!(!game.players[&id].player.on_ground);
}

#[test]
fn a_fall_through_water_or_a_ladder_is_forgotten_on_the_way() {
    // On the packet, the ladder only forgets the fall from before the movement, water its own too.
    // The tick replays the path, and the ladder then forgets everything.
    for (block, on_packet, on_tick) in [
        (Block::WATER, 0.0, 0.0),
        (Block::LADDER, 6.0, 0.0),
        (Block::AIR, 8.0, 8.0),
    ] {
        let (mut game, id) = world(GameType::Creative, &[([0, -55, 0], block)]);
        for y in [-50.0, -52.0] {
            go(&mut game, id, [0.5, y, 0.5], false);
            game.tick();
        }
        go(&mut game, id, [0.5, -58.0, 0.5], false);
        let fall = |game: &Game| game.players[&id].player.fall_distance;
        assert_eq!(fall(&game), on_packet, "{block:?}");
        game.tick();
        assert_eq!(fall(&game), on_tick, "{block:?}");
    }
}

#[test]
fn a_resting_player_still_sees_its_chunk_change() {
    let (mut game, id) = world(GameType::Survival, &[]);
    for _ in 0..3 {
        game.tick();
    }
    assert!(game.players[&id].travel.rest.is_some());
    // The same chunk comes back with a block at eye height.
    let origin = ChunkPos { x: 0, z: 0 };
    game.chunks.want(origin, false);
    game.chunks.want(origin, true);
    let ceiling = Block::STONE.default_state();
    advance(&mut game, &[([0, -59, 0], ceiling)]);
    assert_eq!(pose(&game, id), Pose::Swimming);
}

// The thresholds, on both sides.

#[test]
fn the_fifth_packet_of_a_tick_still_adds_up() {
    let (mut game, id) = world(GameType::Creative, &[]);
    for _ in 0..4 {
        go(&mut game, id, SPAWN, true);
    }
    // 21 blocks: allowed with five packets (500), not with one (100).
    go(&mut game, id, along(21.5), true);
    assert_eq!(at(&game, id), along(21.5));
}

#[test]
fn a_quarter_of_a_block_is_the_widest_gap_forgiven() {
    let pillar = [([1, -60, 1], Block::STONE), ([1, -59, 1], Block::STONE)];
    // The block stops the server at x = 0.7; the target itself is free.
    for (gap, accepted) in [(0.249, true), (0.255, false)] {
        let (mut game, id) = world(GameType::Survival, &pillar);
        go(&mut game, id, [0.5, FLOOR, 0.75], true);
        let target = [0.7 + gap, FLOOR, 0.7];
        go(&mut game, id, target, true);
        assert_eq!(at(&game, id) == target, accepted, "{gap}");
    }
}

#[test]
fn a_teleport_is_sent_again_after_twenty_ticks() {
    let (mut game, id) = world(GameType::Creative, &[]);
    go(&mut game, id, along(30.0), true);
    assert!(teleported(&mut game, id));
    let sent = game.players[&id].ticks;
    for (later, again) in [(20, false), (21, true)] {
        game.players.get_mut(&id).unwrap().ticks = sent + later;
        go(&mut game, id, SPAWN, true);
        assert_eq!(teleported(&mut game, id), again, "{later}");
    }
}

#[test]
fn teleport_ids_start_again_after_the_largest() {
    let (mut game, id) = world(GameType::Creative, &[]);
    let playing = game.players.get_mut(&id).unwrap();
    playing.travel.teleport.id = i32::MAX - 2;
    playing.teleport();
    assert_eq!(playing.travel.teleport.id, i32::MAX - 1);
    playing.teleport();
    assert_eq!(playing.travel.teleport.id, 0);
}

#[test]
fn the_blocks_below_are_sent_again_every_two_hundred_ticks_at_most() {
    let (mut game, id) = world(GameType::Survival, &[]);
    for (ticks, sent) in [(199, false), (200, true), (399, false), (400, true)] {
        let playing = game.players.get_mut(&id).unwrap();
        playing.ticks = ticks;
        playing.resend_support(&game.chunks);
        assert_eq!(!packets(&mut game, id).is_empty(), sent, "{ticks}");
    }
}

#[test]
fn a_server_tick_keeps_six_tenths_of_a_flyers_rise() {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.input(id, Input::Flying(true)).unwrap();
    game.players.get_mut(&id).unwrap().body.velocity = [0.0, 0.5, 0.0];
    game.tick();
    assert_eq!(game.players[&id].body.velocity[1], 0.3);
}

#[test]
fn a_fall_slower_than_gravity_does_not_bounce() {
    let (mut game, id) = world(GameType::Survival, &[([0, -61, 0], Block::SLIME_BLOCK)]);
    game.players.get_mut(&id).unwrap().body.velocity = [0.0, -0.05, 0.0];
    game.tick();
    assert!(game.players[&id].body.velocity[1] < -0.07);
}

#[test]
fn a_fall_of_exactly_a_step_no_longer_holds_to_the_edge() {
    let hole: Vec<_> = (2..8)
        .flat_map(|x| (-64..-60).flat_map(move |y| (-2..3).map(move |z| [x, y, z])))
        .map(|pos| (pos, Block::AIR))
        .collect();
    let (mut game, id) = world(GameType::Survival, &hole);
    go(&mut game, id, along(1.5), true);
    game.input(id, Input::Sneak(true)).unwrap();
    let player = &mut game.players.get_mut(&id).unwrap().player;
    player.on_ground = false;
    player.fall_distance = f64::from(STEP);
    go(&mut game, id, along(3.0), false);
    assert_eq!(at(&game, id), along(3.0));
}

#[test]
fn water_at_the_feet_hides_the_slowness_of_the_block_below() {
    for (here, factor) in [(Block::WATER, 1.0), (Block::AIR, 0.4)] {
        let edits = [([0, -61, 0], Block::SOUL_SAND), ([0, -60, 0], here)];
        let (game, id) = world(GameType::Survival, &edits);
        let found = game.players[&id].speed_factor(&game.chunks);
        assert_eq!(found, factor, "{here:?}");
    }
}

#[test]
fn a_move_is_ignored_while_the_client_still_loads() {
    let (mut game, id) = world(GameType::Creative, &[]);
    game.players.get_mut(&id).unwrap().loading = 1;
    go(&mut game, id, along(2.0), true);
    assert_eq!(at(&game, id), SPAWN);
}

#[test]
fn swimming_goes_on_with_the_eyes_out_of_the_water() {
    let (mut game, id) = world(GameType::Creative, &pool());
    let start = Input::Command(PlayerCommandAction::StartSprinting);
    game.input(id, start).unwrap();
    game.tick();
    go(&mut game, id, [0.5, -58.3, 0.5], false);
    game.tick();
    assert!(game.players[&id].body.data.flag(SWIMMING));
}

#[test]
fn a_spectator_stands_wherever_the_low_box_fits() {
    let edits = [([0, -59, 0], Block::STONE)];
    let (game, id) = world(GameType::Spectator, &edits);
    assert_eq!(pose(&game, id), Pose::Standing);
}

/// Places the player without going through a packet.
pub(in crate::game) fn put(game: &mut Game, id: i32, position: [f64; 3]) {
    game.players.get_mut(&id).unwrap().player.position = position;
}

fn leveled(level: &'static str) -> BlockState {
    let water = Block::WATER.default_state();
    water.with_property("level", level).unwrap()
}

/// Sprints for one tick, and says whether they started swimming.
fn swims(game: &mut Game, id: i32) -> bool {
    let start = Input::Command(PlayerCommandAction::StartSprinting);
    game.input(id, start).unwrap();
    game.tick();
    game.players[&id].body.data.flag(SWIMMING)
}

#[test]
fn the_pose_is_judged_where_the_tick_leads_before_the_player_is_put_back() {
    let (mut game, id) = world(GameType::Survival, &[([0, -57, 0], Block::STONE)]);
    // The head sticks 0.05 into the block, which the tick's fall clears.
    let position = [0.5, -58.75, 0.5];
    put(&mut game, id, position);
    game.tick();
    assert_eq!(pose(&game, id), Pose::Standing);
    assert_eq!(at(&game, id), position);
}

#[test]
fn water_is_felt_a_thousandth_inside_the_box_and_under_its_surface() {
    let water = Block::WATER.default_state();
    let edits = [([-1, -60, 0], water), ([1, -60, 0], water)];
    let (mut game, id) = world_of(GameType::Survival, &edits);
    for (x, wet) in [
        (0.2995, false),
        (0.2985, true),
        (0.7005, false),
        (0.7015, true),
    ] {
        put(&mut game, id, [x, FLOOR, 0.5]);
        game.tick();
        assert_eq!(game.players[&id].body.wet.water, wet, "{x}");
    }
    // A thread of water a ninth of a block deep.
    let (mut game, id) = world_of(GameType::Survival, &[([0, -60, 0], leveled("7"))]);
    for (up, wet) in [(0.2, false), (0.05, true)] {
        put(&mut game, id, [0.5, FLOOR + up, 0.5]);
        game.tick();
        assert_eq!(game.players[&id].body.wet.water, wet, "{up}");
    }
}

#[test]
fn the_eyes_of_each_pose_are_at_their_own_height() {
    // Sneaking, at 1.27: under a surface at 1.33 blocks.
    let edits = [
        ([0, -60, 0], Block::WATER.default_state()),
        ([0, -59, 0], leveled("5")),
    ];
    let (mut game, id) = world_of(GameType::Survival, &edits);
    game.input(id, Input::Sneak(true)).unwrap();
    game.tick();
    assert_eq!(pose(&game, id), Pose::Crouching);
    assert!(swims(&mut game, id));
    // Prone, at 0.4: under a surface at 0.44 block.
    let edits = [
        ([0, -60, 0], leveled("4")),
        ([0, -59, 0], Block::STONE.default_state()),
    ];
    let (mut game, id) = world_of(GameType::Survival, &edits);
    assert_eq!(pose(&game, id), Pose::Swimming);
    assert!(swims(&mut game, id));
}

#[test]
fn only_the_water_of_the_column_of_the_feet_reaches_the_eyes() {
    let water = Block::WATER.default_state();
    let edits = [
        ([0, -60, 0], leveled("4")),
        ([1, -60, 0], water),
        ([1, -59, 0], water),
    ];
    let (mut game, id) = world_of(GameType::Survival, &edits);
    put(&mut game, id, [0.8, FLOOR, 0.5]);
    assert!(!swims(&mut game, id));
}

#[test]
fn a_source_under_a_solid_face_fills_its_block_for_the_eyes() {
    // The eyes at 0.92 of their cell: above the 8/9 of a free source.
    for (level, expected) in [("0", true), ("1", false)] {
        let edits = [
            ([0, -60, 0], Block::WATER.default_state()),
            ([0, -59, 0], leveled(level)),
            ([0, -58, 0], Block::STONE.default_state()),
        ];
        let (mut game, id) = world_of(GameType::Survival, &edits);
        put(&mut game, id, [0.5, -59.7, 0.5]);
        assert_eq!(swims(&mut game, id), expected, "{level}");
    }
}

#[test]
fn a_spectator_never_falls_back_to_crouching() {
    // A block and a half: sneaking they would fit, but a spectator keeps their pose.
    let slab = Block::STONE_SLAB.default_state();
    let top = slab.with_property("type", "top").unwrap();
    let (mut game, id) = world_of(GameType::Spectator, &[([0, -59, 0], top)]);
    game.tick();
    assert_eq!(pose(&game, id), Pose::Standing);
}

#[test]
fn a_refused_move_next_to_a_missing_chunk_keeps_the_support() {
    let (mut game, id) = world(GameType::Survival, &[]);
    go(&mut game, id, SPAWN, true);
    let carried = game.players[&id].travel.carried;
    assert!(carried.is_some());
    game.chunks.want(ChunkPos { x: -1, z: 0 }, false);
    go(&mut game, id, [0.5, FLOOR - 0.5, 0.5], false);
    assert!(teleported(&mut game, id));
    assert_eq!(game.players[&id].travel.carried, carried);
}

#[test]
fn a_block_is_judged_only_the_first_time_a_tick_meets_it() {
    // A ladder ends a fall which crosses its middle; a cobweb would as soon as the box is in it.
    let ladder = Block::LADDER.default_state();
    // The first step grazes the cell of the ladder, the second crosses it through its middle.
    for (from, steps, left) in [
        (0.5, &[0.75, 1.5, 2.5][..], 4.0),
        (0.5, &[1.5, 2.5][..], 0.0),
        // Standing still, the middle crosses nothing, and the cell is judged anyway.
        (1.5, &[1.5, 2.5][..], 4.0),
    ] {
        let (mut game, id) = world_of(GameType::Creative, &[([1, -55, 0], ladder)]);
        put(&mut game, id, [from, -55.0, 0.5]);
        game.tick();
        game.players.get_mut(&id).unwrap().player.fall_distance = 4.0;
        for &x in steps {
            go(&mut game, id, [x, -55.0, 0.5], false);
        }
        game.tick();
        assert_eq!(game.players[&id].player.fall_distance, left, "{steps:?}");
    }
}

fn fall(game: &mut Game, id: i32) -> &mut f64 {
    &mut game.players.get_mut(&id).unwrap().player.fall_distance
}

#[test]
fn what_the_moves_met_is_forgotten_by_a_teleport_and_by_a_resting_tick() {
    let web = Block::COBWEB.default_state();
    let ladder = Block::LADDER.default_state();
    // A teleport forgets the ladder crossed just before it.
    let (mut game, id) = world_of(GameType::Creative, &[([1, -55, 0], ladder)]);
    put(&mut game, id, [0.5, -55.0, 0.5]);
    game.tick();
    *fall(&mut game, id) = 4.0;
    go(&mut game, id, [2.5, -55.0, 0.5], false);
    go(&mut game, id, [500.0, -55.0, 0.5], false);
    assert!(teleported(&mut game, id));
    game.tick();
    assert_eq!(*fall(&mut game, id), 4.0);
    // At rest, the skipped tick also forgets the cells already judged.
    let (mut game, id) = world_of(GameType::Survival, &[([0, -60, 0], web)]);
    for _ in 0..3 {
        game.tick();
    }
    assert!(game.players[&id].travel.rest.is_some());
    go(&mut game, id, SPAWN, true);
    game.tick();
    *fall(&mut game, id) = 4.0;
    go(&mut game, id, along(0.6), false);
    game.tick();
    assert_eq!(*fall(&mut game, id), 0.0);
}

/// A long path from spawn.
fn long() -> Input {
    Input::Move {
        position: Some([20.0, FLOOR, 20.0]),
        rotation: None,
        on_ground: true,
    }
}

#[test]
fn costly_moves_make_the_rest_wait_for_the_next_tick() {
    let (mut game, id) = world(GameType::Creative, &[]);
    for step in 0..40 {
        assert!(!game.must_wait(id, &long()), "an honest burst goes through");
        go(&mut game, id, along(f64::from(step % 2) * 0.2), true);
    }
    let mut read = 0;
    while !game.must_wait(id, &long()) && read < 200 {
        go(&mut game, id, along(f64::from(read % 2) * 8.0), true);
        read += 1;
    }
    // Everything waits, to keep the order.
    assert!(read < 100 && game.must_wait(id, &Input::TickEnd), "{read}");
    advance(&mut game, &[]);
    assert!(!game.must_wait(id, &long()));
}

#[test]
fn a_refused_move_costs_as_much() {
    let wall = [([2, -60, 0], Block::STONE), ([2, -59, 0], Block::STONE)];
    let (mut game, id) = world(GameType::Survival, &wall);
    let (spent, load) = (game.players[&id].travel.spent, game.load);
    go(&mut game, id, along(8.0), true);
    assert_eq!(at(&game, id), SPAWN);
    let price = game.players[&id].travel.spent - spent;
    assert!(price > 400 && game.load - load == price, "{price}");
}

fn players<const N: usize>() -> (Game, [i32; N]) {
    let mut game = game_seeing(2);
    let ids = std::array::from_fn(|i| arrive(&mut game, GameType::Creative, i as u128 + 1));
    advance(&mut game, &[]);
    (game, ids)
}

/// A movement from spawn to `by` away from it.
fn toward(by: [f64; 3]) -> Input {
    Input::Move {
        position: Some([0, 1, 2].map(|a| SPAWN[a] + by[a])),
        rotation: None,
        on_ground: true,
    }
}

#[test]
fn a_loaded_tick_serves_who_waits_oldest_first() {
    let (mut game, [idle, a, b, gone]) = players();
    // It also waits if it would cause the limit to be exceeded.
    game.load = ALL - 1;
    assert!(game.must_wait(a, &long()));
    game.load = ALL;
    assert!(game.must_wait(a, &long()) && game.must_wait(gone, &long()));
    assert!(game.must_wait(b, &long()));
    // One that no longer waits leaves the queue, and one that does not wait never gets a turn.
    for (served, other) in [(a, b), (b, a)] {
        advance(&mut game, &[]);
        game.load = ALL;
        assert_eq!(game.turn, Some(served));
        assert!(game.must_wait(other, &long()), "only one at a time");
        assert!(!game.must_wait(served, &long()));
        // They ask again: to the back of the queue.
        game.turn = None;
        assert!(game.must_wait(served, &long()));
        game.turn = Some(served);
    }
    assert!(!game.queue.contains(&idle) && !game.queue.contains(&gone));
}

#[test]
fn a_loaded_tick_still_reads_the_short_moves() {
    let (mut game, [_, id]) = players();
    game.load = ALL;
    let short = toward([0.2, 0.0, 0.0]);
    let far = toward([12.0, 0.0, 0.0]);
    assert!(!game.must_wait(id, &short) && !game.must_wait(id, &far));
    // Sneaking on the ground, edge back-off counts.
    game.input(id, Input::Sneak(true)).unwrap();
    assert!(game.must_wait(id, &far));
    // Except in mid-fall, where the edge does not hold back.
    let player = &mut game.players.get_mut(&id).unwrap().player;
    (player.on_ground, player.fall_distance) = (false, 3.0);
    assert!(!game.must_wait(id, &far));
    // Once their share is used up, even a step waits.
    for step in 0..3 {
        assert!(!game.must_wait(id, &short), "{step}");
        go(&mut game, id, along(f64::from(step % 2) * 0.2), true);
    }
    assert!(game.must_wait(id, &short));
    // What costs nothing goes through, even after a packet more expensive than the share.
    game.players.get_mut(&id).unwrap().travel.spent = SHARE + 1;
    assert!(!game.must_wait(id, &Input::TickEnd));
    // The next tick starts from zero again.
    advance(&mut game, &[]);
    assert!(game.load < ALL);
    assert!(!game.must_wait(id, &long()));
}

/// A hundred players keep sending long paths. The common budget bounds them, and a player served
/// after them does not wait for any action of an official client.
#[test]
fn an_honest_player_never_waits_behind_hostile_ones() {
    let (mut game, ids) = players::<101>();
    let honest = ids[100];
    // Movement, then sneaking.
    let gestures = [
        ([0.2, 0.0, 0.2], false),
        // Sprint-jump, sneaking on the way down.
        ([0.45, -0.08, 0.45], true),
        // Elytra with rocket, at full speed.
        ([3.9, -3.9, 3.9], false),
        // Trident, Riptide III.
        ([3.0, 3.0, 3.0], false),
        // Terminal fall speed.
        ([0.0, -3.92, 0.0], false),
        // Explosion knockback.
        ([5.0, 3.0, 5.0], false),
        // Sneaking on the ground, launched at 4 blocks per axis.
        ([4.0, -0.1, 4.0], true),
    ];
    // Sneaking, so that seven blocks per axis cost a lot.
    for &id in &ids[..100] {
        game.input(id, Input::Sneak(true)).unwrap();
    }
    for &(by, sneaking) in gestures.iter().cycle().take(20) {
        let mut read = 0;
        for &id in &ids[..100] {
            // From end to end, as long as the server reads.
            for _ in 0..10 {
                let there = game.players[&id].player.position[0] < 3.0;
                let to = if there { [7.0, FLOOR, 7.0] } else { SPAWN };
                let input = Input::Move {
                    position: Some(to),
                    rotation: None,
                    on_ground: true,
                };
                if game.must_wait(id, &input) {
                    break;
                }
                go(&mut game, id, to, true);
                read += 1;
            }
        }
        assert!(read < 120, "{read}");
        game.input(honest, Input::Sneak(sneaking)).unwrap();
        let player = &mut game.players.get_mut(&honest).unwrap().player;
        player.on_ground = true;
        assert!(!game.must_wait(honest, &toward(by)), "{by:?}");
        advance(&mut game, &[]);
    }
}

#[test]
fn a_loaded_tick_puts_off_the_drift_of_a_great_speed() {
    let (mut game, ids) = players::<2>();
    let fast = |game: &mut Game, id| {
        game.players.get_mut(&id).unwrap().body.velocity = [20.0, 0.0, 20.0];
    };
    let speeds = |game: &Game| ids.map(|id| game.players[&id].body.velocity[0] == 20.0);
    for id in ids {
        fast(&mut game, id);
    }
    game.load = ALL;
    advance(&mut game, &[]);
    assert_eq!(speeds(&game), [true, true]);
    // They queue up, one per tick.
    game.load = ALL;
    advance(&mut game, &[]);
    assert_eq!(speeds(&game), [false, true]);
    fast(&mut game, ids[0]);
    game.load = ALL;
    advance(&mut game, &[]);
    assert_eq!(speeds(&game), [true, false]);
}

#[test]
fn a_long_move_carried_by_a_teleport_waits_too() {
    let (mut game, [id]) = players();
    game.players.get_mut(&id).unwrap().teleport();
    game.load = ALL;
    let accept = Input::AcceptTeleport {
        id: game.players[&id].travel.teleport.id,
        position: [20.0, FLOOR, 20.0],
        rotation: [0.0; 2],
    };
    assert!(game.must_wait(id, &accept));
}

/// A player's drift counts against those that come after.
#[test]
fn the_drifts_of_a_tick_add_up() {
    let (mut game, ids) = players::<2>();
    for id in ids {
        game.players.get_mut(&id).unwrap().body.velocity = [20.0, 0.0, 20.0];
    }
    game.load = ALL - 4_000;
    advance(&mut game, &[]);
    let kept = ids.map(|id| game.players[&id].body.velocity[0] == 20.0);
    assert_eq!(kept, [false, true]);
}

#[test]
fn a_move_of_a_vehicle_counts_in_the_budget_of_a_tick() {
    let (game, id) = world(GameType::Survival, &[]);
    let playing = &game.players[&id];
    let [x, y, z] = playing.player.position;
    let price = |dx: f64, boat: Option<f64>| {
        let moved = Input::MoveVehicle {
            position: [x + dx, y, z],
            rotation: [0.0; 2],
            on_ground: true,
        };
        playing.price_of(&moved, boat.map(|at| [x + at, y, z]))
    };
    assert!(price(0.5, Some(0.0)) > 0);
    assert!(price(9.0, Some(0.0)) > price(0.5, Some(0.0)));
    // From the boat, wherever the seat still is; nothing for who steers none.
    assert_eq!(price(9.0, Some(9.0)), price(0.0, Some(0.0)));
    assert_eq!(price(9.0, None), 0);
}
