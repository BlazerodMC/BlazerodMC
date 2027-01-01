use std::fs;
use std::thread::sleep;
use std::time::{Duration, Instant};

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, ChunkStatus};
use blazerod_game::loaded_chunks::LoadedChunks;
use blazerod_nbt::{Compound, Tag, write_named};
use blazerod_world::flat::{FlatGenerator, FlatSettings};
use blazerod_world::light::{ChangedSections, ChunkLight, SectionLight};
use blazerod_world::region::{Compression, RegionStorage};
use blazerod_world::save::WorldDir;
use blazerod_world::saved_chunk::SavedChunk;

use super::*;
use crate::chunks::Loader;
use crate::test_dir;
use crate::world::flat_generator;

fn generator() -> FlatGenerator {
    let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
    flat_generator(&FlatSettings::default_with(plains))
}

fn at(x: i32, z: i32) -> ChunkPos {
    ChunkPos { x, z }
}

fn square(radius: i32) -> impl Iterator<Item = ChunkPos> {
    (-radius..=radius).flat_map(move |z| (-radius..=radius).map(move |x| at(x, z)))
}

/// The answers until `done` is satisfied with the latest of each chunk.
fn wait(
    light: &mut Light,
    latest: &mut HashMap<ChunkPos, (Loading, bool)>,
    done: impl Fn(&HashMap<ChunkPos, (Loading, bool)>) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !done(latest) {
        assert!(Instant::now() < deadline, "no answer");
        for (pos, loading, sendable, ..) in light.arrived() {
            latest.insert(pos, (loading, sendable));
        }
        sleep(Duration::from_millis(1));
    }
}

/// The level of each block of each section, however it is stored.
fn levels(light: &ChunkLight) -> Vec<Option<Vec<u8>>> {
    let layer = |section: &SectionLight| match section {
        SectionLight::Absent => None,
        SectionLight::Uniform(level) => Some(vec![level * 0x11; 2048]),
        SectionLight::Data(data) | SectionLight::Waiting(data) => Some(data.to_vec()),
    };
    light.sky.iter().chain(&light.block).map(layer).collect()
}

