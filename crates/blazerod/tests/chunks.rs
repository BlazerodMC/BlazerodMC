//! A flat world which already has region files, on the running binary: its chunks are sent as
//! stored, what cannot be read is left alone, and only their light is written again.

use crate::common;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use blazerod_data::Block;
use blazerod_data::packets::play::clientbound as ids;
use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_game::chunk_packet::encode_level_chunk;
use blazerod_game::chunk_view::ChunkView;
use blazerod_nbt::{Compound, Tag, read_named, write_named};
use blazerod_protocol::common::KeepAlive;
use blazerod_protocol::configuration;
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::play::serverbound::ChunkBatchReceived;
use blazerod_protocol::play::{Clientbound, Serverbound};
use blazerod_protocol::{Decode, Reader, VarInt};
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::flat::{FlatGenerator, FlatSettings};
use blazerod_world::light::{ChunkLight, SectionLight};
use blazerod_world::region::{Compression, RegionStorage};
use blazerod_world::save::WorldDir;
use blazerod_world::saved_chunk::{self, Dimension, SavedChunk};

use crate::common::Server;
use crate::common::client::{
    Client, assert_finish, assert_registries, assert_start, assert_synchronized,
    client_information, finish, known, packs,
};

const NOTCH: u128 = 0xb50a_d385_829d_3141_a216_7e7d_7539_ba7f;

fn settings(view_distance: i32) -> String {
    format!("online-mode=false\nview-distance={view_distance}")
}

fn region_folder(dir: &Path) -> PathBuf {
    dir.join("world/dimensions/minecraft/overworld/region")
}

fn generator() -> FlatGenerator {
    let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
    let biomes = WORLDGEN_BIOME.registry.entries.len() as u16;
    FlatSettings::default_with(plains).generator(-64, 384, biomes)
}

/// A flat chunk with a diamond pillar, which no generator makes.
fn built(pos: ChunkPos) -> Chunk {
    let mut chunk = generator().generate(pos);
    for (x, z) in [(0, 0), (7, 9)] {
        // Grass under a block turns to dirt at a random tick, which would change the chunk.
        chunk.set_block(x, -61, z, Block::DIRT.default_state());
        for y in -60..=20 {
            chunk.set_block(x, y, z, Block::DIAMOND_BLOCK.default_state());
        }
    }
    chunk
}

fn overworld() -> Dimension<'static> {
    Dimension {
        min_y: -64,
        height: 384,
        sky_light: true,
        biomes: &WORLDGEN_BIOME.registry,
    }
}

/// Writes these chunks, the ones in `old` as of another version, and returns what the others
/// read back as.
fn store(dir: &Path, chunks: &[ChunkPos], old: &[ChunkPos]) -> HashMap<ChunkPos, Chunk> {
    let mut regions = RegionStorage::new(region_folder(dir), Compression::Deflate, false);
    let dimension = overworld();
    let mut read = HashMap::new();
    for &pos in chunks {
        let light = generator().light(true);
        let mut root = SavedChunk::new(built(pos), light).write(&dimension);
        if old.contains(&pos) {
            root.insert("DataVersion", Tag::Int(1));
        } else {
            let saved = saved_chunk::read(&root, pos, &dimension).unwrap();
            read.insert(pos, saved.chunk().clone());
        }
        let mut nbt = Vec::new();
        write_named(&root, &mut nbt);
        regions.write(pos, &nbt).unwrap();
    }
    regions.close().unwrap();
    read
}

/// The names and bytes of the region folder.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let entries = std::fs::read_dir(region_folder(dir)).unwrap();
    let mut files: Vec<_> = entries
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            (name, std::fs::read(entry.path()).unwrap())
        })
        .collect();
    files.sort();
    files
}

fn enter(server: &Server) -> Client {
    let mut client = Client::join_as(server, "Notch", Some(256), ClientIntent::Login);
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_registries(&mut client, true);
    client.send(finish());
    client
}

