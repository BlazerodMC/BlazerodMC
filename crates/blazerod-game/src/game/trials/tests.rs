use blazerod_data::Block;
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;

use super::*;
use crate::chunk_packet::{block_entities, spawner_update};
use crate::game::mobs::tests::run;
use crate::game::movement::tests::{FLOOR, packets, world};
use blazerod_world::ChunkPos;

const AT: [i32; 3] = [2, FLOOR as i32, 2];
const BREEZE: &str = "trial_chamber/breeze/normal";
const WAITING: TrialSpawnerState = TrialSpawnerState::WaitingForPlayers;
const ACTIVE: TrialSpawnerState = TrialSpawnerState::Active;

/// A trial spawner at [`AT`] with a range of 6, whose player is too far to be found.
fn spawner(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    // It works only where creatures may spawn.
    crate::game::tests::wild(&mut game);
    let block = Block::TRIAL_SPAWNER.default_state();
    assert!(game.chunks.change_block(AT, block, UPDATE_ALL));
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("normal_config", Tag::String(BREEZE.into()));
        entry.insert("required_player_range", Tag::Int(6));
    });
    stand(&mut game, id, [30.5, FLOOR, 2.5]);
    (game, id)
}

fn stand(game: &mut Game, id: i32, at: [f64; 3]) {
    game.players.get_mut(&id).unwrap().player.position = at;
}

fn state(game: &Game) -> TrialSpawnerState {
    let block = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    block.get(properties::TRIAL_SPAWNER_STATE).unwrap()
}

fn data(game: &Game) -> Data {
    Data::read(game.chunks.worker_entry(AT).unwrap())
}

fn ticks(game: &mut Game, count: usize) {
    for _ in 0..count {
        game.tick();
    }
}

fn found(game: &Game) -> usize {
    data(game).players.len()
}

/// The data of the detections told to `id`.
fn detections(game: &mut Game, id: i32) -> Vec<i32> {
    let told = |packet| match packet {
        Clientbound::LevelEvent(event) if event.event == DETECTED => Some(event.data),
        _ => None,
    };
    packets(game, id).into_iter().filter_map(told).collect()
}

/// Whether a player standing at `at` is found, in a spawner with nothing in the way but what
/// `walls` lists.
fn finds(mode: GameType, at: [f64; 3], walls: &[([i32; 3], Block)]) -> bool {
    let (mut game, id) = spawner(mode);
    for &(pos, block) in walls {
        assert!(
            game.chunks
                .change_block(pos, block.default_state(), UPDATE_ALL)
        );
    }
    stand(&mut game, id, at);
    ticks(&mut game, 45);
    assert_eq!(state(&game) == ACTIVE, found(&game) == 1);
    found(&game) == 1
}

#[test]
fn it_shows_its_creature_and_waits() {
    let (mut game, id) = spawner(GameType::Survival);
    game.send_block_changes();
    game.take_out(id);
    ticks(&mut game, 1);
    assert_eq!(state(&game), WAITING);
    let next = data(&game).next.unwrap();
    let creature = trial_spawner::creature(&next).unwrap();
    assert_eq!(creature.as_str(), "minecraft:breeze");
    game.send_block_changes();
    let sent: Vec<_> = packets(&mut game, id)
        .into_iter()
        .filter_map(|packet| match packet {
            Clientbound::BlockEntityData(data) => data.tag,
            _ => None,
        })
        .collect();
    let [Tag::Compound(tag)] = &sent[..] else {
        panic!("{sent:?}");
    };
    assert_eq!(tag.get("spawn_data"), Some(&Tag::Compound(next)));
    assert_eq!(tag.len(), 1);
}

#[test]
fn a_chunk_tells_what_turns_in_the_cage() {
    let (mut game, _) = spawner(GameType::Survival);
    ticks(&mut game, 1);
    let chunk = game.chunks.get(ChunkPos { x: 0, z: 0 }).unwrap();
    let sent = block_entities(&chunk.chunk, chunk.saved().unwrap(), spawner_update);
    let [entry] = &sent[..] else {
        panic!("{}", sent.len());
    };
    let Some(Tag::Compound(tag)) = &entry.tag else {
        panic!("{:?}", entry.tag);
    };
    assert!(tag.get("spawn_data").is_some());
    assert!(tag.get("normal_config").is_none());
}

