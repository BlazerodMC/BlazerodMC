use blazerod_data::{Block, MobEffect, SoundEvent};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::BlockPos;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::serverbound::Direction;

use super::*;
use crate::chunk_packet::{block_entities, spawner_update};
use crate::effect::Instance;
use crate::entities::Entity;
use crate::game::entity_files::EntityJob;
use crate::game::mobs::tests::run;
use crate::game::movement::tests::{FLOOR, packets, world};
use crate::game::place::Click;
use crate::game::place::tests::give;
use blazerod_world::ChunkPos;

const AT: [i32; 3] = [2, FLOOR as i32 + 1, 2];
const NAMED: &str = "trial_chamber/melee/zombie/normal";
const WAITING: TrialSpawnerState = TrialSpawnerState::WaitingForPlayers;
const ACTIVE: TrialSpawnerState = TrialSpawnerState::Active;

/// A trial spawner at [`AT`] with a range of 6, whose player is too far to be found.
fn spawner(mode: GameType) -> (Game, i32) {
    let (mut game, id) = world(mode, &[]);
    // It works only where creatures may spawn.
    crate::game::tests::wild(&mut game);
    // Slimes would appear by themselves in a flat world, and be counted.
    game.game_rules.values.spawn_monsters = false;
    let block = Block::TRIAL_SPAWNER.default_state();
    assert!(game.chunks.change_block(AT, block, UPDATE_ALL));
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("normal_config", Tag::String(NAMED.into()));
        entry.insert("required_player_range", Tag::Int(6));
    });
    stand(&mut game, id, [30.5, FLOOR, 2.5]);
    // Its entity files are read, and hold nothing.
    for job in game.take_entity_jobs() {
        if let EntityJob::Read { pos, request } = job {
            game.entities_read(pos, request, Vec::new());
        }
    }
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
    assert_eq!(creature.as_str(), "minecraft:zombie");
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
    ticks(&mut game, 30);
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
    assert!(finds(mode, [2.5, FLOOR + 6.0, 2.5], &[]));
    assert!(!finds(mode, [2.5, FLOOR + 7.0, 2.5], &[]));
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
        game.chunks.write_worker(AT, false, |entry| {
            let mut data = Data::read(entry);
            (data.total, data.cooldown_ends_at) = (3, 1000);
            data.write(entry);
        });
        run(&mut game, command);
        ticks(&mut game, 1);
        assert_eq!(state(&game), WAITING, "{command}");
        assert_eq!((found(&game), data(&game).spawns_at), (0, 0), "{command}");
        let reset = data(&game);
        assert_eq!((reset.total, reset.cooldown_ends_at), (0, 0), "{command}");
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

const ZOMBIE: &str = "minecraft:zombie";

/// The config of a fight of 3 zombies, 2 at a time, each made 10 ticks after the last: one
/// more of both for a second player.
fn small_config(potentials: &[(&str, i32)]) -> Tag {
    let potential = |&(id, weight): &(&str, i32)| {
        let mut entity = Compound::new();
        entity.insert("id", Tag::String(id.into()));
        let mut data = Compound::new();
        data.insert("entity", Tag::Compound(entity));
        let mut potential = Compound::new();
        potential.insert("data", Tag::Compound(data));
        potential.insert("weight", Tag::Int(weight));
        Tag::Compound(potential)
    };
    let mut config = Compound::new();
    for (key, value) in [
        ("total_mobs", 3),
        ("simultaneous_mobs", 2),
        ("total_mobs_added_per_player", 1),
        ("simultaneous_mobs_added_per_player", 1),
        ("ticks_between_spawn", 10),
        ("spawn_range", 3),
    ] {
        config.insert(key, Tag::Int(value));
    }
    let potentials = potentials.iter().map(potential).collect();
    config.insert("spawn_potentials", Tag::List(potentials));
    Tag::Compound(config)
}

/// A spawner one block above the floor with [`small_config`], and a player by it.
fn fight(potentials: &[(&str, i32)]) -> (Game, i32) {
    let (mut game, id) = spawner(GameType::Survival);
    let config = small_config(potentials);
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("normal_config", config);
        entry.insert("target_cooldown_length", Tag::Int(100));
    });
    stand(&mut game, id, [0.5, FLOOR, 2.5]);
    (game, id)
}

/// Ticks until `done`, for ten seconds at most.
fn until(game: &mut Game, done: impl Fn(&Game) -> bool) {
    for _ in 0..200 {
        if done(game) {
            return;
        }
        game.tick();
    }
    panic!("never: {:?}", data(game));
}

