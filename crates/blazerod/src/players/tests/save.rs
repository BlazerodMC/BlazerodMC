//! The saves made while the server runs, and what a killed server leaves.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use blazerod_data::BlockState;
use blazerod_game::inventory::{Inventory, Slot};

use super::*;
use crate::light::Light;

mod arrived_light;
mod save_off;

const BOTTOM: (i32, i32, i32) = (0, world::MIN_Y, 0);

fn region_file(dir: &WorldDir) -> PathBuf {
    let folder = dir.dimension_dir("minecraft:overworld").unwrap();
    folder.join("region").join("r.0.0.mca")
}

fn wait(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        sleep(Duration::from_millis(2));
    }
}

/// Stands for the light thread having answered what was written: until then a chunk is not
/// handed over during play.
fn light_is_back(players: &mut Players) {
    players.game.take_written_blocks();
    players.game.light_applied(u64::MAX);
}

/// STO-0002 and STO-0003, the chunk staying loaded; an unchanged one is not written again.
#[test]
fn a_changed_chunk_is_written_while_loaded_and_only_once() {
    let (path, world, mut players, _requests) = flat("save-eager", "");
    let at = ChunkPos { x: 3, z: 3 };
    hold(&mut players, at);
    let glass = Block::GLASS.default_state();
    assert!(players.game.set_block(at, BOTTOM, glass).is_some());
    light_is_back(&mut players);
    players.tick();
    wait("not written", || {
        stored(&world.dir, at) == Some(Block::GLASS)
    });
    wait("still pending", || players.saver.pending() == 0);
    // Where each chunk is in the file, and when it was written: a write moves it.
    let header = || std::fs::read(region_file(&world.dir)).unwrap()[..8192].to_vec();
    let first = header();
    // The header dates are in seconds.
    sleep(Duration::from_millis(1100));
    players.tick();
    players.save();
    players.close();
    assert_eq!(header(), first, "written again");
    std::fs::remove_dir_all(path).unwrap();
}