#[test]
fn it_wakes_on_its_second_and_tells_of_each_player_once() {
    let (mut game, id) = spawner(GameType::Survival);
    ticks(&mut game, 1);
    stand(&mut game, id, [0.5, FLOOR, 2.5]);
    game.take_out(id);
    let mut waited = 0;
    while state(&game) != ACTIVE {
        ticks(&mut game, 1);
        waited += 1;
        assert!(waited <= 20);
    }
    let looked = data(&game).spawns_at - GRACE;
    assert_eq!(packed(AT).wrapping_add(looked) % SCAN, 0);
    assert!((game.time - looked).abs() <= 1);
    assert_eq!(data(&game).players, [game.players[&id].uuid]);
    assert_eq!(detections(&mut game, id), [1]);
    ticks(&mut game, 40);
    assert_eq!(data(&game).spawns_at, looked + GRACE);
    assert_eq!(detections(&mut game, id), [0; 0]);
}

#[test]
fn those_within_range_of_its_block_are_found() {
    let mode = GameType::Survival;
    // Blocks, not points: 5 blocks off is within 6, 6 is not.
    assert!(finds(mode, [-2.9, FLOOR, 2.5], &[]));
    assert!(!finds(mode, [-3.1, FLOOR, 2.5], &[]));
    assert!(finds(mode, [2.5, FLOOR, -2.9], &[]));
    assert!(!finds(mode, [2.5, FLOOR, -3.1], &[]));
    assert!(finds(mode, [2.5, FLOOR + 5.0, 2.5], &[]));
    assert!(!finds(mode, [2.5, FLOOR + 6.0, 2.5], &[]));
    assert!(finds(GameType::Adventure, [0.5, FLOOR, 2.5], &[]));
    assert!(!finds(GameType::Creative, [0.5, FLOOR, 2.5], &[]));
    assert!(!finds(GameType::Spectator, [0.5, FLOOR, 2.5], &[]));
}

#[test]
fn the_first_must_be_in_sight_which_glass_and_bars_do_not_hide() {
    let mode = GameType::Survival;
    let at = [-1.5, FLOOR, 2.5];
    let y = FLOOR as i32;
    let wall = |block| [([0, y, 2], block), ([0, y + 1, 2], block)];
    assert!(!finds(mode, at, &wall(Block::STONE)));
    for clear in [
        Block::GLASS,
        Block::RED_STAINED_GLASS,
        Block::GLASS_PANE,
        Block::IRON_BARS,
        Block::COPPER_GRATE,
        Block::POWDER_SNOW,
    ] {
        assert!(finds(mode, at, &wall(clear)), "{}", clear.name());
    }
    // Who joins them need not be seen, and is told of with the number.
    let (mut game, id) = spawner(mode);
    ticks(&mut game, 1);
    stand(&mut game, id, [0.5, FLOOR, 2.5]);
    ticks(&mut game, 20);
    let first = data(&game).players[0];
    game.players.get_mut(&id).unwrap().uuid = first ^ 1;
    for pos in wall(Block::STONE).map(|wall| wall.0) {
        let stone = Block::STONE.default_state();
        assert!(
            game.chunks
                .change_block([1, pos[1], pos[2]], stone, UPDATE_ALL)
        );
    }
    game.take_out(id);
    ticks(&mut game, 20);
    assert_eq!(found(&game), 2);
    assert_eq!(detections(&mut game, id), [2]);
}

#[test]
fn it_does_not_work_where_spawners_and_creatures_are_barred() {
    for command in [
        "gamerule spawner_blocks_work false",
        "gamerule spawn_mobs false",
        "difficulty peaceful",
    ] {
        let (mut game, id) = spawner(GameType::Survival);
        ticks(&mut game, 1);
        stand(&mut game, id, [0.5, FLOOR, 2.5]);
        ticks(&mut game, 20);
        assert_eq!(state(&game), ACTIVE, "{command}");
        run(&mut game, command);
        ticks(&mut game, 1);
        assert_eq!(state(&game), WAITING, "{command}");
        assert_eq!((found(&game), data(&game).spawns_at), (0, 0), "{command}");
        ticks(&mut game, 25);
        assert_eq!((state(&game), found(&game)), (WAITING, 0), "{command}");
    }
}

#[test]
fn without_a_creature_it_stays_inactive() {
    let (mut game, id) = spawner(GameType::Survival);
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("normal_config", Tag::Compound(Compound::new()));
    });
    stand(&mut game, id, [0.5, FLOOR, 2.5]);
    ticks(&mut game, 25);
    assert_eq!(state(&game), TrialSpawnerState::Inactive);
    assert_eq!(data(&game).next, Some(empty_data()));
    assert_eq!(found(&game), 0);
}

#[test]
fn one_broken_is_forgotten() {
    let (mut game, _) = spawner(GameType::Survival);
    ticks(&mut game, 1);
    assert_eq!(game.chunks.workers().count(), 1);
    let air = Block::AIR.default_state();
    assert!(game.chunks.change_block(AT, air, UPDATE_ALL));
    assert_eq!(game.chunks.workers().count(), 0);
}