/// [`enter`] where the chunks of the spawn take long to generate: about 10 s in a debug build,
/// more on a loaded machine. The server says nothing until then, but for its keep alives.
fn enter_slowly(server: &Server) -> Client {
    let mut client = Client::join_as(server, "Notch", Some(256), ClientIntent::Login);
    let patience = Some(Duration::from_secs(60));
    client.stream.set_read_timeout(patience).unwrap();
    client.send(client_information("en_us"));
    assert_start(&mut client);
    client.send(packs(known()));
    assert_synchronized(&mut client, true);
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        assert!(Instant::now() < deadline, "the spawn is never prepared");
        let body = client.packet();
        let Ok(configuration::Clientbound::KeepAlive(alive)) =
            configuration::Clientbound::decode(&body)
        else {
            assert_finish(&body);
            break;
        };
        let answer = KeepAlive { id: alive.id };
        client.send(configuration::Serverbound::KeepAlive(answer));
    }
    client.send(finish());
    client
}

fn id_of(body: &[u8]) -> i32 {
    VarInt::decode(&mut Reader::new(body)).unwrap().0
}

/// The chunk packets, by position, until `count` have arrived.
fn chunks(client: &mut Client, count: usize) -> HashMap<ChunkPos, Vec<u8>> {
    let mut chunks = HashMap::new();
    while chunks.len() < count {
        let body = client.packet();
        if id_of(&body) == ids::LEVEL_CHUNK_WITH_LIGHT {
            let mut rest = Reader::new(&body[1..]);
            let x = i32::decode(&mut rest).unwrap();
            let z = i32::decode(&mut rest).unwrap();
            assert!(chunks.insert(ChunkPos { x, z }, body).is_none());
        } else if id_of(&body) == ids::CHUNK_BATCH_FINISHED {
            let ack = ChunkBatchReceived {
                desired_chunks_per_tick: 64.0,
            };
            let ack = client.encode(&Serverbound::ChunkBatchReceived(ack));
            client.stream.write_all(&ack).unwrap();
        }
    }
    chunks
}

fn view_size(distance: i32) -> usize {
    let mut size = 0;
    let center = ChunkPos { x: 0, z: 0 };
    ChunkView::difference(None, Some(ChunkView { center, distance }), |_, _| size += 1);
    size
}

/// The packet without its light, which the unit tests look at.
fn without_light(chunk: &Chunk) -> Vec<u8> {
    let none = || vec![SectionLight::Absent; 26].into_boxed_slice();
    let light = ChunkLight {
        sky: none(),
        block: none(),
    };
    let mut body = Vec::new();
    encode_level_chunk(chunk, &light, None, &mut body).unwrap();
    // Four empty masks and two empty lists.
    body.truncate(body.len() - 6);
    body
}

#[test]
fn stored_chunks_are_sent_and_written_again_for_their_light_only() {
    let stored: Vec<ChunkPos> = [(0, 0), (1, 0), (-1, -1), (0, 2), (40, 0)]
        .map(|(x, z)| ChunkPos { x, z })
        .into();
    let mut before = Vec::new();
    let mut read = HashMap::new();
    let settings = settings(3);
    let mut server = Server::start_with("chunks-sent", &settings, &[], |dir| {
        read = store(dir, &stored, &[]);
        before = files(dir);
    });
    let mut client = enter(&server);
    let received = chunks(&mut client, view_size(3));
    let mut seen = 0;
    for (&pos, body) in &received {
        let expected = read.get(&pos).cloned();
        seen += usize::from(expected.is_some());
        let expected = expected.unwrap_or_else(|| generator().generate(pos));
        assert!(body.starts_with(&without_light(&expected)), "{pos:?}");
    }
    assert!(seen >= 3, "{seen}");
    server.stop();
    // The stored light was not that of the blocks: written again, the blocks as they were.
    let written = files(&server.dir);
    assert_ne!(written, before);
    let dimension = overworld();
    let mut storage = RegionStorage::read_only(region_folder(&server.dir));
    for (&pos, expected) in &read {
        let nbt = storage.read(pos).unwrap().unwrap();
        let (root, _) = read_named(&nbt, u64::MAX).unwrap();
        let saved = saved_chunk::read(&root, pos, &dimension).unwrap();
        assert!(saved.light_is_correct(), "{pos:?}");
        assert_eq!(
            without_light(saved.chunk()),
            without_light(expected),
            "{pos:?}"
        );
    }
    // Its light now is: started again, the server writes nothing.
    let command = common::blazerod();
    let mut again = Server::spawn(command, server.dir.clone());
    let mut client = enter(&again);
    chunks(&mut client, view_size(3));
    again.stop();
    assert_eq!(files(&server.dir), written);
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    // The spawn of the new world is on what was built at (0, 0).
    let level = world.load_level().unwrap().unwrap().value;
    assert!(level.spawn.pos[1] > -60, "{:?}", level.spawn.pos);
    assert!(world.load_player(NOTCH).unwrap().value.is_some());
}