/// STO-0002: 20 chunks a tick, and no more while 128 writes are under way.
#[test]
fn the_writes_under_way_are_bounded() {
    let (path, _world, mut players, _requests) = flat("save-bound", "");
    let centers = [0, 10, 20, 30].map(|x| ChunkPos { x, z: 0 });
    let changed: Vec<_> = centers
        .into_iter()
        .flat_map(|center| {
            hold(&mut players, center);
            (-3..=3).flat_map(move |x| {
                (-3..=3).map(move |z| ChunkPos {
                    x: center.x + x,
                    z: center.z + z,
                })
            })
        })
        .collect();
    players.saver.hold_writes(Duration::from_secs(3));
    let glass = Block::GLASS.default_state();
    for &pos in &changed {
        for center in centers {
            players.game.hold_spawn(center);
        }
        players.game.set_block(pos, BOTTOM, glass).unwrap();
    }
    light_is_back(&mut players);
    for expected in [20, 40, 60, 80, 100, 120, 128, 128] {
        players.tick();
        assert_eq!(players.saver.pending(), expected);
    }
    // A full save waits for nothing and takes them all.
    players.save();
    assert_eq!(players.saver.pending(), changed.len());
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// Files the disk refuses, with more chunks in them than the bound, hold back no other.
#[test]
fn refused_writes_do_not_stop_the_others() {
    let (path, world, mut players, _requests) = flat("save-refused", "");
    // 196 chunks in the region 0,0, and one in the region 1,0.
    let centers = [(3, 3), (10, 3), (17, 3), (3, 10)].map(|(x, z)| ChunkPos { x, z });
    let healthy = ChunkPos { x: 40, z: 3 };
    let region = region_file(&world.dir);
    std::fs::create_dir_all(region.parent().unwrap()).unwrap();
    // An empty region file: read as such, then refused.
    std::fs::write(&region, [0; 8192]).unwrap();
    for center in centers.into_iter().chain([healthy]) {
        hold(&mut players, center);
    }
    let writable = std::fs::metadata(&region).unwrap().permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    std::fs::set_permissions(&region, read_only).unwrap();
    // Root writes it all the same: nothing to test then.
    if std::fs::File::options().write(true).open(&region).is_ok() {
        return;
    }
    let glass = Block::GLASS.default_state();
    let refused = centers.into_iter().flat_map(|center| {
        (-3..=3).flat_map(move |x| {
            (-3..=3).map(move |z| ChunkPos {
                x: center.x + x,
                z: center.z + z,
            })
        })
    });
    for pos in refused.chain([healthy]) {
        players.game.set_block(pos, BOTTOM, glass).unwrap();
    }
    light_is_back(&mut players);
    wait("held back by the refused ones", || {
        for center in centers.into_iter().chain([healthy]) {
            players.game.hold_spawn(center);
        }
        players.tick();
        stored(&world.dir, healthy) == Some(Block::GLASS)
    });
    std::fs::set_permissions(&region, writable).unwrap();
    players.close();
    assert_eq!(stored(&world.dir, centers[0]), Some(Block::GLASS));
    std::fs::remove_dir_all(path).unwrap();
}

/// `saveEverything`: the players who are in, and the time of `level.dat`.
#[test]
fn a_full_save_writes_the_players_and_the_time_and_so_does_the_stop() {
    let (path, world, mut players, requests) = flat("save-full", "");
    let (_sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    for _ in 0..7 {
        players.tick();
    }
    assert!(!saved(&world.dir, 1));
    // `load_level` restores a missing file: only once nothing writes it.
    let time = |dir: &WorldDir| dir.load_level().unwrap().unwrap().value.time;
    players.save();
    let now = players.game.time();
    // The file thread answers in order: what was asked before is done.
    let (reply, done) = oneshot::channel();
    players.storage.load(2, reply);
    assert!(done.blocking_recv().is_ok());
    assert!(saved(&world.dir, 1));
    assert_eq!(time(&world.dir), now);
    for _ in 0..5 {
        players.tick();
    }
    players.close();
    assert_eq!(time(&world.dir), now + 5);
    std::fs::remove_dir_all(path).unwrap();
}

const CHILD: &str = "BLAZEROD_KILLED_WORLD";
const SETTINGS: &str = "sync-chunk-writes=false\n";
/// Two region files, on both sides of an axis.
const CENTERS: [ChunkPos; 2] = [ChunkPos { x: 0, z: 0 }, ChunkPos { x: -5, z: 2 }];
const NOISE: [Block; 6] = [
    Block::STONE,
    Block::GLASS,
    Block::DIRT,
    Block::SAND,
    Block::BEDROCK,
    Block::COBBLESTONE,
];

fn changed_chunks() -> Vec<ChunkPos> {
    let around = |center: ChunkPos| {
        (-1..=1).flat_map(move |x| {
            (-3..=3).map(move |z| ChunkPos {
                x: center.x + x * 2,
                z: center.z + z,
            })
        })
    };
    CENTERS.into_iter().flat_map(around).collect()
}

/// The blocks the chunk at `pos` holds after its `generation`-th change: the generation itself,
/// then noise drawn from both, more or less of it so that the chunk changes size. A chunk read
/// in the place of another does not pass for it.
fn blocks(pos: ChunkPos, generation: u32) -> impl Iterator<Item = ((i32, i32, i32), BlockState)> {
    let of_place = (pos.x as u32)
        .wrapping_mul(0x85eb_ca6b)
        .wrapping_add(pos.z as u32)
        .wrapping_mul(0xc2b2_ae35);
    let place = |i: i32| (i % 16, world::MIN_Y + 40 + i / 256, i / 16 % 16);
    let marker = (0..32).map(move |i| {
        let bit = generation >> i & 1;
        (place(i), NOISE[bit as usize].default_state())
    });
    let noise = (0..(generation % 4 * 600) as i32).map(move |i| {
        let drawn = (generation ^ of_place ^ i as u32).wrapping_mul(0x9e37_79b9) >> 16;
        let state = NOISE[drawn as usize % NOISE.len()].default_state();
        (place(256 + i), state)
    });
    marker.chain(noise)
}

/// Changes and saves through the paths of the server, until it is killed.
fn write_until_killed(dir: &Path, first: u32) {
    let (_world, mut players, requests) = reopen(dir, SETTINGS);
    let (_sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    for center in CENTERS {
        hold(&mut players, center);
    }
    let chunks = changed_chunks();
    let deadline = Instant::now() + Duration::from_secs(60);
    for generation in (first..).take_while(|_| Instant::now() < deadline) {
        for center in CENTERS {
            players.game.hold_spawn(center);
        }
        for &pos in &chunks {
            for (at, state) in blocks(pos, generation) {
                players.game.set_block(pos, at, state);
            }
        }
        players.receive();
        players.tick();
        players.save();
        let mut out = std::io::stdout();
        writeln!(out, "saved {generation}").unwrap();
        out.flush().unwrap();
        // The writer is never left without work, nor far behind.
        while players.saver.pending() > chunks.len() / 2 {
            sleep(Duration::from_millis(1));
        }
    }
}

/// Everything reads back whole, and no older than at the last look.
fn read_back(dir: &Path, seen: &mut HashMap<ChunkPos, u32>, time: &mut i64) {
    let world = WorldDir::open(dir).unwrap();
    let folder = world.dimension_dir("minecraft:overworld").unwrap();
    let mut regions = RegionStorage::read_only(folder.join("region"));
    let dimension = Dimension {
        min_y: world::MIN_Y,
        height: world::HEIGHT,
        sky_light: true,
        biomes: &WORLDGEN_BIOME.registry,
    };
    for pos in changed_chunks() {
        let nbt = regions.read(pos).unwrap();
        assert!(!regions.is_damaged(pos), "{pos:?}");
        let Some(nbt) = nbt else {
            assert!(!seen.contains_key(&pos), "{pos:?} is gone");
            continue;
        };
        let (root, _) = read_named(&nbt, u64::MAX).unwrap();
        let chunk = saved_chunk::read(&root, pos, &dimension).unwrap();
        let block = |(x, y, z)| chunk.chunk().block(x, y, z);
        let stone = NOISE[0].default_state();
        let generation = blocks(pos, 0)
            .take(32)
            .enumerate()
            .fold(0, |sum, (i, (at, _))| {
                sum | u32::from(block(at) != stone) << i
            });
        for (at, state) in blocks(pos, generation) {
            assert_eq!(block(at), state, "{pos:?} is torn, at {at:?}");
        }
        let last = seen.insert(pos, generation).unwrap_or(0);
        assert!(generation >= last, "{pos:?} went back in time");
    }
    for entry in std::fs::read_dir(folder.join("region")).unwrap() {
        let name = entry.unwrap().file_name();
        assert!(!name.to_string_lossy().contains("corrupted"), "{name:?}");
    }
    let level = world.load_level().unwrap().unwrap().value;
    assert!(level.time >= *time);
    *time = level.time;
    assert!(saved(&world, 1));
}

/// The binary running this test is run again, to change and save the world until it is
/// killed, at various moments of its saves. A process which dies, not a machine which loses
/// power.
#[test]
fn a_killed_server_leaves_a_world_that_reads_back() {
    if let Some(dir) = std::env::var_os(CHILD) {
        let first = std::env::var(format!("{CHILD}_FIRST")).unwrap();
        write_until_killed(Path::new(&dir), first.parse().unwrap());
        return;
    }
    let dir = test_dir("save-killed");
    let (mut seen, mut time) = (HashMap::new(), 0);
    let name = std::thread::current().name().unwrap().to_owned();
    for round in 0..8_u32 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([&name, "--exact", "--nocapture", "--test-threads=1"])
            .env(CHILD, &dir)
            .env(format!("{CHILD}_FIRST"), (round * 100_000 + 1).to_string())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        // Kept until the end: a child which can no longer write what it saves fails by itself.
        let mut saves = lines.map(Result::unwrap).filter(|l| l.contains("saved "));
        let count = saves.by_ref().take(2 + round as usize).count();
        sleep(Duration::from_millis(u64::from(round * 7 % 23)));
        // Still running: it did not fail on its own.
        assert_eq!(child.try_wait().unwrap(), None, "round {round}");
        assert_eq!(count, 2 + round as usize, "round {round}");
        child.kill().unwrap();
        child.wait().unwrap();
        drop(saves);
        read_back(&dir, &mut seen, &mut time);
    }
    assert_eq!(seen.len(), changed_chunks().len());
    std::fs::remove_dir_all(dir).unwrap();
}

/// What a tick costs while there is much to write. In `release`, with `--ignored`.
#[test]
#[ignore = "a measurement"]
fn tick_cost_with_many_chunks_to_write() {
    let (path, _world, mut players, _requests) = flat("save-cost", "");
    let centers: Vec<_> = (0..40)
        .map(|i| ChunkPos {
            x: i % 8 * 9,
            z: i / 8 * 9,
        })
        .collect();
    let mut chunks = Vec::new();
    for &center in &centers {
        players.game.hold_spawn(center);
        for x in -3..=3 {
            for z in -3..=3 {
                chunks.push(ChunkPos {
                    x: center.x + x,
                    z: center.z + z,
                });
            }
        }
    }
    for &center in &centers {
        hold(&mut players, center);
    }
    let mut ticks = Vec::new();
    let mut saves = Vec::new();
    let states = [Block::GLASS.default_state(), Block::STONE.default_state()];
    let mut next = chunks.iter().copied().enumerate().cycle();
    let mut changes = 0;
    for tick in 0..2000 {
        for &center in &centers {
            players.game.hold_spawn(center);
        }
        let start = Instant::now();
        // 100 chunks changed every tick, so that the eager saves never run out.
        for (_, pos) in next.by_ref().take(100) {
            let state = states[changes / chunks.len() % 2];
            players.game.set_block(pos, BOTTOM, state);
            changes += 1;
        }
        players.receive();
        players.tick();
        if tick % 400 == 399 {
            let before = Instant::now();
            players.save();
            saves.push(before.elapsed());
        }
        ticks.push(start.elapsed());
        sleep(Duration::from_millis(50).saturating_sub(start.elapsed()));
    }
    ticks.sort_unstable();
    saves.sort_unstable();
    let mut out = std::io::stdout();
    let _ = writeln!(
        out,
        "{} chunks, tick p50 {:?}, p95 {:?}, max {:?}; full saves {:?}; {} pending",
        chunks.len(),
        ticks[ticks.len() / 2],
        ticks[ticks.len() * 95 / 100],
        ticks[ticks.len() - 1],
        saves,
        players.saver.pending(),
    );
    let before = Instant::now();
    players.close();
    let _ = writeln!(
        out,
        "stop, with what is left to write: {:?}",
        before.elapsed()
    );
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn a_written_block_is_lit_up_to_the_neighbor_chunk() {
    let (path, _world, mut players, _requests) = flat("torch-neighbor", "");
    let (a, b) = (ChunkPos { x: 0, z: 0 }, ChunkPos { x: -1, z: 0 });
    hold(&mut players, a);
    // Both get a file.
    let glass = Block::GLASS.default_state();
    players.game.set_block(a, BOTTOM, glass).unwrap();
    players.game.set_block(b, BOTTOM, glass).unwrap();
    for _ in 0..200 {
        players.receive();
        sleep(Duration::from_millis(2));
    }
    let _ = players.game.take_changed_chunks(Instant::now());
    let torch = Block::TORCH.default_state();
    players.game.set_block(a, (0, -60, 5), torch).unwrap();
    wait("the neighbor is not relit", || {
        players.game.hold_spawn(a);
        players.receive();
        let (chunks, _) = players.game.take_changed_chunks(Instant::now());
        chunks.iter().any(|c| c.chunk.pos() == b)
    });
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// The chunk its file holds.
fn chunk_file(world: &WorldDir, pos: ChunkPos) -> saved_chunk::SavedChunk {
    let folder = world
        .dimension_dir("minecraft:overworld")
        .unwrap()
        .join("region");
    let bytes = RegionStorage::read_only(&folder)
        .read(pos)
        .unwrap()
        .unwrap();
    let (root, _) = read_named(&bytes, u64::MAX).unwrap();
    let dimension = Dimension {
        min_y: world::MIN_Y,
        height: world::HEIGHT,
        sky_light: true,
        biomes: &WORLDGEN_BIOME.registry,
    };
    saved_chunk::read(&root, pos, &dimension).unwrap()
}

/// Stopped at once after a block is placed against a border: both files hold the light.
#[test]
fn light_across_a_border_is_in_the_files_after_a_stop() {
    let (path, world, mut players, _requests) = flat("save-light", "");
    let (a, b) = (ChunkPos { x: 0, z: 0 }, ChunkPos { x: -1, z: 0 });
    hold(&mut players, a);
    // Only `a` has a file before the torch: `b` gets one from its light alone.
    let glass = Block::GLASS.default_state();
    players.game.set_block(b, BOTTOM, glass).unwrap();
    let torch = Block::TORCH.default_state();
    players.game.set_block(a, (0, -60, 5), torch).unwrap();
    players.close();
    let neighbor = chunk_file(&world.dir, b);
    assert!(chunk_file(&world.dir, a).light_is_correct() && neighbor.light_is_correct());
    let blazerod_world::light::SectionLight::Data(data) = &neighbor.light.block[1] else {
        panic!("no light next to the torch");
    };
    // At (15, -60, 5).
    assert_eq!(data[(4 << 8 | 5 << 4 | 15) / 2] >> 4, 13);
    std::fs::remove_dir_all(path).unwrap();
}

/// A chunk beyond what the tick holds cannot be saved with its new light: its file loses the old.
#[test]
fn light_reaching_a_chunk_the_tick_does_not_hold_is_dropped_from_its_file() {
    let (path, world, mut players, _requests) = flat("save-outdated", "");
    let (inside, outside) = (ChunkPos { x: 3, z: 0 }, ChunkPos { x: 4, z: 0 });
    hold(&mut players, outside);
    let glass = Block::GLASS.default_state();
    players.game.set_block(outside, BOTTOM, glass).unwrap();
    players.close();
    assert!(chunk_file(&world.dir, outside).light_is_correct());
    drop(world);

    let (world, mut players, _requests) = reopen(&path, "");
    hold(&mut players, ChunkPos { x: 0, z: 0 });
    assert!(!players.game.has_chunk(outside));
    let torch = Block::TORCH.default_state();
    players.game.set_block(inside, (15, -60, 5), torch).unwrap();
    players.close();
    assert!(!chunk_file(&world.dir, outside).light_is_correct());
    std::fs::remove_dir_all(path).unwrap();
}

/// A light thread which does not answer, as one the stop gives up on: what it has not lit is
/// written without `isLightOn`, the unchanged neighbor included.
#[test]
fn a_stop_without_the_light_leaves_it_out_of_the_files() {
    let (path, world, mut players, _requests) = flat("save-no-light", "");
    let (a, b) = (ChunkPos { x: 0, z: 0 }, ChunkPos { x: -1, z: 0 });
    hold(&mut players, a);
    let glass = Block::GLASS.default_state();
    players.game.set_block(b, BOTTOM, glass).unwrap();
    wait("not written", || {
        players.game.hold_spawn(a);
        players.receive();
        players.save();
        stored(&world.dir, b) == Some(Block::GLASS) && chunk_file(&world.dir, b).light_is_correct()
    });
    let (light, commands, _answers) = Light::scripted();
    drop(commands);
    std::mem::replace(&mut players.light, light).close();
    let torch = Block::TORCH.default_state();
    players.game.set_block(a, (0, -60, 5), torch).unwrap();
    players.close();
    assert!(!chunk_file(&world.dir, a).light_is_correct());
    assert!(!chunk_file(&world.dir, b).light_is_correct());
    std::fs::remove_dir_all(path).unwrap();
}

/// A chunk the tick has only asked for is not one it holds: let go of before it arrives, it would
/// not be saved, so what the thread sends is written.
#[test]
fn an_outdated_chunk_the_tick_still_waits_for_is_written() {
    let (path, world, mut players, _requests) = flat("save-asked", "");
    let at = ChunkPos { x: 0, z: 0 };
    let (light, _commands, answers) = Light::scripted();
    std::mem::replace(&mut players.light, light).close();
    // Asked for, and never answered.
    players.game.hold_spawn(at);
    players.receive();
    assert!(!players.game.has_chunk(at));
    let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
    let flat = world::flat_generator(&FlatSettings::default_with(plains));
    let mut chunk = LoadedChunk::new(flat.generate(at), Arc::new(flat.light(true)));
    chunk.set_block(0, world::MIN_Y, 0, Block::GLASS.default_state());
    let answer = Answer {
        pos: at,
        request: 0,
        loading: Ok(Arc::new(chunk)),
        sendable: false,
        whole: false,
        changed: Default::default(),
        outdated: true,
    };
    assert!(answers.send(answer).is_ok());
    players.receive();
    // Let go of before it arrived.
    players.close();
    assert_eq!(stored(&world.dir, at), Some(Block::GLASS));
    std::fs::remove_dir_all(path).unwrap();
}

/// The thread may send a chunk to be written without light just before the tick takes it back:
/// the copy of the tick is the one to be saved.
#[test]
fn an_outdated_chunk_the_tick_holds_is_not_written() {
    let (path, world, mut players, _requests) = flat("save-held", "");
    let at = ChunkPos { x: 0, z: 0 };
    hold(&mut players, at);
    let (light, _commands, answers) = Light::scripted();
    std::mem::replace(&mut players.light, light).close();
    let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
    let flat = world::flat_generator(&FlatSettings::default_with(plains));
    let mut older = LoadedChunk::new(flat.generate(at), Arc::new(flat.light(true)));
    older.set_block(0, world::MIN_Y, 0, Block::GLASS.default_state());
    let answer = Answer {
        pos: at,
        request: 0,
        loading: Ok(Arc::new(older)),
        sendable: false,
        whole: false,
        changed: Default::default(),
        outdated: true,
    };
    assert!(answers.send(answer).is_ok());
    players.receive();
    assert_eq!(players.saver.pending(), 0);
    players.close();
    assert_eq!(stored(&world.dir, at), None);
    std::fs::remove_dir_all(path).unwrap();
}

/// A stack of one stone.
fn stone() -> blazerod_game::inventory::Stack {
    let mut entry = Compound::new();
    entry.insert("Slot", Tag::Byte(0));
    entry.insert("id", Tag::String("minecraft:stone".into()));
    let mut file = Compound::new();
    file.insert("Inventory", Tag::List(vec![Tag::Compound(entry)]));
    let Slot::Stack(stack) = Inventory::read(&file).slots[0].clone() else {
        panic!("no stack");
    };
    stack
}

/// How many entities the file of `pos` holds.
fn items_filed(dir: &WorldDir, pos: ChunkPos) -> usize {
    let folder = dir.dimension_dir("minecraft:overworld").unwrap();
    let mut regions = RegionStorage::read_only(folder.join("entities"));
    let Ok(Some(nbt)) = regions.read(pos) else {
        return 0;
    };
    let (root, _) = read_named(&nbt, u64::MAX).unwrap();
    match root.get("Entities") {
        Some(Tag::List(items)) => items.len(),
        _ => 0,
    }
}

/// The autosave hands the items of the loaded chunks to the entity thread.
#[test]
fn a_full_save_writes_the_items_which_stay_on_the_ground() {
    let (path, world, mut players, _requests) = flat("save-items", "");
    let at = ChunkPos { x: 0, z: 0 };
    hold(&mut players, at);
    players.game.spawn_item([8.5, -60.0, 8.5], stone());
    // The autosave passes over the items of a chunk whose entity file is still being read, and
    // the terrain may be there before it: saved again, as the next autosave does.
    wait("the item is not written", || {
        players.receive();
        players.save();
        items_filed(&world.dir, at) == 1
    });
    assert_eq!(players.game.items().len(), 1);
    players.close();
    std::fs::remove_dir_all(path).unwrap();
}

/// The block at the bottom of the corner of `pos` in its file, and whether the file says that
/// its light is right. `None` while it cannot be read.
fn filed(dir: &WorldDir, pos: ChunkPos) -> Option<(Block, bool)> {
    let folder = dir.dimension_dir("minecraft:overworld").unwrap();
    let mut regions = RegionStorage::read_only(folder.join("region"));
    let nbt = regions.read(pos).ok()??;
    let (root, _) = read_named(&nbt, u64::MAX).ok()?;
    let dimension = Dimension {
        min_y: world::MIN_Y,
        height: world::HEIGHT,
        sky_light: true,
        biomes: &WORLDGEN_BIOME.registry,
    };
    let saved = saved_chunk::read(&root, pos, &dimension).ok()?;
    let block = saved.chunk().block(0, world::MIN_Y, 0).block();
    Some((block, saved.light_is_correct()))
}

/// The process may be killed while the stop waits for the light (#543): what changed is then
/// on disk already, and no file says that a light which is behind is right.
#[test]
fn what_changed_is_on_disk_when_the_stop_waits_for_the_light() {
    let (path, world, mut players, requests) = flat("save-before-light", "");
    let (_sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    let (at, near) = (ChunkPos { x: 0, z: 0 }, ChunkPos { x: 1, z: 0 });
    hold(&mut players, at);
    let glass = Block::GLASS.default_state();
    players.game.set_block(near, BOTTOM, glass).unwrap();
    wait("the neighbor has no file with its light", || {
        players.game.hold_spawn(at);
        players.receive();
        players.save();
        filed(&world.dir, near) == Some((Block::GLASS, true))
    });
    // From here on, the light of what is written does not reach the game before the stop.
    players.game.set_block(at, BOTTOM, glass).unwrap();
    // Out of reach of the player, who appears at random within 10 blocks of the origin.
    players.game.spawn_item([14.5, -60.0, 14.5], stone());
    players.tick();
    let (dir, now) = (world.dir.clone(), players.game.time());
    let looked = std::rc::Rc::new(std::cell::Cell::new(false));
    let seen = looked.clone();
    players.before_the_light = Some(Box::new(move |players| {
        // Nothing more is made from here on, so that the light does not wait for it.
        assert!(players.source.is_halted());
        wait("the changed chunks are not written", || {
            filed(&dir, at) == Some((Block::GLASS, false))
                && filed(&dir, near) == Some((Block::GLASS, false))
        });
        wait("the item is not written", || items_filed(&dir, at) == 1);
        // `level.dat` is read once its thread is done with it.
        let _ = players.storage.done().recv();
        assert!(saved(&dir, 1));
        assert_eq!(dir.load_level().unwrap().unwrap().value.time, now);
        seen.set(true);
    }));
    players.close();
    assert!(looked.get());
    // The light came: the files have it.
    assert_eq!(filed(&world.dir, at), Some((Block::GLASS, true)));
    assert_eq!(filed(&world.dir, near), Some((Block::GLASS, true)));
    std::fs::remove_dir_all(path).unwrap();
}

/// As `MinecraftServer.saveEverything` and `PlayerList.remove`: what is handed over during play,
/// at the autosave or after a departure, is written once the players saved before are. The tick
/// does not wait: it would never return here.
#[test]
fn chunks_handed_over_during_play_are_written_after_the_players() {
    for leaves in [false, true] {
        let (path, world, mut players, requests) = flat("save-players-first-running", "");
        let (sender, _queue) = connect(&mut players, &requests, 1);
        settle(&mut players);
        let at = ChunkPos { x: 0, z: 0 };
        hold(&mut players, at);
        let glass = Block::GLASS.default_state();
        players.game.set_block(at, BOTTOM, glass).unwrap();
        // Their file is written only once somebody waits for it.
        players.storage.hold();
        if leaves {
            drop(sender);
            players.receive();
            light_is_back(&mut players);
            players.tick();
        } else {
            players.save();
        }
        let deadline = patient();
        while filed(&world.dir, at).is_none_or(|(block, _)| block != Block::GLASS) {
            waited(deadline);
        }
        assert!(saved(&world.dir, 1), "the chunk before the player file");
        players.close();
        std::fs::remove_dir_all(path).unwrap();
    }
}

/// As `MinecraftServer.stopServer`: the players' files are written before a chunk is handed to
/// its writer, so that a kill in between leaves what one of them took from a chest or from the
/// ground in both places rather than in none.
#[test]
fn the_stop_writes_the_players_before_the_chunks() {
    let (path, world, mut players, requests) = flat("save-players-first", "");
    let (_sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    let at = ChunkPos { x: 0, z: 0 };
    hold(&mut players, at);
    let glass = Block::GLASS.default_state();
    players.game.set_block(at, BOTTOM, glass).unwrap();
    // Their file is written only once somebody waits for it.
    players.storage.hold();
    let dir = world.dir.clone();
    let seen = std::rc::Rc::new(std::cell::Cell::new(None));
    let look = seen.clone();
    players.at_the_hand_over = Some(Box::new(move |_| look.set(Some(saved(&dir, 1)))));
    players.close();
    assert_eq!(seen.get(), Some(true), "chunks before the player file");
    std::fs::remove_dir_all(path).unwrap();
}

mod held_read;

/// What `line` of the console says.
fn said(players: &mut Players, line: &str) -> Vec<String> {
    let lines = players.run_console(line, true).lines;
    lines.iter().map(|line| format!("{line:?}")).collect()
}

/// A recipe earned in the game is in the file of the advancements, and taken back it is not
/// taught again after a new start, though what taught it is still in the inventory.
#[test]
fn an_advancement_earned_in_the_game_is_saved_and_holds_after_a_new_login() {
    let (path, world, mut players, requests) = flat("players-advancements", "");
    let (_sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    players.run_console("give p1 minecraft:oak_log", true);
    players.tick();
    let taken = said(&mut players, "recipe take p1 minecraft:oak_planks");
    assert!(taken[0].contains("Took 1 recipe"), "{taken:?}");
    players.close();
    let file = world.dir.load_advancements(1).unwrap().expect("a file");
    assert!(file.contains("minecraft:recipes/building_blocks/oak_planks"));
    assert!(file.contains("has_the_recipe"));
    drop(world);

    let (_world, mut players, requests) = reopen(&path, "");
    let (_sender, _queue) = connect(&mut players, &requests, 1);
    settle(&mut players);
    players.tick();
    // It is still unknown: giving it teaches it.
    let given = said(&mut players, "recipe give p1 minecraft:oak_planks");
    assert!(given[0].contains("Unlocked 1 recipe"), "{given:?}");
}