fn zombies(game: &Game) -> Vec<&crate::mob::Mob> {
    let live = game.entities.store.live();
    live.filter_map(|entry| match &entry.entity {
        Entity::Mob(mob) => Some(&**mob),
        _ => None,
    })
    .collect()
}

#[test]
fn it_makes_its_creatures_a_few_at_a_time_and_is_done_once_all_are_dead() {
    let (mut game, id) = fight(&[(ZOMBIE, 1)]);
    until(&mut game, |game| data(game).total == 1);
    let first = data(&game).spawns_at - 10;
    // Not before the grace a player found gives.
    assert!(first >= game.time - 1);
    let told: Vec<_> = packets(&mut game, id)
        .into_iter()
        .filter_map(|packet| match packet {
            Clientbound::LevelEvent(event) => Some((event.event, event.data)),
            _ => None,
        })
        .collect();
    assert_eq!(told, [(DETECTED, 1), (3011, 0), (3012, 0)]);
    let made = zombies(&game);
    assert_eq!(made.len(), 1);
    assert!(made[0].persistent);
    assert_eq!(data(&game).mobs, [made[0].uuid]);
    until(&mut game, |game| data(game).total == 2);
    assert!(data(&game).spawns_at - 10 >= first + 10);
    ticks(&mut game, 40);
    assert_eq!((data(&game).total, data(&game).mobs.len()), (2, 2));
    // A dead one is counted no more, and another comes a while after.
    run(&mut game, "kill @e[type=zombie,limit=1]");
    ticks(&mut game, 1);
    let left = data(&game);
    assert_eq!(left.mobs.len(), 1);
    assert!((left.spawns_at - game.time - 10).abs() <= 1);
    until(&mut game, |game| data(game).total == 3);
    // Not won while some are alive.
    ticks(&mut game, 30);
    assert_eq!(state(&game), ACTIVE);
    run(&mut game, "kill @e[type=zombie]");
    ticks(&mut game, 1);
    assert_eq!(state(&game), TrialSpawnerState::WaitingForRewardEjection);
    let done = data(&game);
    assert_eq!((done.total, done.spawns_at, done.mobs.len()), (0, 0, 0));
    assert!((done.cooldown_ends_at - game.time - 100).abs() <= 1);
}

#[test]
fn a_second_player_brings_more_of_them() {
    let (mut game, _) = fight(&[(ZOMBIE, 1)]);
    until(&mut game, |game| state(game) == ACTIVE);
    game.chunks.write_worker(AT, false, |entry| {
        let mut data = Data::read(entry);
        data.players.push(u128::MAX);
        data.write(entry);
    });
    until(&mut game, |game| data(game).total == 3);
    ticks(&mut game, 60);
    assert_eq!(data(&game).mobs.len(), 3);
    run(&mut game, "kill @e[type=zombie,limit=1]");
    until(&mut game, |game| data(game).total == 4);
    ticks(&mut game, 60);
    assert_eq!(data(&game).total, 4);
}

#[test]
fn one_taken_too_far_is_counted_no_more() {
    let (mut game, _) = fight(&[(ZOMBIE, 1)]);
    until(&mut game, |game| data(game).total == 1);
    // 47 blocks away, then 48.
    run(&mut game, &format!("tp @e[type=zombie] 49.5 {} 2.5", AT[1]));
    ticks(&mut game, 1);
    assert_eq!(data(&game).mobs.len(), 1);
    run(&mut game, &format!("tp @e[type=zombie] 50.5 {} 2.5", AT[1]));
    ticks(&mut game, 1);
    assert_eq!(data(&game).mobs, []);
}

#[test]
fn what_the_server_lacks_is_left_out() {
    let lacked = "minecraft:blaze";
    let (mut game, _) = fight(&[(lacked, 1000), (ZOMBIE, 1)]);
    let shown = |game: &Game| species(&data(game).next.unwrap()).map(|s| s.kind.name());
    // Never drawn, however heavy.
    ticks(&mut game, 1);
    assert_eq!(shown(&game), Some(ZOMBIE));
    // Nor kept, when a saved world names it.
    let mut entity = Compound::new();
    entity.insert("id", Tag::String(lacked.into()));
    let mut saved = Compound::new();
    saved.insert("entity", Tag::Compound(entity));
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("spawn_data", Tag::Compound(saved));
    });
    ticks(&mut game, 20);
    assert_eq!(shown(&game), Some(ZOMBIE));
    until(&mut game, |game| data(game).total == 2);
    assert_eq!(shown(&game), Some(ZOMBIE));
    // With nothing else it shows the creature, and wakes for nobody.
    let (mut game, id) = fight(&[(lacked, 1)]);
    ticks(&mut game, 100);
    assert_eq!((state(&game), found(&game)), (WAITING, 0));
    let next = data(&game).next.unwrap();
    assert_eq!(trial_spawner::creature(&next).unwrap().as_str(), lacked);
    assert_eq!(detections(&mut game, id), [0; 0]);
}