#[test]
fn a_misplaced_chunk_is_reported_in_the_debug_folder() {
    let here = ChunkPos { x: 1, z: 0 };
    let settings = settings(3);
    let mut server = Server::start_with("chunks-misplaced", &settings, &[], |dir| {
        store(dir, &[here], &[]);
        let mut regions = RegionStorage::new(region_folder(dir), Compression::Deflate, false);
        let nbt = regions.read(here).unwrap().unwrap();
        let (mut root, _) = read_named(&nbt, u64::MAX).unwrap();
        root.insert("xPos", Tag::Int(9));
        let mut nbt = Vec::new();
        write_named(&root, &mut nbt);
        regions.write(here, &nbt).unwrap();
        regions.close().unwrap();
    });
    let mut client = enter(&server);
    chunks(&mut client, view_size(3));
    server.stop();
    let report = std::fs::read_dir(server.dir.join("debug")).unwrap().next();
    let report = report.expect("a report").unwrap().path();
    let name = report.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("chunk-world-"), "{name}");
    let report = std::fs::read_to_string(&report).unwrap();
    for part in ["invalid location", "Storage: chunk", "Position: [1, 0]"] {
        assert!(report.contains(part), "{report}");
    }
}

#[test]
fn a_chunk_of_another_version_is_a_hole_in_the_view() {
    let far = ChunkPos { x: 6, z: 0 };
    let mut before = Vec::new();
    let settings = settings(7);
    let mut server = Server::start_with("chunks-hole", &settings, &[], |dir| {
        store(dir, &[far], &[far]);
        before = files(dir);
    });
    let mut client = enter(&server);
    let received = chunks(&mut client, view_size(7) - 1);
    assert!(!received.contains_key(&far));
    server.read_until(|line| line.contains("Chunk [6, 0]") && line.contains("left untouched"));
    server.stop();
    assert_eq!(files(&server.dir), before);
}

#[test]
fn a_player_is_told_when_the_chunks_where_it_appears_cannot_be_loaded() {
    let spawn = ChunkPos { x: 2, z: 1 };
    let mut before = Vec::new();
    let settings = settings(3);
    let mut server = Server::start_with("chunks-refused", &settings, &[], |dir| {
        store(dir, &[spawn], &[spawn]);
        before = files(dir);
    });
    // Twice: the second connection tries again, and is told the same.
    for _ in 0..2 {
        let mut client = Client::join_as(&server, "Notch", Some(256), ClientIntent::Login);
        client.send(client_information("en_us"));
        assert_start(&mut client);
        client.send(packs(known()));
        // The registries, then the refusal in place of `finish_configuration`.
        let mut last = Vec::new();
        while let Some(body) = client.next() {
            last = body;
        }
        let text = String::from_utf8_lossy(&last);
        assert!(text.contains("cannot be loaded"), "{text}");
    }
    server.stop();
    assert_eq!(files(&server.dir), before);
    // Another version, which vanilla would convert: nothing to report.
    assert!(!server.dir.join("debug").exists());
    let world = WorldDir::open(server.dir.join("world")).unwrap();
    assert!(world.load_player(NOTCH).unwrap().value.is_none());
}

