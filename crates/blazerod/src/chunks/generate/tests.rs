use std::fs;
use std::time::Duration;

use blazerod_data::{Block, ChunkStatus};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::region::Compression;
use blazerod_world::save::WorldDir;

use super::super::Saver;
use super::*;
use crate::test_dir;
use crate::world::{HEIGHT, MIN_Y};

const SEED: i64 = 1234;

fn compound(entries: impl IntoIterator<Item = (&'static str, Tag)>) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

fn noise() -> Arc<NoiseGenerator> {
    let text = |text: &str| Tag::String(text.into());
    let source = compound([
        ("type", text("minecraft:multi_noise")),
        ("preset", text("minecraft:overworld")),
    ]);
    let generator = compound([
        ("type", text("minecraft:noise")),
        ("settings", text("minecraft:overworld")),
        ("biome_source", Tag::Compound(source)),
    ]);
    let stem = compound([
        ("type", text("minecraft:overworld")),
        ("generator", Tag::Compound(generator)),
    ]);
    Arc::new(NoiseGenerator::new(&stem, SEED, MIN_Y, HEIGHT).unwrap())
}

/// A server's chunks, without the server: a source, its writer and its generation.
struct Server {
    source: Arc<Source>,
    saver: Saver,
}

impl Server {
    fn start(dir: &std::path::Path, workers: usize) -> Self {
        let noise = noise();
        let world = WorldDir::open(dir).unwrap();
        let source = Arc::new(Source::new(&world, noise.clone()).unwrap());
        fs::create_dir_all(&source.folder).unwrap();
        let saver = Saver::start(&source, Compression::Deflate, false).unwrap();
        let generation = Generation::start(noise, &source, Some(saver.handle()), workers);
        let _ = source.generation.set(generation.unwrap());
        Self { source, saver }
    }

    fn close(self) {
        self.source.stop_generation();
        self.saver.close();
    }

    /// Every block of these chunks, asked for as a client would.
    fn blocks(&self, positions: &[ChunkPos]) -> Vec<Vec<u16>> {
        let mut loader = super::super::Loader::start(&self.source).unwrap();
        let changes = positions.iter().map(|&pos| (pos, true)).collect();
        loader.request(changes, vec![ChunkPos { x: 0, z: 0 }]);
        let mut got = HashMap::new();
        while got.len() < positions.len() {
            for (pos, loading) in loader.arrived() {
                got.insert(pos, loading.unwrap());
            }
            thread::park_timeout(Duration::from_millis(10));
        }
        let blocks = |pos: &ChunkPos| {
            let chunk = &got[pos].chunk;
            let block = |i: i32| {
                let [x, z, y] = [i & 15, i >> 4 & 15, i >> 8];
                let y = y + MIN_Y;
                chunk.block(pos.x * 16 + x, y, pos.z * 16 + z).id()
            };
            (0..16 * 16 * i32::from(HEIGHT)).map(block).collect()
        };
        positions.iter().map(blocks).collect()
    }

    fn status(&self, pos: ChunkPos) -> Option<ChunkStatus> {
        let mut regions = self.source.regions();
        let nbt = regions.regions.read(pos).unwrap()?;
        Some(super::super::decode(&nbt, pos).unwrap().status)
    }
}

fn square(side: i32) -> Vec<ChunkPos> {
    (0..side * side)
        .map(|i| ChunkPos {
            x: i % side - 1,
            z: i / side - 1,
        })
        .collect()
}

#[test]
fn the_blocks_do_not_depend_on_the_number_of_workers() {
    let asked = square(3);
    let blocks = |workers| {
        let dir = test_dir(&format!("generate-workers-{workers}"));
        let server = Server::start(&dir, workers);
        let blocks = server.blocks(&asked);
        server.close();
        blocks
    };
    let alone = blocks(1);
    assert!(alone == blocks(7));
    let ore = |id| {
        let block = blazerod_data::BlockState::from_id(id).unwrap().block();
        block == Block::COAL_ORE || block == Block::DEEPSLATE_IRON_ORE
    };
    assert!(alone.iter().flatten().any(|&id| ore(id)));
}

/// A stop in the middle returns, and the next run ends with the blocks of one which was
/// never stopped.
#[test]
fn a_stop_in_the_middle_of_the_decorations_loses_nothing() {
    let asked = square(3);
    let whole = {
        let server = Server::start(&test_dir("generate-whole"), 3);
        let blocks = server.blocks(&asked);
        server.close();
        blocks
    };
    let dir = test_dir("generate-stopped");
    let server = Server::start(&dir, 3);
    let mut loader = super::super::Loader::start(&server.source).unwrap();
    let changes = asked.iter().map(|&pos| (pos, true)).collect();
    loader.request(changes, vec![ChunkPos { x: 0, z: 0 }]);
    // Until a first decoration is on disk.
    let decorated = |server: &Server| {
        let positions = square(5);
        let features = |&pos: &ChunkPos| server.status(pos) == Some(ChunkStatus::FEATURES);
        positions.iter().filter(|pos| features(pos)).count()
    };
    while decorated(&server) == 0 {
        thread::sleep(Duration::from_millis(1));
    }
    loader.close();
    server.close();
    let server = Server::start(&dir, 3);
    let done = decorated(&server);
    assert!((1..25).contains(&done), "{done}");
    assert!(server.blocks(&asked) == whole);
    server.close();
}

/// What this server saved before it ran features has no generation heightmap: it is
/// given as it is, and not written again.
#[test]
fn a_chunk_saved_before_the_features_stays_as_it_is() {
    let dir = test_dir("generate-old");
    let pos = ChunkPos { x: 0, z: 0 };
    let server = Server::start(&dir, 3);
    let held = noise().held(pos);
    let mut root = held.saved.write(&super::super::DIMENSION);
    root.insert("Heightmaps", Tag::Compound(Compound::new()));
    let mut nbt = Vec::new();
    blazerod_nbt::write_named(&root, &mut nbt);
    let mut regions = blazerod_world::region::RegionStorage::new(
        &server.source.folder,
        Compression::Deflate,
        false,
    );
    regions.write(pos, &nbt).unwrap();
    regions.close().unwrap();
    let got = server.blocks(&[pos]);
    let chunk = held.saved.chunk();
    let expected: Vec<u16> = (0..16 * 16 * i32::from(HEIGHT))
        .map(|i| {
            let [x, z, y] = [i & 15, i >> 4 & 15, i >> 8];
            chunk.block(x, y + MIN_Y, z).id()
        })
        .collect();
    assert!(got == [expected]);
    server.close();
    let server = Server::start(&dir, 1);
    assert_eq!(server.status(pos), Some(ChunkStatus::TERRAIN));
    server.close();
}

#[test]
fn a_chunk_whose_making_panics_leaves_no_request_and_no_stop_waiting() {
    let dir = test_dir("generation-panic");
    let server = Server::start(&dir, 2);
    let pos = ChunkPos { x: 3, z: 3 };
    server.source.panics.lock().unwrap().insert(pos);
    let (told, answer) = mpsc::channel();
    let source = server.source.clone();
    let asking = thread::spawn(move || {
        let generation = source.generation.get().unwrap();
        let _ = told.send(generation.ask(pos).is_some());
        source.stop_generation();
    });
    assert_eq!(answer.recv_timeout(Duration::from_secs(120)), Ok(true));
    asking.join().unwrap();
    server.close();
}

/// The chunk of a player who joins does not wait for what another player explores.
#[test]
fn a_chunk_waited_for_goes_ahead_of_what_is_explored() {
    let dir = test_dir("generation-hurry");
    let server = Server::start(&dir, 1);
    let generation = server.source.generation.get().unwrap();
    let (arrived, explored) = mpsc::channel();
    generation.serve(arrived, thread::current());
    let flight = (100..140).map(|x| (ChunkPos { x, z: 0 }, Some(1)));
    assert!(generation.commands()((flight.collect(), None)));
    assert!(generation.ask(ChunkPos { x: 0, z: 0 }).is_some());
    let before = explored.try_iter().count();
    assert!(before < 20, "{before} of 40 explored chunks came first");
    server.close();
}