#[test]
fn a_creature_needs_to_be_in_sight_of_its_spawner() {
    let (mut game, _) = fight(&[(ZOMBIE, 1)]);
    until(&mut game, |game| state(game) == ACTIVE);
    // A creature given a place behind a wall is never made.
    let mut next = data(&game).next.unwrap();
    let Some(Tag::Compound(mut entity)) = next.get("entity").cloned() else {
        panic!();
    };
    let at = [6.5, FLOOR, 2.5];
    entity.insert("Pos", Tag::List(at.map(Tag::Double).to_vec()));
    next.insert("entity", Tag::Compound(entity));
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("spawn_data", Tag::Compound(next));
    });
    let y = FLOOR as i32;
    let stone = Block::STONE.default_state();
    for (dy, z) in [(0, 1), (0, 2), (0, 3), (1, 1), (1, 2), (1, 3), (2, 2)] {
        assert!(game.chunks.change_block([4, y + dy, z], stone, UPDATE_ALL));
    }
    ticks(&mut game, 80);
    assert_eq!(data(&game).total, 0);
    let air = Block::AIR.default_state();
    for dy in 0..3 {
        assert!(game.chunks.change_block([4, y + dy, 2], air, UPDATE_ALL));
    }
    until(&mut game, |game| data(game).total == 1);
    assert_eq!(zombies(&game)[0].position, at);
}

#[test]
fn its_creatures_wear_what_their_spawn_data_gives() {
    let (mut game, _) = fight(&[(ZOMBIE, 1)]);
    until(&mut game, |game| state(game) == ACTIVE);
    let mut next = data(&game).next.unwrap();
    let mut equipment = Compound::new();
    let table = "minecraft:blocks/carved_pumpkin";
    equipment.insert("loot_table", Tag::String(table.into()));
    next.insert("equipment", Tag::Compound(equipment));
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("spawn_data", Tag::Compound(next));
    });
    until(&mut game, |game| data(game).total == 1);
    assert!(zombies(&game)[0].tag("equipment").is_some());
}

#[test]
fn it_waits_for_the_entities_of_its_chunk_before_it_counts_them() {
    let (mut game, _) = fight(&[(ZOMBIE, 1)]);
    until(&mut game, |game| data(game).total == 2);
    let around = [(-1, -1), (-1, 0), (0, -1), (0, 0)].map(|(x, z)| ChunkPos { x, z });
    // Written and gone, then asked for again.
    game.follow_entities(&around.map(|pos| (pos, false)));
    let written = game.take_entity_jobs();
    game.follow_entities(&around.map(|pos| (pos, true)));
    let asked = game.take_entity_jobs();
    ticks(&mut game, 30);
    assert_eq!((data(&game).mobs.len(), data(&game).total), (2, 2));
    for job in asked {
        let EntityJob::Read { pos, request } = job else {
            panic!("{job:?}");
        };
        let entities = written.iter().find_map(|job| match job {
            EntityJob::Write {
                pos: at, entities, ..
            } if *at == pos => Some(entities.clone()),
            _ => None,
        });
        game.entities_read(pos, request, entities.unwrap_or_default());
    }
    ticks(&mut game, 30);
    assert_eq!((data(&game).mobs.len(), data(&game).total), (2, 2));
    assert_eq!(zombies(&game).len(), 2);
}

#[test]
fn a_position_packs_as_vanilla_packs_it() {
    assert_eq!(packed([1, 2, 3]), 274_877_919_234);
    assert_eq!(packed([-1, -1, -1]), -1);
    assert_eq!(packed([-2, 0, 0]), -549_755_813_888);
}

#[test]
fn one_left_without_a_creature_is_inactive_again() {
    let (mut game, _) = spawner(GameType::Survival);
    ticks(&mut game, 1);
    assert_eq!(state(&game), WAITING);
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("normal_config", Tag::Compound(Compound::new()));
        entry.insert("spawn_data", Tag::Compound(empty_data()));
    });
    ticks(&mut game, 20);
    assert_eq!(state(&game), TrialSpawnerState::Inactive);
}