#[test]
fn a_stop_while_chunks_are_loading_is_clean() {
    // At view distance 32, the stop waits for the chunks being loaded.
    let _alone = common::alone();
    let settings = settings(32);
    let mut server = Server::start("chunks-stop", &settings);
    let _client = enter(&server);
    server.read_until(|line| line.contains("logged in"));
    let stdin = server.child.stdin.as_mut().unwrap();
    stdin.write_all(b"stop\n").unwrap();
    // Not `Server::stop`: the server itself may wait 5 s for the light under way, then 2 s for
    // the client, too close to its patience (#537). Only a hang reaches this limit.
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            break status;
        }
        assert!(
            Instant::now() < deadline,
            "server did not stop: {:#?}",
            server.lines.try_iter().collect::<Vec<_>>()
        );
        sleep(Duration::from_millis(10));
    };
    assert_eq!(status.code(), Some(0));
    WorldDir::open(server.dir.join("world")).unwrap();
}

#[test]
fn a_player_enters_a_new_normal_world_with_the_setting() {
    // A spectator: looking for ground would generate chunks while the client waits, too long
    // for a debug build on a loaded machine.
    let settings = format!(
        "{}\nlevel-type=normal\nlevel-seed=1\nexperimental-noise-terrain=true\ngamemode=spectator",
        settings(2)
    );
    let mut server = Server::start("chunks-noise", &settings);
    let warning = "experimental-noise-terrain is on: the terrain has no structures";
    assert!(server.startup.contains(warning), "{}", server.startup);
    let mut client = enter_slowly(&server);
    // `is_flat` and `sea_level` of the login packet: not a flat world, and its own sea.
    let spawn = loop {
        let body = client.packet();
        if id_of(&body) == ids::LOGIN {
            let Clientbound::Login(login) = Clientbound::decode(&body).unwrap() else {
                panic!("not a login");
            };
            break (login.spawn.is_flat, login.spawn.sea_level.0);
        }
    };
    assert_eq!(spawn, (false, 63));
    // The first one is enough: the others only take the time of a debug build.
    chunks(&mut client, 1);
    server.stop();
    // The stop says how far it got, to the last step.
    server.read_until(|line| line.contains("Stop: connections closed in "));
    // The decorations have changed them: they are saved.
    assert!(region_folder(&server.dir).join("r.0.0.mca").exists());
}

fn blocks(chunk: &Chunk) -> Vec<Block> {
    let column = |x| (0..16).flat_map(move |z| (-64..320).map(move |y| (x, y, z)));
    let all = (0..16).flat_map(column);
    all.map(|(x, y, z)| chunk.block(x, y, z).block()).collect()
}

/// The chunks of the world which are saved as decorated, as the region files hold them.
fn saved_as_decorated(dir: &Path) -> impl Iterator<Item = (ChunkPos, Compound)> {
    let mut regions = RegionStorage::read_only(region_folder(dir));
    // Those near a player then take their light, and the status which says it.
    let decorated =
        ["minecraft:features", "minecraft:light"].map(|status| Tag::String(status.into()));
    let square = (-16..16).flat_map(|x| (-16..16).map(move |z| ChunkPos { x, z }));
    square.filter_map(move |pos| {
        // The server may be writing: what cannot be read yet is not there yet.
        let nbt = regions.read(pos).ok()??;
        let (root, _) = read_named(&nbt, u64::MAX).ok()?;
        let status = root.get("status")?;
        decorated.contains(status).then_some((pos, root))
    })
}

/// The blocks of those chunks.
fn decorated_on_disk(dir: &Path) -> HashMap<ChunkPos, Chunk> {
    let dimension = overworld();
    let chunk = |(pos, root): (ChunkPos, Compound)| {
        let saved = saved_chunk::read(&root, pos, &dimension).unwrap();
        (pos, saved.chunk().clone())
    };
    saved_as_decorated(dir).map(chunk).collect()
}