#[test]
fn wanted_chunks_come_lit_and_are_sendable_once_their_neighbors_are() {
    let dir = test_dir("light-flat");
    let world = WorldDir::open(&dir).unwrap();
    let source = Arc::new(Source::new(&world, generator()).unwrap());
    let mut light = Light::start(&source).unwrap();
    let wanted: Vec<_> = square(2).map(|pos| (pos, true)).collect();
    light.request(wanted, vec![at(0, 0)]);
    let mut latest = HashMap::new();
    wait(&mut light, &mut latest, |latest| {
        latest.len() == 25 && square(1).all(|pos| latest[&pos].1)
    });
    let flat = levels(&generator().light(true));
    for pos in square(2) {
        let (loading, sendable) = &latest[&pos];
        let chunk = loading.as_ref().unwrap();
        assert!(levels(&chunk.light) == flat, "{pos:?}");
        // The outer ring has neighbors which nothing wants.
        assert_eq!(*sendable, square(1).any(|inner| inner == pos), "{pos:?}");
    }
    // Released then wanted again: it comes again, though the thread had kept it.
    light.request(vec![(at(2, 2), false)], vec![at(0, 0)]);
    light.request(vec![(at(2, 2), true)], vec![at(0, 0)]);
    latest.remove(&at(2, 2));
    wait(&mut light, &mut latest, |latest| {
        latest.contains_key(&at(2, 2))
    });
    // Asked again without being released, as for an entry: answered again too.
    light.request(vec![(at(0, 0), true)], vec![at(0, 0)]);
    latest.remove(&at(0, 0));
    wait(&mut light, &mut latest, |latest| {
        latest.contains_key(&at(0, 0))
    });
    light.close();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_unreadable_chunk_is_reported_and_does_not_hold_its_neighbors() {
    let dir = test_dir("light-wall");
    let world = WorldDir::open(&dir).unwrap();
    // Of another version: left untouched.
    let region = world.dimension_dir("minecraft:overworld").unwrap();
    let mut regions = RegionStorage::new(region.join("region"), Compression::Deflate, false);
    let mut root = Compound::new();
    root.insert("DataVersion", Tag::Int(1));
    let mut nbt = Vec::new();
    write_named(&root, &mut nbt);
    regions.write(at(1, 0), &nbt).unwrap();
    regions.close().unwrap();
    let source = Arc::new(Source::new(&world, generator()).unwrap());
    let mut light = Light::start(&source).unwrap();
    let wanted = square(1).map(|pos| (pos, true)).collect();
    light.request(wanted, vec![at(0, 0)]);
    let mut latest = HashMap::new();
    wait(&mut light, &mut latest, |latest| {
        latest.len() == 9 && latest[&at(0, 0)].1
    });
    assert!(latest[&at(1, 0)].0.is_err());
    light.close();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[should_panic(expected = "The light thread stopped")]
fn a_stopped_light_thread_is_said_clearly() {
    let (commands, _) = mpsc::channel();
    let (_, answers) = mpsc::channel();
    let mut light = Light {
        commands,
        answers,
        wanted: HashMap::new(),
        requests: 0,
        centers: Vec::new(),
        thread: thread::spawn(|| {}),
        applied: Arc::default(),
        outdated: Vec::new(),
    };
    let _ = light.arrived();
}

/// The tick's [`LoadedChunks`] and a [`Worker`] driven by hand, in one thread: the orders which
/// threads give by chance are written here.
struct Driven {
    tick: LoadedChunks,
    light: Light,
    commands: mpsc::Receiver<Command>,
    worker: Worker,
    /// What the worker asks of the chunk workers.
    asked: mpsc::Receiver<crate::chunks::Command>,
    loaded: mpsc::Sender<(ChunkPos, u64, Loading)>,
    disk: HashMap<ChunkPos, Loading>,
}

impl Driven {
    fn new() -> Self {
        let (light, commands, answers) = Light::scripted();
        let (loader, asked, loaded) = Loader::scripted();
        let applied = light.applied.clone();
        Self {
            tick: LoadedChunks::default(),
            light,
            commands,
            worker: Worker::new(loader, answers, applied, true),
            asked,
            loaded,
            disk: HashMap::new(),
        }
    }

    /// What the tick released or wants, to the worker, which does not turn yet.
    fn tell(&mut self) {
        self.light.change(self.tick.take_written());
        self.light.keep(self.tick.take_unloaded());
        let changes = self.tick.take_requests();
        self.light.request(changes, vec![at(0, 0)]);
        self.apply();
    }

    fn apply(&mut self) {
        for command in self.commands.try_iter() {
            self.worker.apply(command);
        }
    }

    /// The reads asked of the chunk workers since the last call, with their numbers.
    fn reads(&self) -> Vec<(ChunkPos, u64)> {
        let changes = self.asked.try_iter().flat_map(|(changes, _)| changes);
        changes
            .filter_map(|(pos, request)| Some((pos, request?)))
            .collect()
    }

    fn read(&self, pos: ChunkPos) -> Loading {
        let generated = || {
            let chunk = generator().generate(pos);
            let light = ChunkLight::absent(chunk.sections().len());
            Ok(Arc::new(LoadedChunk::new(chunk, Arc::new(light))))
        };
        self.disk.get(&pos).cloned().unwrap_or_else(generated)
    }

    /// Until there is nothing left to read or light, then the tick takes the answers.
    fn settle(&mut self) {
        self.tell();
        loop {
            let lit = self.worker.turn();
            let reads = self.reads();
            if !lit && reads.is_empty() {
                break;
            }
            for (pos, request) in reads {
                let _ = self.loaded.send((pos, request, self.read(pos)));
            }
        }
        self.take();
    }

    /// What the worker answered, to the tick.
    fn take(&mut self) {
        let applied = self.light.applied();
        for (pos, loading, sendable, whole, changed) in self.light.arrived() {
            self.tick.lit(pos, loading, sendable, whole);
            if changed != ChangedSections::default() {
                self.tick.relit(pos, &changed);
            }
        }
        self.tick.applied(applied);
    }

    fn want(&mut self, radius: i32, wanted: bool) {
        for pos in square(radius) {
            self.tick.want(pos, wanted);
        }
    }

    fn assert_empty(&self) {
        let worker = &self.worker;
        assert!(worker.wanted.is_empty() && self.light.wanted.is_empty());
        assert!(worker.chunks.is_empty(), "{}", worker.chunks.len());
        assert!(worker.failed.is_empty() && worker.reading.is_empty() && worker.again.is_empty());
        assert!(square(4).all(|pos| worker.store.light(pos).is_none()));
    }
}

#[test]
fn releasing_every_chunk_empties_the_thread() {
    let mut driven = Driven::new();
    driven.disk.insert(at(1, 0), Err("unreadable".into()));
    driven.want(2, true);
    driven.settle();
    assert!(driven.tick.sendable(at(-1, -1)).is_some());
    driven.want(2, false);
    driven.settle();
    driven.assert_empty();
}

#[test]
fn a_changed_chunk_saved_and_released_comes_back_changed() {
    let mut driven = Driven::new();
    driven.want(1, true);
    driven.settle();
    let stone = Block::STONE.default_state();
    driven.tick.set_block(at(0, 0), (0, 100, 0), stone).unwrap();
    for chunk in driven.tick.take_changed(Instant::now()) {
        chunk.mark_saved();
    }
    // Its neighbors stay wanted: the thread keeps holding it.
    driven.tick.want(at(0, 0), false);
    driven.settle();
    driven.tick.want(at(0, 0), true);
    driven.settle();
    let back = driven.tick.get(at(0, 0)).unwrap();
    assert_eq!(back.chunk.block(0, 100, 0), stone);
}

#[test]
fn a_chunk_read_back_with_its_light_keeps_it() {
    // As vanilla, from `light` on: before, what the file holds is computed again.
    for (status, kept) in [
        (ChunkStatus::FULL, true),
        (ChunkStatus::LIGHT, true),
        (ChunkStatus::INITIALIZE_LIGHT, false),
    ] {
        read_back_with_light(status, kept);
    }
}

fn read_back_with_light(status: ChunkStatus, kept: bool) {
    let chunk = generator().generate(at(0, 0));
    let mut saved = generator().light(true);
    // Not what these blocks give: recomputing it would show. At 1, it does not spread.
    saved.block[1] = SectionLight::Data(Arc::new([0x11; 2048]));
    let mut stored = SavedChunk::new(chunk, saved.clone());
    stored.status = status;
    let mut driven = Driven::new();
    let loaded = LoadedChunk::stored(stored, Arc::new(saved.clone()));
    driven.disk.insert(at(0, 0), Ok(Arc::new(loaded)));
    driven.want(1, true);
    driven.settle();
    let back = driven.tick.get(at(0, 0)).unwrap();
    assert_eq!(levels(&back.light) == levels(&saved), kept, "{status:?}");
}

/// #392: asked again while a read is under way, which may date from before the chunk could be read.
#[test]
fn a_chunk_asked_again_during_its_read_is_read_again() {
    let mut driven = Driven::new();
    driven.tick.want(at(0, 0), true);
    driven.tell();
    driven.worker.turn();
    let first = driven.reads();
    let of = |reads: &[(ChunkPos, u64)]| reads.iter().find(|(pos, _)| *pos == at(0, 0)).copied();
    let (_, before) = of(&first).unwrap();
    driven.light.request(vec![(at(0, 0), true)], vec![at(0, 0)]);
    driven.apply();
    driven.worker.turn();
    let (_, after) = of(&driven.reads()).expect("read again");
    assert!(after > before);
    for (number, loading) in [
        (before, Err("too early".into())),
        (after, driven.read(at(0, 0))),
    ] {
        driven.loaded.send((at(0, 0), number, loading)).unwrap();
    }
    driven.worker.turn();
    let failed: Vec<_> = driven.light.arrived();
    assert!(failed.iter().all(|(_, loading, ..)| loading.is_ok()));
}

#[test]
fn a_release_before_the_next_turn_leaves_nothing() {
    // Asked again then released, its read under way.
    let mut driven = Driven::new();
    driven.tick.want(at(0, 0), true);
    driven.tell();
    driven.worker.turn();
    driven.light.request(vec![(at(0, 0), true)], vec![at(0, 0)]);
    driven.tick.want(at(0, 0), false);
    driven.tell();
    driven.reads();
    driven.worker.turn();
    assert!(driven.reads().iter().all(|(pos, _)| *pos != at(0, 0)));
    driven.assert_empty();
    // Failed, asked again then released.
    let mut driven = Driven::new();
    driven.disk.insert(at(0, 0), Err("unreadable".into()));
    driven.tick.want(at(0, 0), true);
    driven.settle();
    driven.light.request(vec![(at(0, 0), true)], vec![at(0, 0)]);
    driven.tick.want(at(0, 0), false);
    driven.tell();
    driven.worker.turn();
    driven.assert_empty();
}

/// The block light of `pos`, whose chunk the tick holds.
fn block_light(driven: &Driven, [x, y, z]: [i32; 3]) -> u8 {
    let chunk = driven.tick.get(at(x >> 4, z >> 4)).unwrap();
    let section = ((y - chunk.chunk.min_y()) >> 4) as usize + 1;
    let index = ((y & 15) << 8 | (z & 15) << 4 | (x & 15)) as usize;
    match &chunk.light.block[section] {
        SectionLight::Absent => 0,
        SectionLight::Uniform(level) => *level,
        SectionLight::Data(data) | SectionLight::Waiting(data) => {
            data[index / 2] >> (index % 2 * 4) & 15
        }
    }
}

/// The thread lights from the blocks as the tick wrote them, also once their chunk came back.
#[test]
fn a_block_written_by_the_tick_is_lit_and_stays_so() {
    let mut driven = Driven::new();
    driven.want(1, true);
    driven.settle();
    // On the flat ground, against the chunk to the west.
    let torch = Block::TORCH.default_state();
    driven.tick.set_block(at(0, 0), (0, -60, 5), torch).unwrap();
    driven.settle();
    assert_eq!(block_light(&driven, [0, -60, 5]), 14);
    assert_eq!(block_light(&driven, [-1, -60, 5]), 13);
    let relit = driven.tick.take_relit();
    assert!(relit.contains_key(&at(0, 0)) && relit.contains_key(&at(-1, 0)));
    for chunk in driven.tick.take_changed(Instant::now()) {
        chunk.mark_saved();
    }
    // Its neighbors stay wanted: the thread keeps holding it.
    for wanted in [false, true] {
        driven.tick.want(at(0, 0), wanted);
        driven.settle();
    }
    assert_eq!(block_light(&driven, [0, -60, 5]), 14);
    // Broken again, the light goes, on both sides.
    let air = Block::AIR.default_state();
    driven.tick.set_block(at(0, 0), (0, -60, 5), air).unwrap();
    driven.settle();
    assert_eq!(block_light(&driven, [-1, -60, 5]), 0);
}

/// A chunk the store lit, as read from a file which says so.
fn from_file(pos: ChunkPos) -> Loading {
    let light = generator().light(true);
    let saved = SavedChunk::new(generator().generate(pos), light.clone());
    Ok(Arc::new(LoadedChunk::stored(saved, Arc::new(light))))
}

/// The positions of the files to be written again without light.
fn outdated(driven: &mut Driven) -> Vec<ChunkPos> {
    let outdated = driven.light.take_outdated();
    let unlit = |chunk: &Arc<LoadedChunk>| !chunk.saved().unwrap().light_is_correct();
    assert!(outdated.iter().all(unlit));
    outdated.iter().map(|chunk| chunk.chunk.pos()).collect()
}

#[test]
fn a_file_whose_light_the_tick_does_not_hold_is_outdated_by_a_write() {
    let torch = Block::TORCH.default_state();
    // Held by the thread as a neighbor only.
    let mut driven = Driven::new();
    driven.disk.insert(at(2, 0), from_file(at(2, 0)));
    driven.want(1, true);
    driven.settle();
    driven
        .tick
        .set_block(at(1, 0), (15, -60, 5), torch)
        .unwrap();
    driven.settle();
    assert_eq!(outdated(&mut driven), [at(2, 0)]);
}

#[test]
fn light_next_to_an_unreadable_chunk_is_not_whole() {
    let mut driven = Driven::new();
    driven.disk.insert(at(2, 0), Err("unreadable".into()));
    driven.want(2, true);
    // What was last said of each chunk: whether it can be sent, and whether its light is whole.
    let mut said = HashMap::new();
    let mut settle = |driven: &mut Driven| {
        driven.tell();
        loop {
            let lit = driven.worker.turn();
            let reads = driven.reads();
            if !lit && reads.is_empty() {
                break;
            }
            for (pos, request) in reads {
                let _ = driven.loaded.send((pos, request, driven.read(pos)));
            }
        }
        for (pos, loading, sendable, whole, _) in driven.light.arrived() {
            driven.tick.lit(pos, loading, sendable, whole);
            said.insert(pos, (sendable, whole));
        }
        (said[&at(0, 0)], said[&at(1, 0)])
    };
    assert_eq!(settle(&mut driven), ((true, true), (true, false)));
    // The unreadable chunk comes back: its neighbor is lit again, and whole.
    driven.disk.remove(&at(2, 0));
    driven.tick.retry(at(2, 0));
    assert_eq!(settle(&mut driven), ((true, true), (true, true)));
}