#[test]
fn a_spawn_egg_says_what_it_makes_and_ends_its_fight() {
    let (mut game, id) = spawner(GameType::Survival);
    stand(&mut game, id, [0.5, FLOOR, 2.5]);
    until(&mut game, |game| data(game).total == 1);
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("ominous_config", Tag::String(NAMED.into()));
    });
    // As a player would: the command, then the click.
    game.run_console("give @a minecraft:skeleton_spawn_egg 2", true);
    let click = Click {
        pos: BlockPos {
            x: AT[0],
            y: AT[1],
            z: AT[2],
        },
        face: Direction::West,
        cursor: [0.0, 0.5, 0.5],
        offhand: false,
    };
    assert!(game.egg_on_block(id, click, 0));
    assert_eq!(state(&game), TrialSpawnerState::Inactive);
    let emptied = data(&game);
    assert_eq!(
        (emptied.next, emptied.total, emptied.spawns_at),
        (None, 0, 0)
    );
    assert_eq!((emptied.players.len(), emptied.mobs.len()), (0, 0));
    let entry = game.chunks.worker_entry(AT).unwrap();
    for ominous in [false, true] {
        let potentials = trial_spawner::potentials(entry, ominous);
        let [(1, potential)] = &potentials[..] else {
            panic!("{potentials:?}");
        };
        let creature = trial_spawner::creature(potential).unwrap();
        assert_eq!(creature.as_str(), "minecraft:skeleton");
        // The rest of the config stays: this one makes 3 at a time.
        assert_eq!(Waves::read(entry, ominous).at_once(0), 3);
    }
    assert_eq!(entry.get("required_player_range"), Some(&Tag::Int(6)));
    // The counts are floats in the entry, as vanilla writes them.
    let Some(Tag::Compound(written)) = entry.get("normal_config") else {
        panic!("{entry:?}");
    };
    assert_eq!(written.get("simultaneous_mobs"), Some(&Tag::Float(3.0)));
    until(&mut game, |game| data(game).total == 1);
    assert!(
        zombies(&game)
            .iter()
            .any(|mob| mob.species.kind.name() == "minecraft:skeleton")
    );
}

const DIRT: &str = "minecraft:blocks/dirt";

/// The list of one table to eject.
fn one_reward(table: &str) -> Tag {
    let mut entry = Compound::new();
    entry.insert("data", Tag::String(table.into()));
    entry.insert("weight", Tag::Int(1));
    Tag::List(vec![Tag::Compound(entry)])
}

/// The items lying, those of one stack counted each.
fn items(game: &Game) -> i32 {
    let live = game.entities.store.live();
    live.filter_map(|entry| match &entry.entity {
        Entity::Item(item) => Some(item.stack.count),
        _ => None,
    })
    .sum()
}

/// A fight just won, whose rewards are `cooldown` ticks of cooldown long: dirt for each.
fn won(cooldown: i32) -> (Game, i32) {
    let (mut game, id) = fight(&[(ZOMBIE, 1)]);
    game.chunks.write_worker(AT, false, |entry| {
        let Some(Tag::Compound(mut config)) = entry.get("normal_config").cloned() else {
            panic!("{entry:?}");
        };
        config.insert("total_mobs", Tag::Int(1));
        config.insert("loot_tables_to_eject", one_reward(DIRT));
        entry.insert("normal_config", Tag::Compound(config));
        entry.insert("target_cooldown_length", Tag::Int(cooldown));
    });
    until(&mut game, |game| data(game).total == 1);
    run(&mut game, "kill @e[type=zombie]");
    ticks(&mut game, 1);
    assert_eq!(state(&game), TrialSpawnerState::WaitingForRewardEjection);
    // Its own drops are not to be counted.
    run(&mut game, "kill @e[type=item]");
    game.take_out(id);
    (game, id)
}

/// Ticks until the state is `next`, and how long after the fight was won that tick was.
fn reached(game: &mut Game, next: TrialSpawnerState, offset: i64, start: i64) -> i64 {
    until(game, |game| state(game) == next);
    game.time - offset - start
}

/// The level events told with no data but those of creatures.
fn events(game: &mut Game, id: i32) -> Vec<i32> {
    let told = |packet| match packet {
        Clientbound::LevelEvent(event) => Some(event.event),
        _ => None,
    };
    packets(game, id).into_iter().filter_map(told).collect()
}