/// Of the chunks which the whole view leaves decorated, those nothing flows in.
const MIN_COMPARED: usize = 100;

#[test]
fn a_kill_during_the_decorations_leaves_the_world_of_an_uninterrupted_run() {
    let settings = format!(
        "{}\nlevel-type=normal\nlevel-seed=1\nexperimental-noise-terrain=true\ngamemode=spectator\n\
         simulation-distance=0",
        settings(3)
    );
    // No random tick: one turns grass under water into dirt, in a chunk which has been
    // given to the player, whenever it happens to draw it.
    let still = |dir: &Path| {
        std::fs::create_dir_all(dir.join("world")).unwrap();
        let mut rules = Compound::new();
        rules.insert("minecraft:random_tick_speed", Tag::Int(0));
        let world = WorldDir::open(dir.join("world")).unwrap();
        let rules = Tag::Compound(rules);
        world
            .save_saved_data(None, "minecraft:game_rules", rules)
            .unwrap();
    };
    // One player, who is given its whole view: the client, and the chunk it stands in.
    let play = |server: &Server| {
        let mut client = enter_slowly(server);
        let given = chunks(&mut client, view_size(3));
        let middle = |axis: fn(&ChunkPos) -> i32| {
            let (low, high) = (given.keys().map(axis).min(), given.keys().map(axis).max());
            (low.unwrap() + high.unwrap()) / 2
        };
        let center = ChunkPos {
            x: middle(|at| at.x),
            z: middle(|at| at.z),
        };
        (client, center)
    };

    let mut whole = Server::start_with("chunks-whole", &settings, &[], still);
    let (client, center) = play(&whole);
    drop(client);
    whole.stop();
    let expected = decorated_on_disk(&whole.dir);

    // Killed as soon as three of its chunks are seen on disk. It may have written all of
    // them before this thread looks, on a machine which runs much else: then again.
    let mut attempts = 0;
    let (killed, before) = loop {
        let name = format!("chunks-killed-{attempts}");
        let mut killed = Server::start_with(&name, &settings, &[], still);
        // It reads nothing more: the server is killed while it generates.
        let client = enter_slowly(&killed);
        let deadline = Instant::now() + Duration::from_secs(120);
        // Only as far as the third, so that the kill follows at once.
        while saved_as_decorated(&killed.dir).take(3).count() < 3 {
            assert!(Instant::now() < deadline, "nothing is saved");
            sleep(Duration::from_millis(1));
        }
        killed.child.kill().unwrap();
        killed.child.wait().unwrap();
        drop(client);
        let before = saved_as_decorated(&killed.dir).count();
        if before < expected.len() {
            break (killed, before);
        }
        attempts += 1;
        assert!(attempts < 5, "killed too late {attempts} times: {before}");
    };

    let mut again = Server::spawn(common::blazerod(), killed.dir.clone());
    let (client, _) = play(&again);
    drop(client);
    again.stop();
    let found = decorated_on_disk(&again.dir);
    let mut positions: Vec<_> = found.keys().chain(expected.keys()).collect();
    positions.sort_by_key(|pos| (pos.x, pos.z));
    positions.dedup();
    // Water and lava flow while the server runs, as far as the time it was given lets
    // them: in the chunks which tick, those next to the player, and into the ones beside.
    positions.retain(|pos| (pos.x - center.x).abs().max((pos.z - center.z).abs()) > 2);
    let compared = positions.len();
    assert!(compared >= MIN_COMPARED, "{compared} chunks to compare");
    let differ: Vec<_> = positions
        .into_iter()
        .filter(|pos| found.get(pos).map(blocks) != expected.get(pos).map(blocks))
        .collect();
    assert!(
        differ.is_empty(),
        "{before} chunks at the kill, then {differ:?} of {compared}"
    );
}