fn sounds(game: &mut Game, id: i32) -> Vec<i32> {
    let told = |packet| match packet {
        Clientbound::Sound(sound) => sound.sound.registered(),
        _ => None,
    };
    let all = packets(game, id).into_iter().filter_map(told);
    let shutters = [
        SoundEvent::BLOCK_TRIAL_SPAWNER_OPEN_SHUTTER,
        SoundEvent::BLOCK_TRIAL_SPAWNER_CLOSE_SHUTTER,
    ];
    let shutters = shutters.map(|sound| i32::from(sound.id()));
    all.filter(|sound| shutters.contains(sound)).collect()
}

#[test]
fn a_won_fight_opens_the_shutter_rewards_and_cools_down() {
    let (mut game, id) = won(100);
    let start = data(&game).cooldown_ends_at - 100;
    let offset = game.time - start;
    let open = i32::from(SoundEvent::BLOCK_TRIAL_SPAWNER_OPEN_SHUTTER.id());
    let close = i32::from(SoundEvent::BLOCK_TRIAL_SPAWNER_CLOSE_SHUTTER.id());
    let ejecting = TrialSpawnerState::EjectingReward;
    assert_eq!(reached(&mut game, ejecting, offset, start), 40);
    assert_eq!(sounds(&mut game, id), [open]);
    until(&mut game, |game| items(game) > 0);
    assert_eq!(game.time - offset - start, 60);
    assert_eq!(items(&game), 1);
    assert_eq!(events(&mut game, id), [3014]);
    assert_eq!(found(&game), 0);
    assert_eq!(data(&game).ejecting.as_deref(), Some(DIRT));
    let cooling = TrialSpawnerState::Cooldown;
    assert_eq!(reached(&mut game, cooling, offset, start), 90);
    assert_eq!(sounds(&mut game, id), [close]);
    assert_eq!(data(&game).ejecting, None);
    assert_eq!(items(&game), 1);
    assert_eq!(reached(&mut game, WAITING, offset, start), 100);
    let reset = data(&game);
    assert_eq!(
        (reset.total, reset.cooldown_ends_at, reset.next),
        (0, 0, None)
    );
    // And it can be fought again.
    until(&mut game, |game| data(game).total == 1);
}

#[test]
fn the_table_of_a_fight_is_not_drawn_anew() {
    let (mut game, _) = won(200);
    game.chunks.write_worker(AT, false, |entry| {
        let mut data = Data::read(entry);
        data.ejecting = Some("minecraft:blocks/stone".into());
        data.write(entry);
    });
    until(&mut game, |game| items(game) > 0);
    let live = game.entities.store.live();
    let lying: Vec<_> = live
        .filter_map(|entry| match &entry.entity {
            Entity::Item(item) => Some(item.stack.kind.item),
            _ => None,
        })
        .collect();
    assert_eq!(lying, [blazerod_data::Item::COBBLESTONE]);
}

#[test]
fn one_woken_from_its_cooldown_counts_its_creatures_from_none() {
    let (mut game, id) = won(400);
    let start = data(&game).cooldown_ends_at - 400;
    let offset = game.time - start;
    reached(&mut game, TrialSpawnerState::Cooldown, offset, start);
    let uuid = game.players[&id].uuid;
    game.chunks.write_worker(AT, false, |entry| {
        let mut data = Data::read(entry);
        data.players.push(uuid);
        (data.total, data.spawns_at) = (5, 1_000_000);
        data.write(entry);
    });
    ticks(&mut game, 1);
    assert_eq!(state(&game), ACTIVE);
    assert_eq!((data(&game).total, data(&game).spawns_at), (0, 0));
}

#[test]
fn each_player_of_a_fight_is_rewarded() {
    let (mut game, _) = won(200);
    let start = data(&game).cooldown_ends_at - 200;
    let offset = game.time - start;
    game.chunks.write_worker(AT, false, |entry| {
        let mut data = Data::read(entry);
        data.players.push(u128::MAX);
        data.write(entry);
    });
    let cooling = TrialSpawnerState::Cooldown;
    assert_eq!(reached(&mut game, cooling, offset, start), 120);
    assert_eq!(items(&game), 2);
}

#[test]
fn one_cooling_down_is_ominous_no_more_and_fights_those_it_still_knows() {
    let (mut game, _) = won(100);
    until(&mut game, |game| state(game) == TrialSpawnerState::Cooldown);
    let block = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    let ominous = block.set(properties::OMINOUS, true).unwrap();
    assert!(game.chunks.change_block(AT, ominous, UPDATE_ALL));
    until(&mut game, |game| state(game) == WAITING);
    let block = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    assert_eq!(block.get(properties::OMINOUS), Some(false));
    // A saved one may still know players.
    let (mut game, _) = won(1000);
    until(&mut game, |game| state(game) == TrialSpawnerState::Cooldown);
    game.chunks.write_worker(AT, false, |entry| {
        let mut data = Data::read(entry);
        data.players.push(7);
        data.write(entry);
    });
    ticks(&mut game, 1);
    assert_eq!(state(&game), ACTIVE);
}

#[test]
fn every_reward_of_a_trial_spawner_can_be_drawn() {
    let (mut game, _) = spawner(GameType::Survival);
    for table in [
        "trial_chamber/consumables",
        "trial_chamber/key",
        "ominous/trial_chamber/consumables",
        "ominous/trial_chamber/key",
    ] {
        let name = format!("minecraft:spawners/{table}");
        assert!(!game.reward(AT, &name, None, false).is_empty(), "{table}");
    }
}

#[test]
fn only_an_operators_egg_gives_its_entity_data() {
    for operator in [false, true] {
        let (mut game, id) = spawner(GameType::Creative);
        let who = game.players[&id].uuid;
        if operator {
            game.commands.operators.insert(who, 2);
        }
        let mut data = Compound::new();
        data.insert("id", Tag::String("minecraft:zombie".into()));
        data.insert("IsBaby", Tag::Byte(1));
        let data = vec![("minecraft:entity_data", Tag::Compound(data))];
        give(&mut game, id, 0, "minecraft:zombie_spawn_egg", 1, data);
        let click = Click {
            pos: BlockPos {
                x: AT[0],
                y: AT[1],
                z: AT[2],
            },
            face: Direction::West,
            cursor: [0.0, 0.5, 0.5],
            offhand: false,
        };
        assert!(game.egg_on_block(id, click, 0));
        let entry = game.chunks.worker_entry(AT).unwrap();
        for ominous in [false, true] {
            let potentials = trial_spawner::potentials(entry, ominous);
            let Some(Tag::Compound(entity)) = potentials[0].1.get("entity") else {
                panic!("{potentials:?}");
            };
            let baby = operator.then_some(&Tag::Byte(1));
            assert_eq!(entity.get("IsBaby"), baby, "{operator}");
            assert_eq!(entity.len(), 1 + usize::from(operator));
        }
    }
}

/// Gives `id` the omen, of `amplifier`.
fn omen(game: &mut Game, id: i32, effect: MobEffect, amplifier: u8) {
    assert!(game.add_effect(id, effect, Instance::new(100_000, amplifier)));
}

fn ominous(game: &Game) -> bool {
    let block = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    block.get(properties::OMINOUS) == Some(true)
}

fn held(game: &Game, id: i32, effect: MobEffect) -> Option<i32> {
    let effects = &game.players[&id].player.effects;
    effects.get(effect).map(|i| i.duration)
}

#[test]
fn a_bad_omen_in_sight_makes_it_ominous() {
    let (mut game, id) = spawner(GameType::Survival);
    ticks(&mut game, 1);
    stand(&mut game, id, [5.5, FLOOR, 2.5]);
    omen(&mut game, id, MobEffect::BAD_OMEN, 1);
    game.take_out(id);
    let sent = until_looked(&mut game, id);
    assert!(ominous(&game));
    assert_eq!(state(&game), ACTIVE);
    assert_eq!(found(&game), 1);
    assert_eq!(held(&game, id, MobEffect::BAD_OMEN), None);
    let left = held(&game, id, MobEffect::TRIAL_OMEN).unwrap();
    assert!((35_979..=36_000).contains(&left), "{left}");
    let eyes = game.players[&id].eyes().map(|c| c.floor() as i32);
    let at = |[x, y, z]: [i32; 3]| BlockPos { x, y, z };
    assert_eq!(sent.0, vec![(at(eyes), 0), (at(AT), 1)]);
    assert_eq!(sent.1, Vec::<i32>::new());
}

/// Ticks until the spawner has looked once, and what `id` was told of omens and detections.
fn until_looked(game: &mut Game, id: i32) -> (Vec<(BlockPos, i32)>, Vec<i32>) {
    let (mut omens_told, mut detected) = (Vec::new(), Vec::new());
    for _ in 0..20 {
        game.tick();
        for packet in packets(game, id) {
            let Clientbound::LevelEvent(event) = packet else {
                continue;
            };
            match event.event {
                3020 => omens_told.push((event.position, event.data)),
                DETECTED | 3019 => detected.push(event.data),
                _ => (),
            }
        }
    }
    (omens_told, detected)
}

#[test]
fn a_trial_omen_is_taken_before_another_s_bad_omen() {
    let (mut game, id) = spawner(GameType::Survival);
    let other = crate::game::tests::join(&mut game, 7);
    game.players.get_mut(&other).unwrap().player.game_mode = GameType::Survival;
    ticks(&mut game, 1);
    stand(&mut game, id, [5.5, FLOOR, 2.5]);
    stand(&mut game, other, [2.5, FLOOR, 5.5]);
    omen(&mut game, id, MobEffect::BAD_OMEN, 0);
    omen(&mut game, other, MobEffect::TRIAL_OMEN, 0);
    ticks(&mut game, 20);
    assert!(ominous(&game));
    assert!(held(&game, id, MobEffect::BAD_OMEN).is_some());
    assert_eq!(held(&game, id, MobEffect::TRIAL_OMEN), None);
    assert!(held(&game, other, MobEffect::TRIAL_OMEN).unwrap() > 90_000);
}

#[test]
fn of_two_bad_omens_the_last_in_sight_is_taken() {
    let (mut game, id) = spawner(GameType::Survival);
    let other = crate::game::tests::join(&mut game, 7);
    game.players.get_mut(&other).unwrap().player.game_mode = GameType::Survival;
    ticks(&mut game, 1);
    stand(&mut game, id, [5.5, FLOOR, 2.5]);
    stand(&mut game, other, [2.5, FLOOR, 5.5]);
    omen(&mut game, id, MobEffect::BAD_OMEN, 0);
    omen(&mut game, other, MobEffect::BAD_OMEN, 0);
    ticks(&mut game, 20);
    assert!(ominous(&game));
    assert!(held(&game, id, MobEffect::BAD_OMEN).is_some());
    assert!(held(&game, other, MobEffect::TRIAL_OMEN).is_some());
}

#[test]
fn an_ominous_one_in_a_fight_takes_no_second_omen() {
    let (mut game, id) = spawner(GameType::Survival);
    ticks(&mut game, 1);
    let block = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    let block = block.set(properties::OMINOUS, true).unwrap();
    assert!(game.chunks.change_block(AT, block, UPDATE_ALL));
    stand(&mut game, id, [5.5, FLOOR, 2.5]);
    omen(&mut game, id, MobEffect::BAD_OMEN, 0);
    ticks(&mut game, 45);
    assert_eq!(state(&game), ACTIVE);
    assert!(held(&game, id, MobEffect::BAD_OMEN).is_some());
}

#[test]
fn an_omen_out_of_sight_changes_nothing() {
    let (mut game, id) = spawner(GameType::Survival);
    for y in 0..3 {
        let wall = [4, AT[1] + y, 2];
        assert!(
            game.chunks
                .change_block(wall, Block::STONE.default_state(), UPDATE_ALL)
        );
    }
    stand(&mut game, id, [5.5, FLOOR, 2.5]);
    omen(&mut game, id, MobEffect::BAD_OMEN, 0);
    ticks(&mut game, 45);
    assert!(!ominous(&game));
    assert!(held(&game, id, MobEffect::BAD_OMEN).is_some());
}

/// An ominous config with `potentials` of its own, and its own pause between creatures.
fn ominous_config(game: &mut Game, potentials: bool) {
    let mut config = Compound::new();
    config.insert("ticks_between_spawn", Tag::Int(70));
    if potentials {
        let mut entity = Compound::new();
        entity.insert("id", Tag::String("minecraft:skeleton".into()));
        let mut data = Compound::new();
        data.insert("entity", Tag::Compound(entity));
        let mut potential = Compound::new();
        potential.insert("data", Tag::Compound(data));
        potential.insert("weight", Tag::Int(1));
        config.insert(
            "spawn_potentials",
            Tag::List(vec![Tag::Compound(potential)]),
        );
    }
    game.chunks.write_worker(AT, false, |entry| {
        entry.insert("ominous_config", Tag::Compound(config));
    });
}

#[test]
fn a_fight_which_turns_ominous_starts_again() {
    for potentials in [false, true] {
        let (mut game, id) = spawner(GameType::Survival);
        ominous_config(&mut game, potentials);
        ticks(&mut game, 1);
        stand(&mut game, id, [5.5, FLOOR, 2.5]);
        ticks(&mut game, 150);
        let before = data(&game);
        assert!(!before.mobs.is_empty());
        assert!(before.total > 0);
        let fought = before.mobs.clone();
        omen(&mut game, id, MobEffect::BAD_OMEN, 0);
        packets(&mut game, id);
        let mut flames = 0;
        while !ominous(&game) {
            game.tick();
            let flame = |packet: &Clientbound| matches!(packet, Clientbound::LevelEvent(e) if e.event == SPAWNED[1]);
            flames += packets(&mut game, id).iter().filter(|p| flame(p)).count();
        }
        assert_eq!(flames, fought.len());
        assert!(
            fought
                .iter()
                .all(|&u| game.entities.store.by_uuid(u).is_none())
        );
        let after = data(&game);
        assert_eq!(after.total, 0);
        assert!(after.mobs.is_empty());
        let now = game.time;
        assert_eq!(after.spawns_at - now, 70);
        assert_eq!(after.cooldown_ends_at - now, 160);
        assert_eq!(after.next.is_none(), potentials);
    }
}

#[test]
fn only_an_omen_wakes_one_cooling_down() {
    for omened in [false, true] {
        let (mut game, id) = won(36_000);
        stand(&mut game, id, [5.5, FLOOR, 2.5]);
        let start = game.time;
        reached(&mut game, TrialSpawnerState::Cooldown, 200, start);
        if omened {
            omen(&mut game, id, MobEffect::TRIAL_OMEN, 0);
        }
        ticks(&mut game, 20);
        assert_eq!(ominous(&game), omened);
        let cooling = state(&game) == TrialSpawnerState::Cooldown;
        assert_eq!(cooling, !omened);
        assert_eq!(found(&game), usize::from(omened));
    }
}

#[test]
fn an_ominous_one_cooling_down_takes_no_omen() {
    let (mut game, id) = won(36_000);
    let start = game.time;
    reached(&mut game, TrialSpawnerState::Cooldown, 200, start);
    let block = game.chunks.block_state(AT[0], AT[1], AT[2]).unwrap();
    let block = block.set(properties::OMINOUS, true).unwrap();
    assert!(game.chunks.change_block(AT, block, UPDATE_ALL));
    stand(&mut game, id, [5.5, FLOOR, 2.5]);
    omen(&mut game, id, MobEffect::BAD_OMEN, 0);
    ticks(&mut game, 45);
    assert_eq!(state(&game), TrialSpawnerState::Cooldown);
    assert!(held(&game, id, MobEffect::BAD_OMEN).is_some());
}

mod items;

/// The items of one kind which lie or fall about.
fn lying(game: &Game, item: blazerod_data::Item) -> i32 {
    let items = game.entities.store.of::<crate::item_entity::ItemEntity>();
    let found = items.iter().filter(|one| one.stack.kind.item == item);
    found.map(|one| one.stack.count).sum()
}

#[test]
fn a_chambers_spawner_lets_breezes_come_and_rewards_who_kills_them() {
    let (mut game, id) = spawner(GameType::Survival);
    game.entities.random = blazerod_worldgen::random::LegacyRandom::new(7);
    game.chunks.write_worker(AT, false, |entry| {
        let config = "trial_chamber/breeze/normal";
        entry.insert("normal_config", Tag::String(config.into()));
        entry.insert("target_cooldown_length", Tag::Int(100));
    });
    stand(&mut game, id, [0.5, FLOOR, 2.5]);
    let breezes = |game: &Game| {
        let mobs = game.mobs();
        let found = mobs.iter().filter(|mob| mob.is_breeze() && !mob.dead());
        found.map(|mob| mob.id).collect::<Vec<_>>()
    };
    let kind = &blazerod_data::synced::DAMAGE_TYPE.registry;
    let kind = kind.id("minecraft:player_attack").unwrap();
    let mut killed = 0;
    for _ in 0..2000 {
        game.tick();
        // It stays by the spawner whatever the charges do.
        stand(&mut game, id, [0.5, FLOOR, 2.5]);
        for breeze in breezes(&game) {
            assert!(game.hurt_mob(breeze, kind, 100.0, Some(id)));
            killed += 1;
        }
        if state(&game) != ACTIVE && killed > 0 {
            break;
        }
    }
    assert_eq!(killed, 2);
    assert_eq!(state(&game), TrialSpawnerState::WaitingForRewardEjection);
    until(&mut game, |game| state(game) == TrialSpawnerState::Cooldown);
    let items = game.entities.store.of::<crate::item_entity::ItemEntity>();
    let rods = blazerod_data::Item::BREEZE_ROD;
    assert!(items.iter().any(|one| one.stack.kind.item != rods));
}
