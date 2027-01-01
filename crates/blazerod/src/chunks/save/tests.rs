use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::UNIX_EPOCH;

use crate::chunks::READ;
use blazerod_data::Block;
use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_game::generation::NoiseGenerator;
use blazerod_nbt::{Compound, read_named};
use blazerod_text::json::Json;
use blazerod_world::chunk::Chunk;
use blazerod_world::flat::FlatSettings;
use blazerod_world::light::ChunkLight;
use blazerod_world::region::RegionStorage;
use blazerod_world::region::faults::{self, Step};
use blazerod_world::region::journal;
use blazerod_world::save::WorldDir;
use blazerod_world::saved_chunk::SavedChunk;
use blazerod_world::section::Section;

use super::together::{self, lock};
use super::*;
use crate::scratch::Scratch;
use crate::test_dir;
use crate::world::{HEIGHT, MIN_Y, flat_generator};

const POS: ChunkPos = ChunkPos { x: 1, z: 2 };
const OTHER: ChunkPos = ChunkPos { x: 3, z: 2 };

struct Flat {
    source: Arc<Source>,
    region: PathBuf,
    /// The folder, when it is this one which made it.
    _dir: Option<Scratch>,
}

impl Flat {
    fn new(name: &str) -> Self {
        let dir = test_dir(name);
        let mut flat = Self::at(&dir);
        flat._dir = Some(dir);
        flat
    }

    /// The world of `dir`, made if it is not there.
    fn at(dir: impl AsRef<Path>) -> Self {
        let dir = dir.as_ref();
        let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
        let generator = flat_generator(&FlatSettings::default_with(plains));
        let world = WorldDir::open(dir).unwrap();
        let source = Arc::new(Source::new(&world, generator).unwrap());
        fs::create_dir_all(&source.folder).unwrap();
        let region = source.folder.join("r.0.0.mca");
        Self {
            source,
            region,
            _dir: None,
        }
    }

    fn saver(&self) -> Saver {
        self.timed(Duration::from_millis(20), Duration::from_millis(10))
    }

    fn timed(&self, retry: Duration, last_wait: Duration) -> Saver {
        Saver::timed(&self.source, Compression::Deflate, false, retry, last_wait).unwrap()
    }

    fn copies(&self) -> Vec<Vec<u8>> {
        fs::read_dir(&self.source.folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.to_string_lossy().contains(".corrupted_"))
            .map(|path| fs::read(path).unwrap())
            .collect()
    }

    fn load(&self, pos: ChunkPos) -> Arc<LoadedChunk> {
        self.source.load(&mut self.source.regions(), pos).unwrap()
    }

    /// The chunk in `pos`, with a block of `block` at its bottom.
    fn changed(&self, pos: ChunkPos, block: Block) -> Arc<LoadedChunk> {
        let mut chunk = self.load(pos);
        let loaded = Arc::make_mut(&mut chunk);
        assert!(
            loaded
                .set_block(0, MIN_Y, 0, block.default_state())
                .is_some()
        );
        chunk
    }

    /// [`Self::changed`] of a copy of `from`, where there is one.
    fn changed_from(
        &self,
        from: Option<&Arc<LoadedChunk>>,
        pos: ChunkPos,
        block: Block,
    ) -> Arc<LoadedChunk> {
        let Some(from) = from else {
            return self.changed(pos, block);
        };
        let mut chunk = from.clone();
        let state = block.default_state();
        assert!(
            Arc::make_mut(&mut chunk)
                .set_block(0, MIN_Y, 0, state)
                .is_some()
        );
        chunk
    }

    fn store(&self, pos: ChunkPos, root: &Compound) {
        let mut nbt = Vec::new();
        write_named(root, &mut nbt);
        let mut regions = RegionStorage::new(&self.source.folder, Compression::Deflate, false);
        regions.write(pos, &nbt).unwrap();
        regions.close().unwrap();
    }

    fn stored(&self, pos: ChunkPos) -> Option<Compound> {
        let mut regions = RegionStorage::read_only(&self.source.folder);
        let nbt = regions.read(pos).unwrap()?;
        Some(read_named(&nbt, u64::MAX).unwrap().0)
    }

    /// A chunk as this server writes it, without any change.
    fn root(&self, pos: ChunkPos) -> Compound {
        let chunk = self.changed(pos, Block::STONE);
        chunk.saved().unwrap().write(&DIMENSION)
    }

    fn waiting(&self) -> usize {
        self.source.unsaved().len()
    }

    fn wait_until_saved(&self) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.waiting() > 0 {
            assert!(Instant::now() < deadline, "not saved");
            thread::yield_now();
        }
    }
}

/// What vanilla saves before it places a block: a chunk which is generated here.
fn unbuilt(root: &mut Compound) {
    root.insert("status", Tag::String("minecraft:structure_starts".into()));
    root.insert("sections", Tag::List(Vec::new()));
}

fn block(chunk: &LoadedChunk) -> Block {
    chunk.chunk.block(0, MIN_Y, 0).block()
}

#[test]
fn only_changed_chunks_are_written_and_their_unknown_fields_survive() {
    let flat = Flat::new("save-changed");
    let mut root = flat.root(POS);
    root.insert("InhabitedTime", Tag::Long(77));
    root.insert("mod:data", Tag::Int(5));
    flat.store(POS, &root);
    let untouched = fs::read(&flat.region).unwrap();
    let saver = flat.saver();
    saver.save(vec![flat.load(POS), flat.load(OTHER)], 10);
    flat.wait_until_saved();
    assert_eq!(fs::read(&flat.region).unwrap(), untouched);

    saver.save(vec![flat.changed(POS, Block::GLASS)], 1234);
    saver.close();
    let written = flat.stored(POS).unwrap();
    assert_eq!(written.get("mod:data"), Some(&Tag::Int(5)));
    assert_eq!(written.get("InhabitedTime"), Some(&Tag::Long(77)));
    assert_eq!(written.get("LastUpdate"), Some(&Tag::Long(1234)));
    assert_eq!(block(&flat.load(POS)), Block::GLASS);
    assert!(!flat.load(POS).is_unsaved());
    assert!(flat.stored(OTHER).is_none());
}

/// A changed chunk of noise terrain is written at `terrain`, which vanilla goes on from,
/// and comes back with the player's blocks: none is generated again.
#[test]
fn a_changed_noise_chunk_is_saved_at_terrain_and_never_generated_again() {
    let dir = test_dir("save-noise");
    let world = WorldDir::open(&*dir).unwrap();
    let dimensions = crate::generator::dimensions("minecraft:normal", &Json::Null).unwrap();
    let Some(Tag::Compound(overworld)) = dimensions.get("minecraft:overworld") else {
        panic!("no overworld");
    };
    let noise = Arc::new(NoiseGenerator::new(overworld, 1, MIN_Y, HEIGHT).unwrap());
    let source = Arc::new(Source::new(&world, noise.clone()).unwrap());
    fs::create_dir_all(&source.folder).unwrap();
    let load = |source: &Source, pos| source.load(&mut source.regions(), pos).unwrap();
    let saver = Saver::timed(
        &source,
        Compression::Deflate,
        false,
        Duration::from_millis(20),
        Duration::from_millis(10),
    )
    .unwrap();

    let mut chunk = load(&source, POS);
    let changed = Arc::make_mut(&mut chunk);
    // As a chunk stored before there were carvers: no hole in its lower half.
    let stone = Block::STONE.default_state();
    let mut filled = 0;
    for y in MIN_Y + 1..0 {
        for (x, z) in (0..16).flat_map(|x| (0..16).map(move |z| (x, z))) {
            if changed.chunk.block(x, y, z).block() == Block::AIR {
                assert!(changed.set_block(x, y, z, stone).is_some());
                filled += 1;
            }
        }
    }
    assert!(filled > 0, "nothing was carved there");
    let gold = Block::GOLD_BLOCK.default_state();
    // One block built high up, one dug at the bottom.
    assert!(changed.set_block(3, 300, 4, gold).is_some());
    assert!(
        changed
            .set_block(0, MIN_Y, 0, Block::AIR.default_state())
            .is_some()
    );
    saver.save(vec![chunk.clone(), load(&source, OTHER)], 10);
    saver.close();

    let stored = |pos| {
        let mut regions = RegionStorage::read_only(&source.folder);
        let nbt = regions.read(pos).unwrap()?;
        Some(read_named(&nbt, u64::MAX).unwrap().0)
    };
    assert!(stored(OTHER).is_none(), "unchanged: generated again");
    let root = stored(POS).unwrap();
    let status = Tag::String("minecraft:terrain".into());
    assert_eq!(root.get("status"), Some(&status));
    assert_eq!(root.get("isLightOn"), None);
    let Some(Tag::List(sections)) = root.get("sections") else {
        panic!("no sections");
    };
    let noise_biomes =
        |tag: &&Tag| matches!(tag, Tag::Compound(s) if s.get("noise_biomes").is_some());
    assert_eq!(sections.iter().filter(noise_biomes).count(), 24);
    let Some(Tag::Compound(heightmaps)) = root.get("Heightmaps") else {
        panic!("no heightmaps");
    };
    assert!(heightmaps.get("MOTION_BLOCKING").is_some());
    assert!(heightmaps.get("WORLD_SURFACE_WG").is_none());

    let again = Source::new(&world, noise).unwrap();
    let back = load(&again, POS);
    assert_eq!(back.chunk.sections().len(), chunk.chunk.sections().len());
    for y in MIN_Y..MIN_Y + i32::from(HEIGHT) {
        for (x, z) in (0..16).flat_map(|x| (0..16).map(move |z| (x, z))) {
            assert_eq!(back.chunk.block(x, y, z), chunk.chunk.block(x, y, z));
        }
    }
    assert_eq!(back.chunk.block(3, 300, 4), gold);
    let _ = fs::remove_dir_all(dir);
}

/// Vanilla's upgrade of an older world leaves whole chunks at `empty` or `noise_biomes`, the
/// status they had in `retrogen` (`MoveNoiseBiomesFix`): neither generator writes over
/// them, nor over any chunk which holds a block.
#[test]
fn a_chunk_with_blocks_below_terrain_is_never_generated_over() {
    let gold = Block::GOLD_BLOCK.default_state();
    let glass = Block::GLASS.default_state();
    let air = Block::AIR.default_state();
    let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
    let dimensions = crate::generator::dimensions("minecraft:normal", &Json::Null).unwrap();
    let Some(Tag::Compound(overworld)) = dimensions.get("minecraft:overworld") else {
        panic!("no overworld");
    };
    let noise = Arc::new(NoiseGenerator::new(overworld, 1, MIN_Y, HEIGHT).unwrap());
    let sources = |world: &WorldDir| {
        let flat = flat_generator(&FlatSettings::default_with(plains));
        [
            Source::new(world, flat).unwrap(),
            Source::new(world, noise.clone()).unwrap(),
        ]
        .map(Arc::new)
    };
    // The status, whether `retrogen` says `full`, and whether there is a block.
    let shapes = [
        ("minecraft:noise_biomes", true, true),
        ("minecraft:empty", true, true),
        ("minecraft:biomes", false, true),
        ("minecraft:empty", true, false),
    ];
    for (i, (status, retrogen, built)) in shapes.into_iter().enumerate() {
        for generator in 0..2 {
            let dir = test_dir(&format!("save-retrogen-{i}-{generator}"));
            let world = WorldDir::open(&*dir).unwrap();
            let source = sources(&world)[generator].clone();
            fs::create_dir_all(&source.folder).unwrap();
            let empty = Chunk::new(
                POS,
                MIN_Y,
                (0..HEIGHT / 16)
                    .map(|_| {
                        Arc::new(Section::new(
                            plains,
                            WORLDGEN_BIOME.registry.entries.len() as u16,
                        ))
                    })
                    .collect(),
            );
            let mut stored = empty;
            if built {
                stored.set_block(3, 100, 4, gold);
            }
            let light = ChunkLight::absent(stored.sections().len());
            let mut root = SavedChunk::new(stored, light).write(&DIMENSION);
            root.insert("status", Tag::String(status.into()));
            if retrogen {
                let mut target = Compound::new();
                target.insert("target_status", Tag::String("minecraft:full".into()));
                root.insert("retrogen", Tag::Compound(target));
            }
            let mut nbt = Vec::new();
            write_named(&root, &mut nbt);
            let mut regions = RegionStorage::new(&source.folder, Compression::Deflate, false);
            regions.write(POS, &nbt).unwrap();
            regions.close().unwrap();

            let load = |source: &Source| source.load(&mut source.regions(), POS).unwrap();
            let expected = if built { gold } else { air };
            let mut chunk = load(&source);
            assert_eq!(chunk.chunk.block(3, 100, 4), expected, "{status}");
            assert_eq!(chunk.chunk.block(0, MIN_Y, 0), air, "{status}");
            assert!(
                Arc::make_mut(&mut chunk)
                    .set_block(3, 101, 4, glass)
                    .is_some()
            );
            let saver = Saver::timed(
                &source,
                Compression::Deflate,
                false,
                Duration::from_millis(20),
                Duration::from_millis(10),
            )
            .unwrap();
            saver.save(vec![chunk], 10);
            saver.close();

            let again = sources(&world)[generator].clone();
            let back = load(&again);
            assert_eq!(back.chunk.block(3, 100, 4), expected, "{status}");
            assert_eq!(back.chunk.block(3, 101, 4), glass, "{status}");
            assert_eq!(back.chunk.block(0, MIN_Y, 0), air, "{status}");
            let mut regions = RegionStorage::read_only(&source.folder);
            let nbt = regions.read(POS).unwrap().unwrap();
            let written = read_named(&nbt, u64::MAX).unwrap().0;
            assert_eq!(written.get("status"), Some(&Tag::String(status.into())));
            assert_eq!(written.get("retrogen"), root.get("retrogen"), "{status}");
            let _ = fs::remove_dir_all(dir);
        }
    }
}

/// Unknown blocks show as air: the chunk holds terrain all the same, whatever its status.
#[test]
fn a_chunk_whose_only_blocks_are_unknown_is_never_generated_over() {
    let flat = Flat::new("save-unknown-only");
    let mut root = flat.root(POS);
    root.insert("status", Tag::String("minecraft:biomes".into()));
    let [ore, rock] = ["mod:ore", "mod:rock"].map(|name| compound([("id", string(name))]));
    let states = cycling(&[ore, rock], 4);
    let mut only = section(&root, -4);
    only.insert("block_states", states.clone());
    root.insert("sections", Tag::List(vec![Tag::Compound(only)]));
    flat.store(POS, &root);
    // The flat terrain would have bedrock there.
    assert_eq!(block(&flat.load(POS)), Block::AIR);
    let written = rewritten(&flat, &root, &[(0, MIN_Y, 0, Block::GLASS)]);
    let after = entries(section(&written, -4).get("block_states").unwrap());
    assert_eq!(after[1..], entries(&states)[1..]);
}

/// The writer is held back: the chunk asked again is the one in memory, and a reader which
/// had the file open sees the new version once it is written.
#[test]
fn a_chunk_asked_while_being_written_is_never_read_old() {
    let flat = Flat::new("save-reload");
    flat.store(POS, &flat.root(POS));
    let mut reader = flat.source.regions();
    let old = flat.source.load(&mut reader, POS).unwrap();
    assert_eq!(block(&old), Block::STONE);
    let changed = flat.changed(POS, Block::GLASS);

    let saver = flat.saver();
    let held = flat.source.written.read().unwrap();
    saver.save(vec![changed.clone()], 0);
    let again = flat.source.load(&mut reader, POS).unwrap();
    assert!(Arc::ptr_eq(&again, &changed));
    drop(held);
    flat.wait_until_saved();
    assert!(!changed.is_unsaved());
    let read = flat.source.load(&mut reader, POS).unwrap();
    assert!(!Arc::ptr_eq(&read, &changed));
    assert_eq!(block(&read), Block::GLASS);
    saver.close();
}

/// A folder in place of the region file, as a file which cannot be opened.
#[test]
fn a_failed_write_keeps_the_chunk_until_it_succeeds() {
    let flat = Flat::new("save-retry");
    let changed = flat.changed(POS, Block::GLASS);
    fs::create_dir(&flat.region).unwrap();
    let saver = flat.saver();
    saver.save(vec![changed.clone()], 0);
    thread::sleep(Duration::from_millis(60));
    assert_eq!(flat.waiting(), 1);
    assert!(changed.is_unsaved());
    assert!(Arc::ptr_eq(&flat.source.unsaved()[&POS].0, &changed));
    fs::remove_dir(&flat.region).unwrap();
    flat.wait_until_saved();
    saver.close();
    assert_eq!(block(&flat.load(POS)), Block::GLASS);
}

#[test]
fn a_stop_returns_when_the_disk_stays_broken_and_keeps_what_it_could_not_write() {
    let flat = Flat::new("save-broken");
    let changed = flat.changed(POS, Block::GLASS);
    fs::create_dir(&flat.region).unwrap();
    let saver = flat.saver();
    flat.source.disk.left.store(0, Ordering::Relaxed);
    let server = test_dir("save-broken-server");
    flat.source.disk.report_in(&server);
    saver.save(vec![changed.clone()], 0);
    saver.close();
    assert!(changed.is_unsaved());
    assert_eq!(flat.waiting(), 1);
    // `reportChunkSaveFailure`: once for the chunk, whose other tries are ours.
    assert_eq!(flat.source.disk.take_warnings(), 1);
    let [report] = <[_; 1]>::try_from(crate::disk::reports(&server)).unwrap();
    assert!(report.contains("Chunk save failure"), "{report}");
    assert!(report.contains("Storage: chunk"), "{report}");
}

#[test]
fn a_stop_writes_everything_first() {
    let flat = Flat::new("save-stop");
    let saver = flat.saver();
    let chunks = (0..40).map(|x| flat.changed(ChunkPos { x, z: 0 }, Block::GLASS));
    saver.save(chunks.collect(), 0);
    saver.close();
    assert_eq!(flat.waiting(), 0);
    for x in 0..40 {
        assert_eq!(block(&flat.load(ChunkPos { x, z: 0 })), Block::GLASS);
    }
}

#[test]
fn an_unfinished_chunk_keeps_what_its_file_held() {
    let flat = Flat::new("save-unfinished");
    let mut root = flat.root(POS);
    unbuilt(&mut root);
    root.insert("mod:data", Tag::Int(5));
    // What describes the blocks of the file, which are replaced.
    let mut chest = Compound::new();
    chest.insert("id", Tag::String("minecraft:chest".into()));
    let listed = Tag::List(vec![Tag::Compound(chest)]);
    for key in ["block_entities", "entities", "block_ticks", "fluid_ticks"] {
        root.insert(key, listed.clone());
    }
    root.insert("below_zero", Tag::Int(1));
    root.insert("retrogen", Tag::Compound(Compound::new()));
    // Unknown biomes go with the terrain; a section below the world stays.
    let mut unknown = Compound::new();
    unknown.insert("Y", Tag::Byte(-4));
    unknown.insert("biomes", cycling(&[string("mod:marsh")], 1));
    put_section(&mut root, Tag::Compound(unknown));
    let below = compound([("Y", Tag::Byte(-9)), ("mod:section", Tag::Int(1))]);
    put_section(&mut root, below.clone());
    flat.store(POS, &root);
    let original = fs::read(&flat.region).unwrap();
    assert!(!flat.load(POS).is_unsaved());
    assert!(flat.copies().is_empty());
    let saver = flat.saver();
    saver.save(vec![flat.changed(POS, Block::GLASS)], 0);
    saver.close();
    let written = flat.stored(POS).unwrap();
    assert_eq!(written.get("mod:data"), Some(&Tag::Int(5)));
    assert_eq!(
        written.get("status"),
        Some(&Tag::String("minecraft:full".into()))
    );
    let empty = Tag::List(Vec::new());
    for key in ["block_entities", "block_ticks", "fluid_ticks"] {
        assert_eq!(written.get(key), Some(&empty), "{key}");
    }
    assert_eq!(written.get("entities"), None);
    assert_eq!(written.get("retrogen"), None);
    assert_eq!(written.get("below_zero"), Some(&Tag::Int(1)));
    let replaced = section(&written, -4);
    assert_eq!(
        replaced.get("biomes"),
        Some(&compound([(
            "palette",
            Tag::List(vec![string("minecraft:plains")])
        )]))
    );
    assert_eq!(Tag::Compound(section(&written, -9)), below);
    assert_eq!(flat.copies(), [original]);
}

/// The header is rewritten without the entry which could not be read: a copy comes first,
/// and a chunk of another version is left as it is.
#[test]
fn a_damaged_file_is_copied_before_it_is_written() {
    let flat = Flat::new("save-damaged");
    let mut unsupported = flat.root(OTHER);
    unsupported.insert("DataVersion", Tag::Int(1));
    flat.store(OTHER, &unsupported);
    assert!(flat.source.load(&mut flat.source.regions(), OTHER).is_err());
    let changed = flat.changed(POS, Block::GLASS);
    let mut bytes = fs::read(&flat.region).unwrap();
    // An entry pointing into the header.
    bytes[..4].copy_from_slice(&[0, 0, 1, 1]);
    fs::write(&flat.region, &bytes).unwrap();
    let saver = flat.saver();
    saver.save(vec![changed], 0);
    saver.close();
    assert_eq!(flat.copies(), [bytes]);
    assert_eq!(flat.stored(OTHER), Some(unsupported));
}

/// The newer version enters the table while the older one is being written: it stays there.
#[test]
fn a_version_which_arrives_during_a_write_is_written_too() {
    let flat = Flat::new("save-newer");
    let old = flat.changed(POS, Block::GLASS);
    let new = flat.changed(POS, Block::STONE);
    let saver = flat.saver();
    let held = flat.source.written.read().unwrap();
    saver.save(vec![old.clone()], 0);
    // The table and this test hold it, then the writer once it has taken it.
    let deadline = Instant::now() + Duration::from_secs(30);
    while Arc::strong_count(&old) < 3 {
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    saver.save(vec![new], 0);
    drop(held);
    saver.close();
    assert_eq!(block(&flat.load(POS)), Block::STONE);
}

/// The job which ends a batch of writes is not one of them: it is done at its turn.
#[test]
fn a_flush_asked_behind_waiting_writes_is_answered() {
    let flat = Flat::new("save-batch-end");
    let first = flat.changed(POS, Block::GLASS);
    let second = flat.changed(OTHER, Block::GLASS);
    let saver = flat.saver();
    let held = flat.source.written.read().unwrap();
    saver.save(vec![first.clone()], 0);
    // The writer has its batch and waits for the lock.
    let deadline = Instant::now() + Duration::from_secs(30);
    while Arc::strong_count(&first) < 3 {
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    saver.save(vec![second], 0);
    let asked = saver.ask_flush();
    drop(held);
    assert_eq!(asked.recv_timeout(Duration::from_secs(30)), Ok(true));
    saver.close();
}

/// Several versions waiting for the writer make one write.
#[test]
fn the_writes_of_a_chunk_are_merged() {
    let flat = Flat::new("save-merged");
    let other = flat.changed(OTHER, Block::GLASS);
    let first = flat.changed(POS, Block::GLASS);
    let last = flat.changed(POS, Block::STONE);
    let saver = flat.saver();
    let held = flat.source.written.read().unwrap();
    // The writer stops at the first one.
    for chunk in [other, first, last] {
        saver.save(vec![chunk], 0);
    }
    drop(held);
    flat.wait_until_saved();
    saver.close();
    // Two writes, or one batch of both.
    assert!(*flat.source.written.read().unwrap() <= 2);
    assert_eq!(block(&flat.load(POS)), Block::STONE);
}

/// The disk comes back while the server stops, before the next periodic try.
#[test]
fn a_stop_tries_again_what_failed() {
    let flat = Flat::new("save-last-tries");
    let broken = flat.changed(POS, Block::GLASS);
    // In another region file, written after it.
    let next = flat.changed(ChunkPos { x: 40, z: 2 }, Block::GLASS);
    fs::create_dir(&flat.region).unwrap();
    let saver = flat.timed(Duration::from_secs(3600), Duration::from_millis(500));
    saver.save(vec![broken, next], 0);
    let deadline = Instant::now() + Duration::from_secs(30);
    while flat.waiting() > 1 {
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    let region = flat.region.clone();
    let repair = thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        fs::remove_dir(region).unwrap();
    });
    saver.close();
    repair.join().unwrap();
    assert_eq!(flat.waiting(), 0);
    assert_eq!(block(&flat.load(POS)), Block::GLASS);
}

/// What is generated in place of a corrupt chunk is written over it: the files are copied
/// once, however often the region changes and the chunk comes back.
#[test]
fn a_corrupt_chunk_is_copied_once() {
    let flat = Flat::new("save-corrupt-once");
    let mut regions = RegionStorage::new(&flat.source.folder, Compression::Deflate, false);
    regions.write(POS, b"\x0a\x00\x00\x07").unwrap();
    regions.close().unwrap();
    let saver = flat.saver();
    for cycle in 0..5 {
        let chunk = flat.load(POS);
        assert_eq!(chunk.is_unsaved(), cycle == 0);
        saver.save(vec![chunk], 0);
        let block = if cycle % 2 == 0 {
            Block::GLASS
        } else {
            Block::STONE
        };
        saver.save(vec![flat.changed(OTHER, block)], 0);
        flat.wait_until_saved();
    }
    saver.close();
    assert_eq!(flat.copies().len(), 1);
}

fn string(value: &str) -> Tag {
    Tag::String(value.into())
}

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Tag {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    Tag::Compound(compound)
}

/// A paletted container whose position `i` holds `palette[i % palette.len()]`, with the
/// narrowest width of `min_bits` or more, as vanilla packs it.
fn cycling(palette: &[Tag], min_bits: u32) -> Tag {
    let bits = palette
        .len()
        .next_power_of_two()
        .trailing_zeros()
        .max(min_bits) as usize;
    let per_word = 64 / bits;
    let mut words = vec![0u64; 4096usize.div_ceil(per_word)];
    for i in 0..4096 {
        words[i / per_word] |= ((i % palette.len()) as u64) << (i % per_word * bits);
    }
    let words = words.into_iter().map(u64::cast_signed).collect();
    compound([
        ("palette", Tag::List(palette.to_vec())),
        ("data", Tag::LongArray(words)),
    ])
}

/// The entry of each position of a container, whatever its width.
fn entries(container: &Tag) -> Vec<Tag> {
    let Tag::Compound(container) = container else {
        panic!("not a container");
    };
    let Some(Tag::List(palette)) = container.get("palette") else {
        panic!("no palette");
    };
    let Some(Tag::LongArray(words)) = container.get("data") else {
        return vec![palette[0].clone(); 4096];
    };
    let per_word = 4096usize.div_ceil(words.len());
    let bits = 64 / per_word;
    let entry = |i: usize| {
        let word = words[i / per_word].cast_unsigned();
        palette[(word >> (i % per_word * bits)) as usize & ((1 << bits) - 1)].clone()
    };
    (0..4096).map(entry).collect()
}

fn sections(root: &Compound) -> Vec<Compound> {
    let Some(Tag::List(sections)) = root.get("sections") else {
        panic!("no sections");
    };
    let compounds = sections.iter().map(|tag| match tag {
        Tag::Compound(section) => section.clone(),
        _ => panic!("not a section"),
    });
    compounds.collect()
}

/// The section of `root` at height `y`, in sections.
fn section(root: &Compound, y: i8) -> Compound {
    let found = sections(root)
        .into_iter()
        .find(|s| s.get("Y") == Some(&Tag::Byte(y)));
    found.unwrap_or_else(|| panic!("no section {y}"))
}

/// Puts `section` in the place of the one of its height, or adds it.
fn put_section(root: &mut Compound, section: Tag) {
    let Tag::Compound(new) = &section else {
        panic!("not a section");
    };
    let mut all: Vec<Tag> = sections(root)
        .into_iter()
        .filter(|s| s.get("Y") != new.get("Y"))
        .map(Tag::Compound)
        .collect();
    all.push(section);
    root.insert("sections", Tag::List(all));
}

/// Stores `root`, changes the blocks at `changes`, writes, and gives back what the file holds.
fn rewritten(flat: &Flat, root: &Compound, changes: &[(i32, i32, i32, Block)]) -> Compound {
    flat.store(POS, root);
    let mut chunk = flat.load(POS);
    for &(x, y, z, block) in changes {
        let loaded = Arc::make_mut(&mut chunk);
        assert!(loaded.set_block(x, y, z, block.default_state()).is_some());
    }
    let saver = flat.saver();
    saver.save(vec![chunk], 0);
    saver.close();
    flat.stored(POS).unwrap()
}

#[test]
fn sections_outside_the_world_and_unknown_section_keys_are_written_back() {
    let flat = Flat::new("save-outside");
    let mut root = flat.root(POS);
    let states = cycling(&[string("minecraft:stone"), string("minecraft:dirt")], 4);
    let light = Tag::ByteArray(vec![7; 2048]);
    // Far below and above the world, and in the two sections which only hold light.
    let outside: Vec<Tag> = [-10, -5, 20, 30]
        .into_iter()
        .map(|y| {
            compound([
                ("Y", Tag::Byte(y)),
                ("block_states", states.clone()),
                (
                    "biomes",
                    compound([("palette", Tag::List(vec![string("mod:sky")]))]),
                ),
                ("BlockLight", light.clone()),
                ("mod:section", Tag::Int(i32::from(y))),
            ])
        })
        .collect();
    for section in &outside {
        put_section(&mut root, section.clone());
    }
    let mut inside = section(&root, 3);
    inside.insert("mod:inside", Tag::Int(3));
    put_section(&mut root, Tag::Compound(inside));
    let written = rewritten(&flat, &root, &[(0, MIN_Y, 0, Block::GLASS)]);
    for tag in outside {
        let Tag::Compound(expected) = &tag else {
            unreachable!()
        };
        let Some(&Tag::Byte(y)) = expected.get("Y") else {
            unreachable!()
        };
        let mut expected = expected.clone();
        // The light of the sections next to the world is dropped with the rest of it.
        if y == -5 || y == 20 {
            expected = without_key(&expected, "BlockLight");
        }
        assert_eq!(section(&written, y), expected, "{y}");
    }
    assert_eq!(section(&written, 3).get("mod:inside"), Some(&Tag::Int(3)));
}

fn without_key(compound: &Compound, removed: &str) -> Compound {
    let mut kept = Compound::new();
    for (key, value) in compound.iter() {
        if *key != *removed {
            kept.insert(key.clone(), value.clone());
        }
    }
    kept
}

#[test]
fn unknown_biomes_are_written_back_as_they_were() {
    let flat = Flat::new("save-biomes");
    let mut root = flat.root(POS);
    let names = ["mod:marsh", "minecraft:desert", "mod:sky"];
    let biomes = cycling(&names.map(string), 1);
    for y in [-4, 2] {
        let mut changed = section(&root, y);
        changed.insert("biomes", biomes.clone());
        put_section(&mut root, Tag::Compound(changed));
    }
    // A block of one of these sections changes, and one of another.
    let changes = [(0, MIN_Y, 0, Block::GLASS), (0, 0, 0, Block::GLASS)];
    let written = rewritten(&flat, &root, &changes);
    for y in [-4, 2] {
        assert_eq!(section(&written, y).get("biomes"), Some(&biomes), "{y}");
    }
}

#[test]
fn unknown_blocks_survive_a_change_of_their_section() {
    let flat = Flat::new("save-blocks");
    let mut root = flat.root(POS);
    let log = |key: &str, value: &str| {
        let properties = compound([(key, string(value))]);
        compound([
            ("id", string("minecraft:oak_log")),
            ("properties", properties),
        ])
    };
    let name = |name| compound([("id", string(name))]);
    // A list has one type: a mod writes all these as compounds.
    let palette = [
        name("minecraft:stone"),
        name("mod:ore"),
        log("axis", "diagonal"),
        log("mod:waxed", "true"),
        compound([("id", string("mod:machine")), ("mod:owner", Tag::Int(4))]),
    ];
    let states = cycling(&palette, 4);
    for y in [-4, 1] {
        let mut changed = section(&root, y);
        changed.insert("block_states", states.clone());
        put_section(&mut root, Tag::Compound(changed));
    }
    // A mod's block entity under each of the first two unknown blocks.
    let machine = |x| {
        compound([
            ("id", string("mod:machine")),
            ("x", Tag::Int(16 + x)),
            ("y", Tag::Int(MIN_Y)),
            ("z", Tag::Int(32)),
        ])
    };
    root.insert("block_entities", Tag::List(vec![machine(1), machine(2)]));
    // A known block, then an unknown one, both replaced.
    let changes = [(0, MIN_Y, 0, Block::GLASS), (1, MIN_Y, 0, Block::GLASS)];
    let written = rewritten(&flat, &root, &changes);
    let after = entries(section(&written, -4).get("block_states").unwrap());
    let before = entries(&states);
    assert_eq!(
        after[..2],
        [string("minecraft:glass"), string("minecraft:glass")]
    );
    assert_eq!(after[2..], before[2..]);
    // The one whose block was replaced is gone, the other stays.
    assert_eq!(
        written.get("block_entities"),
        Some(&Tag::List(vec![machine(2)]))
    );
    // The section nobody touched says the same.
    let untouched = entries(section(&written, 1).get("block_states").unwrap());
    assert_eq!(untouched, before);
}

/// Puts a folder where the copy of `file` would be written under its unfinished name.
fn block_copy(file: &Path) {
    let modified = fs::metadata(file).unwrap().modified().unwrap();
    let stamp = modified.duration_since(UNIX_EPOCH).unwrap().as_millis();
    let mut unfinished = file.as_os_str().to_owned();
    unfinished.push(format!(".corrupted_{stamp}.tmp"));
    fs::create_dir(unfinished).unwrap();
}

/// An unfinished chunk loses its blocks when written: without the copy, nothing is.
#[test]
fn nothing_is_written_when_the_region_cannot_be_copied() {
    let flat = Flat::new("save-no-copy");
    let mut root = flat.root(POS);
    unbuilt(&mut root);
    flat.store(POS, &root);
    let original = fs::read(&flat.region).unwrap();
    let changed = flat.changed(POS, Block::GLASS);
    block_copy(&flat.region);
    let saver = flat.saver();
    saver.save(vec![changed], 0);
    saver.close();
    assert_eq!(fs::read(&flat.region).unwrap(), original);
    assert_eq!(flat.waiting(), 1);
}

/// The region is already copied: the `.mcc` of another of its chunks still needs its own.
#[test]
fn nothing_is_written_when_the_external_chunk_cannot_be_copied() {
    let flat = Flat::new("save-no-mcc-copy");
    let mut root = flat.root(POS);
    unbuilt(&mut root);
    flat.store(POS, &root);
    let mut large = flat.root(OTHER);
    unbuilt(&mut large);
    // Too much for the region file, even compressed.
    let mut state = 1u64;
    let noise = (0..2 << 20).map(|_| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 56) as u8 as i8
    });
    large.insert("mod:data", Tag::ByteArray(noise.collect()));
    flat.store(OTHER, &large);
    let external = flat.source.folder.join("c.3.2.mcc");
    let original = fs::read(&external).unwrap();
    let chunks = [POS, OTHER].map(|pos| flat.changed(pos, Block::GLASS));
    block_copy(&external);
    let saver = flat.saver();
    saver.save(chunks.to_vec(), 0);
    saver.close();
    assert_eq!(flat.waiting(), 1);
    assert_eq!(fs::read(&external).unwrap(), original);
    assert_eq!(flat.stored(OTHER), Some(large));
    assert!(flat.stored(POS) != Some(root));
}

/// A `poi` section at `y = -4`, the bottom of the world, with one entry at each position.
fn pois(records: &[[i32; 3]]) -> Compound {
    let records = records.iter().map(|at| {
        let mut record = Compound::new();
        record.insert("pos", Tag::IntArray(at.to_vec()));
        record.insert("type", Tag::String("minecraft:farmer".into()));
        record.insert("free_tickets", Tag::Int(0));
        Tag::Compound(record)
    });
    let mut section = Compound::new();
    section.insert("Valid", Tag::Byte(1));
    section.insert("Records", Tag::List(records.collect()));
    let mut sections = Compound::new();
    sections.insert("-4", Tag::Compound(section.clone()));
    // A section which no block change touches.
    sections.insert("5", Tag::Compound(section));
    let mut root = Compound::new();
    root.insert("Sections", Tag::Compound(sections));
    root
}

/// The bottom block of [`POS`], which [`Flat::changed`] places.
const AT: [i32; 3] = [16, MIN_Y, 32];

fn claim(flat: &Flat, pos: ChunkPos) -> Option<(&'static str, i32)> {
    let [x, y, z] = AT;
    let at = [pos.x * 16 + (x & 15), y, pos.z * 16 + (z & 15)];
    let record = flat.load(pos).pois().get(at)?;
    Some((record.kind.name, record.free_tickets))
}

fn poi_file(flat: &Flat) -> Compound {
    let folder = flat.source.folder.with_file_name("poi");
    let nbt = RegionStorage::read_only(folder).read(POS).unwrap();
    read_named(&nbt.unwrap(), u64::MAX).unwrap().0
}

fn save_one(flat: &Flat, chunk: Arc<LoadedChunk>) {
    let saver = flat.saver();
    saver.save(vec![chunk], 1);
    saver.close();
    assert_eq!(flat.waiting(), 0);
}

#[test]
fn a_point_of_interest_placed_is_saved_and_removed_with_its_block() {
    let flat = Flat::new("save-poi");
    save_one(&flat, flat.changed(POS, Block::COMPOSTER));
    assert_eq!(claim(&flat, POS), Some(("minecraft:farmer", 1)));
    let Some(Tag::Compound(section)) = section_of(&poi_file(&flat), "-4") else {
        unreachable!();
    };
    assert_eq!(section.get("Valid"), Some(&Tag::Byte(1)));
    // The chunks without one get none.
    let folder = flat.source.folder.with_file_name("poi");
    assert_eq!(RegionStorage::read_only(folder).chunks().unwrap(), [POS]);

    save_one(&flat, flat.changed(POS, Block::STONE));
    assert_eq!(claim(&flat, POS), None);
    let Some(Tag::Compound(section)) = section_of(&poi_file(&flat), "-4") else {
        unreachable!();
    };
    assert_eq!(section.get("Records"), Some(&Tag::List(Vec::new())));
    assert_eq!(section.get("Valid"), Some(&Tag::Byte(1)));
}

/// A claim is what the file alone knows: it stays through a load, a change of state which
/// keeps the kind, and a save.
#[test]
fn a_claim_of_the_file_stays() {
    let flat = Flat::new("save-poi-claim");
    save_one(&flat, flat.changed(POS, Block::CAULDRON));
    let folder = flat.source.folder.with_file_name("poi");
    let mut root = poi_file(&flat);
    // As vanilla writes one which is taken.
    let mut taken = pois(&[AT]);
    let Some(Tag::Compound(sections)) = taken.get("Sections").cloned() else {
        unreachable!();
    };
    let Some(Tag::Compound(mut section)) = sections.get("-4").cloned() else {
        unreachable!();
    };
    let mut record = Compound::new();
    record.insert("pos", Tag::IntArray(AT.to_vec()));
    record.insert("type", Tag::String("minecraft:leatherworker".into()));
    section.insert("Records", Tag::List(vec![Tag::Compound(record)]));
    let mut sections = Compound::new();
    sections.insert("-4", Tag::Compound(section));
    taken.insert("Sections", Tag::Compound(sections));
    root.insert("Sections", taken.get("Sections").unwrap().clone());
    let mut nbt = Vec::new();
    write_named(&root, &mut nbt);
    let mut files = RegionStorage::new(&folder, Compression::Deflate, false);
    files.write(POS, &nbt).unwrap();
    files.close().unwrap();
    assert_eq!(claim(&flat, POS), Some(("minecraft:leatherworker", 0)));

    save_one(&flat, flat.changed(POS, Block::WATER_CAULDRON));
    assert_eq!(claim(&flat, POS), Some(("minecraft:leatherworker", 0)));
    assert_eq!(poi_file(&flat), root);
}

/// What an earlier version of this server marked, and left to vanilla to read again.
#[test]
fn a_section_left_not_valid_is_read_again_and_written() {
    let flat = Flat::new("save-poi-heal");
    save_one(&flat, flat.changed(POS, Block::COMPOSTER));
    let right = poi_file(&flat);
    let mut marked = right.clone();
    let Some(Tag::Compound(mut sections)) = marked.get("Sections").cloned() else {
        unreachable!();
    };
    let Some(Tag::Compound(section)) = sections.get("-4") else {
        unreachable!();
    };
    let mut invalid = Compound::new();
    invalid.insert("Records", section.get("Records").unwrap().clone());
    sections.insert("-4", Tag::Compound(invalid));
    marked.insert("Sections", Tag::Compound(sections));
    let folder = flat.source.folder.with_file_name("poi");
    let mut nbt = Vec::new();
    write_named(&marked, &mut nbt);
    let mut files = RegionStorage::new(&folder, Compression::Deflate, false);
    files.write(POS, &nbt).unwrap();
    files.close().unwrap();

    let chunk = flat.load(POS);
    assert!(chunk.is_unsaved());
    save_one(&flat, chunk);
    assert_eq!(poi_file(&flat), right);
    assert!(!flat.load(POS).is_unsaved());
}

/// `/locate poi` reads a chunk which is not loaded from its file, or from what waits to be
/// written, which is newer.
#[test]
fn locate_reads_the_points_of_interest_of_a_chunk_not_loaded() {
    let flat = Flat::new("save-poi-locate");
    let read = flat.source.stored_points();
    let kinds = |pos| {
        let found = read(pos);
        found
            .iter()
            .map(|&(at, record)| (at, record.kind.name))
            .collect::<Vec<_>>()
    };
    assert_eq!(kinds(POS), []);
    let mut both = flat.changed(POS, Block::COMPOSTER);
    // One in the highest section of the dimension.
    let top = MIN_Y + i32::from(HEIGHT) - 1;
    let barrel = Block::BARREL.default_state();
    let placed = Arc::make_mut(&mut both).set_block(0, top, 0, barrel);
    assert!(placed.is_some());
    save_one(&flat, both);
    // The file which was not there when first read.
    let highest = [AT[0], top, AT[2]];
    assert_eq!(
        kinds(POS),
        [(AT, "minecraft:farmer"), (highest, "minecraft:fisherman")]
    );
    let waiting = (flat.changed(POS, Block::LOOM), 1, None, false);
    flat.source.unsaved().insert(POS, waiting);
    assert_eq!(
        kinds(POS),
        [(AT, "minecraft:shepherd"), (highest, "minecraft:fisherman")]
    );
}

/// A crash between the two files leaves a section to be read again, never a wrong one.
#[test]
fn a_section_is_not_valid_until_its_chunk_is_written() {
    let flat = Flat::new("save-poi-order");
    let folder = flat.source.folder.with_file_name("poi");
    let chunk = flat.changed(POS, Block::COMPOSTER);
    let mut files = poi::Pois::new(folder, Compression::Deflate, false);
    let valid = || match section_of(&poi_file(&flat), "-4") {
        Some(Tag::Compound(section)) => section.get("Valid").is_some(),
        _ => unreachable!(),
    };
    assert!(files.before(&chunk.chunk, chunk.pois(), false).unwrap());
    assert!(!valid());
    // Tried again, as after a chunk which could not be written.
    assert!(!files.before(&chunk.chunk, chunk.pois(), false).unwrap());
    assert!(files.after(&chunk.chunk, chunk.pois()).unwrap());
    assert!(valid());
    assert!(!files.after(&chunk.chunk, chunk.pois()).unwrap());
    // Nothing to mark for what the file says already.
    assert!(!files.before(&chunk.chunk, chunk.pois(), false).unwrap());
    assert!(valid());
    files.close().unwrap();
}

/// The `poi` folder of `flat`, with `root` for both chunks.
fn stored_pois(flat: &Flat, root: &Compound) -> PathBuf {
    let folder = flat.source.folder.with_file_name("poi");
    let mut nbt = Vec::new();
    write_named(root, &mut nbt);
    let mut files = RegionStorage::new(&folder, Compression::Deflate, false);
    for pos in [POS, OTHER] {
        flat.store(pos, &flat.root(pos));
        files.write(pos, &nbt).unwrap();
    }
    files.close().unwrap();
    folder
}

/// The header of the `poi` file points past its end for a third chunk: writing drops that
/// entry, so the file is copied first. Without the copy, it is left alone, but not the chunks.
#[test]
fn a_points_of_interest_file_which_cannot_be_written_does_not_hold_the_chunks_back() {
    for blocked in [false, true] {
        let flat = Flat::new(&format!("save-poi-damaged-{blocked}"));
        let folder = stored_pois(&flat, &pois(&[[16, MIN_Y, 32]]));
        let file = folder.join("r.0.0.mca");
        let mut original = fs::read(&file).unwrap();
        let entry = (5 * 32 + 5) * 4;
        original[entry..entry + 4].copy_from_slice(&(5000_u32 << 8 | 1).to_be_bytes());
        fs::write(&file, &original).unwrap();
        if blocked {
            block_copy(&file);
        }

        let chunks = [POS, OTHER].map(|pos| flat.changed(pos, Block::LOOM));
        let saver = flat.saver();
        saver.save(chunks.to_vec(), 1);
        saver.close();

        assert_eq!(flat.waiting(), 0);
        for pos in [POS, OTHER] {
            let block = flat.load(pos).chunk.block(0, MIN_Y, 0);
            assert_eq!(block, Block::LOOM.default_state());
        }
        let copies: Vec<_> = fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file() && path.to_string_lossy().contains(".corrupted_"))
            .collect();
        if blocked {
            assert_eq!(fs::read(&file).unwrap(), original);
            assert!(copies.is_empty());
        } else {
            assert!(fs::read(&file).unwrap() != original);
            let [copy] = <[_; 1]>::try_from(copies).unwrap();
            assert_eq!(fs::read(copy).unwrap(), original);
        }
    }
}

/// Keys and positions which no vanilla writes are kept, without a panic.
fn section_of(root: &Compound, key: &str) -> Option<Tag> {
    let Some(Tag::Compound(sections)) = root.get("Sections") else {
        return None;
    };
    sections.get(key).cloned()
}

/// The copies beside the files of `folder`.
fn copies_in(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut copies: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().contains(".corrupted_"))
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy();
            let of = name.split_once(".corrupted_").unwrap().0.to_owned();
            (of, fs::read(path).unwrap())
        })
        .collect();
    copies.sort();
    copies
}

/// An unfinished chunk is generated again: its entries go, so the healthy `poi` files are
/// copied first, the `.mcc` of an entry too large for the region file included.
#[test]
fn the_points_of_interest_of_a_chunk_generated_again_are_copied_first() {
    for large in [false, true] {
        let flat = Flat::new(&format!("save-poi-unfinished-{large}"));
        let mut unfinished = flat.root(POS);
        unbuilt(&mut unfinished);
        let mut root = pois(&[[16, MIN_Y, 32]]);
        if large {
            let mut state = 1u64;
            let noise = (0..2 << 20).map(|_| {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                (state >> 56) as u8 as i8
            });
            root.insert("mod:data", Tag::ByteArray(noise.collect()));
        }
        let folder = stored_pois(&flat, &root);
        flat.store(POS, &unfinished);
        let names: &[&str] = match large {
            true => &["c.1.2.mcc", "r.0.0.mca"],
            false => &["r.0.0.mca"],
        };
        let originals: Vec<_> = names
            .iter()
            .map(|name| (name.to_string(), fs::read(folder.join(name)).unwrap()))
            .collect();

        let saver = flat.saver();
        saver.save(vec![flat.changed(POS, Block::LOOM)], 1);
        saver.close();

        assert_eq!(flat.waiting(), 0);
        assert!(copies_in(&folder) == originals, "large: {large}");
    }
}

/// What vanilla cannot read either is no failure, and is left as it is.
#[test]
fn a_corrupt_entry_of_points_of_interest_is_left_alone() {
    let flat = Flat::new("save-poi-corrupt");
    let folder = flat.source.folder.with_file_name("poi");
    let mut files = RegionStorage::new(&folder, Compression::Deflate, false);
    files.write(POS, b"not NBT").unwrap();
    files.close().unwrap();
    let original = fs::read(folder.join("r.0.0.mca")).unwrap();
    let chunk = flat.changed(POS, Block::GLASS);
    let mut pois = poi::Pois::new(folder.clone(), Compression::Deflate, false);
    assert!(!pois.before(&chunk.chunk, chunk.pois(), false).unwrap());
    pois.close().unwrap();
    assert_eq!(fs::read(folder.join("r.0.0.mca")).unwrap(), original);
}

/// Of another region file, which the tests replace with a folder for it to fail.
const FAR: ChunkPos = ChunkPos { x: 40, z: 2 };
const THIRD: ChunkPos = ChunkPos { x: 5, z: 2 };

impl Flat {
    fn folder(&self) -> &Path {
        self.source.folder.parent().unwrap()
    }

    fn journals(&self) -> usize {
        let names = fs::read_dir(self.folder()).unwrap();
        let names = names.map(|entry| entry.unwrap().file_name());
        names
            .filter(|name| name.to_string_lossy().starts_with(journal::NAME))
            .count()
    }

    fn breaks_far(&self) -> PathBuf {
        let broken = self.source.folder.join("r.1.0.mca");
        fs::create_dir(&broken).unwrap();
        broken
    }

    fn gold(&self, pos: &[ChunkPos]) -> Vec<Arc<LoadedChunk>> {
        let changed = |&pos| self.changed(pos, Block::GOLD_BLOCK);
        pos.iter().map(changed).collect()
    }

    fn is_waiting(&self, pos: ChunkPos) -> bool {
        self.source.unsaved().contains_key(&pos)
    }

    /// Once `pos` is on disk, the writer has done what was asked before it.
    fn wait_for(&self, pos: ChunkPos) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while self.is_waiting(pos) {
            assert!(Instant::now() < deadline, "not saved");
            thread::yield_now();
        }
    }

    /// With no try again before the stop.
    fn patient(&self) -> Saver {
        self.timed(Duration::from_secs(600), Duration::from_millis(10))
    }
}

/// Until the writer waits for the player files.
fn reached(waited: &mpsc::Receiver<()>) {
    let end = waited.recv_timeout(Duration::from_secs(30));
    assert_eq!(end, Err(mpsc::RecvTimeoutError::Disconnected));
}

#[test]
fn chunks_saved_together_are_written_and_leave_no_journal() {
    let flat = Flat::new("save-together");
    let saver = flat.saver();
    let chunks = flat.gold(&[POS, OTHER, FAR]);
    saver.save_together(chunks.clone(), 7, None);
    saver.close();
    assert_eq!(flat.waiting(), 0);
    assert_eq!(flat.journals(), 0);
    for pos in [POS, OTHER, FAR] {
        assert_eq!(block(&flat.load(pos)), Block::GOLD_BLOCK);
    }
    assert!(chunks.iter().all(|chunk| !chunk.is_unsaved()));
}

/// A group, written through its journal, leaves its sections of points of interest valid.
#[test]
fn chunks_saved_together_leave_their_points_of_interest_valid() {
    let flat = Flat::new("save-poi-together");
    let saver = flat.saver();
    let chunks = [POS, OTHER].map(|pos| flat.changed(pos, Block::COMPOSTER));
    saver.save_together(chunks.to_vec(), 1, None);
    saver.close();
    assert_eq!(flat.waiting(), 0);
    let folder = flat.source.folder.with_file_name("poi");
    for pos in [POS, OTHER] {
        let nbt = RegionStorage::read_only(&folder).read(pos).unwrap();
        let root = read_named(&nbt.unwrap(), u64::MAX).unwrap().0;
        let Some(Tag::Compound(section)) = section_of(&root, "-4") else {
            unreachable!();
        };
        assert_eq!(section.get("Valid"), Some(&Tag::Byte(1)), "{pos:?}");
    }
}

/// Held, the writer keeps single chunks and groups alike until it is released; what it was
/// told of before is written.
#[test]
fn a_held_writer_keeps_what_it_is_told_until_released() {
    let flat = Flat::new("save-held");
    let mut saver = flat.saver();
    saver.save(vec![flat.changed(THIRD, Block::GLASS)], 7);
    saver.hold(true);
    saver.save(vec![flat.changed(POS, Block::GLASS)], 8);
    saver.save_together(flat.gold(&[OTHER, FAR]), 8, None);
    saver.settle();
    assert!(flat.stored(THIRD).is_some());
    assert_eq!(flat.waiting(), 3);
    assert!(
        [POS, OTHER, FAR]
            .into_iter()
            .all(|pos| flat.stored(pos).is_none())
    );
    saver.hold(false);
    saver.settle();
    assert_eq!(flat.waiting(), 0);
    assert!(
        [POS, OTHER, FAR]
            .into_iter()
            .all(|pos| flat.stored(pos).is_some())
    );
    saver.close();
}

/// Decorations in a row, each sharing chunks with the next: more than one group may hold.
fn row() -> impl Iterator<Item = [ChunkPos; 9]> {
    (0..90).map(|first| {
        std::array::from_fn(|i| ChunkPos {
            x: 100 + first + i as i32 / 3,
            z: i as i32 % 3,
        })
    })
}

fn row_chunks() -> HashSet<ChunkPos> {
    row().flatten().collect()
}

/// Held: a chunk a player changed, one of them among the new terrain, and the row.
fn held_release(flat: &Flat, saver: &mut Saver, players: Option<&Written>) -> [ChunkPos; 2] {
    let built = [POS, ChunkPos { x: 130, z: 1 }];
    let terrain = row_chunks().into_iter();
    let terrain: HashMap<_, _> = terrain
        .map(|pos| (pos, flat.changed(pos, Block::GOLD_BLOCK)))
        .collect();
    saver.hold(true);
    for decoration in row() {
        let chunks = decoration.iter().map(|pos| terrain[pos].clone());
        saver.save_together(chunks.collect(), 7, players);
    }
    let changed = |pos| flat.changed_from(terrain.get(&pos), pos, Block::STONE);
    saver.save(built.map(changed).to_vec(), 8);
    built
}

#[test]
fn a_release_writes_what_players_changed_first() {
    let flat = Flat::new("save-release-order");
    let mut saver = flat.patient();
    let (players, release, waited) = Written::by_hand();
    let [apart, among] = held_release(&flat, &mut saver, Some(&players));
    saver.hold(false);
    // The writer is at its first group which holds new terrain only, or that of `among`.
    reached(&waited);
    assert!(flat.stored(apart).is_some());
    let terrain = row_chunks().into_iter().filter(|&pos| pos != among);
    assert!(terrain.into_iter().all(|pos| flat.stored(pos).is_none()));
    drop(release);
    saver.close();
    assert_eq!(flat.waiting(), 0);
    assert!(flat.stored(among).is_some());
}

/// However long it was held, no journal holds more than a group may.
#[test]
fn a_release_keeps_its_journals_bounded() {
    let flat = Flat::new("save-release-bound");
    let mut saver = flat.patient();
    held_release(&flat, &mut saver, None);
    saver.hold(false);
    saver.close();
    let largest = flat.source.largest.load(Ordering::Relaxed);
    assert!(largest > 9 && largest <= together::LARGEST, "{largest}");
    assert!(
        row_chunks()
            .into_iter()
            .all(|pos| flat.stored(pos).is_some())
    );
    assert_eq!((flat.waiting(), flat.journals()), (0, 0));
}

/// Every chunk is in exactly one group, none over the bound.
#[test]
fn groups_are_joined_up_to_the_bound_and_then_cut() {
    let mut groups = together::Groups::default();
    for x in 0..60 {
        for z in 0..60 {
            let square = (0..9).map(|i| ChunkPos {
                x: x + i / 3,
                z: z + i % 3,
            });
            groups.merge(&square.collect());
        }
    }
    let sizes = groups.sizes();
    assert!(
        sizes.iter().all(|&size| size <= together::LARGEST),
        "{sizes:?}"
    );
    assert_eq!(sizes.iter().sum::<usize>(), 62 * 62);
}

/// Releases once, then waits to be killed.
#[test]
#[ignore = "started and killed by a_kill_in_a_release_leaves_what_players_changed"]
fn releases_until_killed() {
    let Some(root) = std::env::var_os(KILLED) else {
        return;
    };
    let flat = Flat::at(PathBuf::from(root));
    let mut saver = flat.saver();
    held_release(&flat, &mut saver, None);
    saver.hold(false);
    thread::sleep(Duration::from_secs(60));
}

#[test]
#[ignore = "starts and kills processes: a few seconds"]
fn a_kill_in_a_release_leaves_what_players_changed() {
    for kill in 0..8 {
        let root = test_dir("save-release-killed");
        let test = "chunks::save::tests::releases_until_killed";
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([test, "--exact", "--ignored"])
            .env(KILLED, &root)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let folder = Flat::at(root.clone()).folder().to_owned();
        let deadline = Instant::now() + Duration::from_secs(60);
        let journal = || {
            fs::read_dir(&folder).unwrap().any(|entry| {
                let name = entry.unwrap().file_name();
                name.to_string_lossy().starts_with(journal::NAME)
            })
        };
        while !journal() && Instant::now() < deadline {
            thread::yield_now();
        }
        thread::sleep(Duration::from_millis(kill * 15));
        child.kill().unwrap();
        child.wait().unwrap();
        let flat = Flat::at(root.clone());
        flat.saver().close();
        let stored = |pos| flat.stored(pos).is_some();
        let terrain = row_chunks().into_iter().filter(|&pos| stored(pos)).count();
        // `POS` is not in the row, which the other shares with the terrain.
        let other = ChunkPos { x: 130, z: 1 };
        assert!(terrain == 0 || stored(POS) && stored(other), "{kill}");
        assert_eq!(flat.journals(), 0, "{kill}: one is left or set aside");
    }
}

/// What is under way takes from the room, and no more than there is.
#[test]
fn the_room_for_writes_counts_those_under_way() {
    let flat = Flat::new("save-room");
    let mut saver = flat.saver();
    saver.hold(true);
    saver.save(flat.gold(&[POS, OTHER, THIRD]), 7);
    assert_eq!(
        [saver.room(8), saver.room(3), saver.room(2), saver.room(0)],
        [5, 0, 0, 0]
    );
    saver.close();
}

/// All or nothing protects against a kill: a chunk the disk refuses waits alone.
#[test]
fn a_refused_chunk_of_a_group_waits_alone() {
    let flat = Flat::new("save-together-retry");
    let broken = flat.breaks_far();
    let saver = flat.patient();
    saver.save_together(flat.gold(&[POS, FAR]), 7, None);
    saver.save(vec![flat.changed(POS, Block::STONE)], 8);
    saver.save(flat.gold(&[THIRD]), 8);
    flat.wait_for(THIRD);
    assert!(!flat.is_waiting(POS) && flat.is_waiting(FAR));
    assert_eq!(flat.journals(), 0);
    fs::remove_dir(&broken).unwrap();
    saver.close();
    assert_eq!(flat.waiting(), 0);
    assert_eq!(block(&flat.load(POS)), Block::STONE);
    assert_eq!(block(&flat.load(FAR)), Block::GOLD_BLOCK);
}

/// However long the chain of groups which leads to a refused chunk, only it waits, while
/// running and after the stop.
#[test]
fn a_refused_chunk_holds_no_chain_of_groups() {
    let flat = Flat::new("save-together-chain");
    flat.breaks_far();
    let saver = flat.patient();
    let line: Vec<_> = (0..20).map(|x| ChunkPos { x, z: 3 }).collect();
    let chunks = flat.gold(&line);
    let mut first = flat.gold(&[FAR]);
    first.push(chunks[0].clone());
    saver.save_together(first, 7, None);
    for pair in chunks.windows(2) {
        saver.save_together(pair.to_vec(), 7, None);
    }
    saver.save(vec![chunks[19].clone()], 8);
    assert!(!saver.flush());
    for &pos in &line {
        assert!(!flat.is_waiting(pos), "{pos:?}");
    }
    assert!(flat.is_waiting(FAR));
    saver.close();
    assert_eq!(flat.waiting(), 1);
    assert_eq!(flat.journals(), 0);
    for &pos in &line {
        assert_eq!(block(&flat.load(pos)), Block::GOLD_BLOCK);
    }
}

/// `save-all flush` says what the disk refuses of the groups, and tries it again.
#[test]
fn a_flush_tells_of_a_chunk_of_a_group_refused() {
    let flat = Flat::new("save-together-flush");
    let broken = flat.breaks_far();
    let saver = flat.patient();
    saver.save_together(flat.gold(&[POS, FAR]), 7, None);
    assert!(!saver.flush());
    fs::remove_dir(&broken).unwrap();
    // The writer is patient: only the flush has it tried again this soon.
    assert!(saver.flush());
    assert_eq!(flat.waiting(), 0);
    assert_eq!(block(&flat.load(FAR)), Block::GOLD_BLOCK);
    saver.close();
}

/// Groups handed over after a flush was asked are not waited for, however many.
#[test]
fn a_flush_does_not_wait_for_later_groups() {
    let flat = Flat::new("save-together-flush-later");
    let saver = flat.patient();
    let (first, release, waited) = Written::by_hand();
    let (second, release_second, _) = Written::by_hand();
    saver.save_together(flat.gold(&[POS]), 7, Some(&first));
    reached(&waited);
    let told = saver.ask_flush();
    saver.save_together(flat.gold(&[OTHER]), 7, Some(&second));
    drop(release);
    assert_eq!(told.recv_timeout(Duration::from_secs(30)), Ok(true));
    drop(release_second);
    saver.close();
}

/// Between the hand over of a group and the writer taking it, a plain save queued before
/// finds the group's version.
#[test]
fn a_group_not_taken_yet_is_not_written_by_a_plain_save() {
    let flat = Flat::new("save-together-not-taken");
    let saver = flat.patient();
    lock(&flat.source.together).push(HashSet::from([POS, OTHER]));
    saver.save(flat.gold(&[POS]), 7);
    saver.save(flat.gold(&[THIRD]), 7);
    flat.wait_for(THIRD);
    assert!(flat.is_waiting(POS));
    assert!(flat.stored(POS).is_none());
    saver.close();
    assert_eq!(flat.waiting(), 0);
}

#[test]
fn groups_which_share_a_chunk_are_written_as_one() {
    let flat = Flat::new("save-together-shared");
    let saver = flat.patient();
    let (first, release, waited) = Written::by_hand();
    let (second, release_second, waited_second) = Written::by_hand();
    saver.save_together(flat.gold(&[THIRD]), 7, Some(&first));
    reached(&waited);
    saver.save_together(flat.gold(&[POS, OTHER]), 7, None);
    let again = vec![
        flat.changed(POS, Block::STONE),
        flat.changed(FAR, Block::GOLD_BLOCK),
    ];
    saver.save_together(again, 8, Some(&second));
    drop(release);
    // The newer version of `POS` waits for what was handed over with it.
    reached(&waited_second);
    for pos in [POS, OTHER, FAR] {
        assert!(flat.stored(pos).is_none(), "{pos:?}");
    }
    drop(release_second);
    saver.close();
    assert_eq!(flat.waiting(), 0);
}

/// A group which cannot be written holds no other back, is not counted as under way, and is
/// not tried again at each arrival.
#[test]
fn a_failing_group_does_not_hold_the_others() {
    let flat = Flat::new("save-together-apart");
    let broken = flat.breaks_far();
    let saver = flat.patient();
    saver.save_together(flat.gold(&[FAR]), 7, None);
    saver.save_together(flat.gold(&[POS]), 7, None);
    flat.wait_for(POS);
    let deadline = Instant::now() + Duration::from_secs(30);
    while saver.pending() > 0 {
        assert!(Instant::now() < deadline, "counted as under way");
        thread::yield_now();
    }
    assert_eq!(flat.journals(), 0);
    fs::remove_dir(&broken).unwrap();
    saver.save_together(flat.gold(&[OTHER]), 7, None);
    saver.save(flat.gold(&[THIRD]), 7);
    flat.wait_for(THIRD);
    assert!(flat.is_waiting(FAR));
    saver.close();
    assert_eq!(flat.waiting(), 0);
    assert_eq!(flat.journals(), 0);
}

/// As a plain save: after the players saved before, those of a version handed over
/// meanwhile included. Before the journal too, which a start finishes.
#[test]
fn a_group_is_recorded_after_the_players_saved_before_it() {
    let flat = Flat::new("save-together-players");
    let saver = flat.patient();
    let (first, release, waited) = Written::by_hand();
    let (second, release_second, waited_second) = Written::by_hand();
    saver.save_together(flat.gold(&[POS]), 7, Some(&first));
    reached(&waited);
    assert_eq!(flat.journals(), 0);
    saver.save_together(flat.gold(&[OTHER]), 7, None);
    saver.save_after(vec![flat.changed(OTHER, Block::STONE)], 8, Some(&second));
    drop(release);
    reached(&waited_second);
    assert_eq!(flat.journals(), 0);
    assert!(flat.stored(OTHER).is_none());
    drop(release_second);
    saver.close();
    assert_eq!(block(&flat.load(OTHER)), Block::STONE);
}

/// The journals a kill left, the newest first: that of merged groups holds what the older
/// ones did.
#[test]
fn an_interrupted_save_is_finished_at_the_start() {
    let flat = Flat::new("save-recover");
    let mut regions = RegionStorage::new(&flat.source.folder, Compression::Deflate, false);
    let saver = flat.saver();
    saver.save(vec![flat.changed(POS, Block::STONE)], 7);
    saver.close();
    let stone = regions.read(POS).unwrap().unwrap();
    let saver = flat.saver();
    saver.save(flat.gold(&[POS]), 7);
    saver.close();
    // Opened again: what is open remembers where the chunk was.
    let mut regions = RegionStorage::new(&flat.source.folder, Compression::Deflate, false);
    let gold = regions.read(POS).unwrap().unwrap();
    regions.remove(POS).unwrap();
    let path = |id: u32| flat.folder().join(format!("{}.{id}", journal::NAME));
    // As a kill between a journal and the region files leaves them.
    journal::record(&path(2), &mut regions, &[(POS, stone)], false).unwrap();
    journal::record(&path(10), &mut regions, &[(POS, gold)], false).unwrap();
    fs::write(
        flat.folder().join(format!("{}.11.tmp", journal::NAME)),
        b"cut",
    )
    .unwrap();
    drop(regions);
    flat.saver().close();
    assert_eq!(block(&flat.load(POS)), Block::GOLD_BLOCK);
    // What is left is the older journal, set aside.
    assert_eq!(flat.journals(), 1);
}

/// Where the process which [`a_killed_process_leaves_all_or_nothing`] kills saves.
const KILLED: &str = "BLAZEROD_TEST_KILLED_WORLD";

/// Nine chunks over four region files.
fn nine() -> impl Iterator<Item = ChunkPos> {
    (30..33).flat_map(|x| (30..33).map(move |z| ChunkPos { x, z }))
}

/// Saves the nine chunks, gold then stone, until it is killed.
#[test]
#[ignore = "started and killed by a_killed_process_leaves_all_or_nothing"]
fn saves_until_killed() {
    let Some(root) = std::env::var_os(KILLED) else {
        return;
    };
    let flat = Flat::at(PathBuf::from(root));
    let saver = flat.saver();
    // Not for ever, if nothing kills it.
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut time = 0;
    while Instant::now() < deadline {
        let next = match block(&flat.load(nine().next().unwrap())) {
            Block::GOLD_BLOCK => Block::STONE,
            _ => Block::GOLD_BLOCK,
        };
        let chunks = nine().map(|pos| flat.changed(pos, next)).collect();
        saver.save_together(chunks, time, None);
        flat.wait_until_saved();
        time += 1;
    }
}

#[test]
#[ignore = "starts and kills processes: a few seconds"]
fn a_killed_process_leaves_all_or_nothing() {
    let root = test_dir("save-killed");
    for kill in 0..8 {
        let test = "chunks::save::tests::saves_until_killed";
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([test, "--exact", "--ignored"])
            .env(KILLED, &root)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let folder = Flat::at(root.clone()).folder().to_owned();
        let deadline = Instant::now() + Duration::from_secs(60);
        let journal = |folder: &Path| {
            fs::read_dir(folder).unwrap().any(|entry| {
                let name = entry.unwrap().file_name();
                name.to_string_lossy().starts_with(journal::NAME)
            })
        };
        // Once it saves, at some moment of a round.
        while !journal(&folder) && Instant::now() < deadline {
            thread::yield_now();
        }
        thread::sleep(Duration::from_millis(kill * 7));
        child.kill().unwrap();
        child.wait().unwrap();
        let flat = Flat::at(root.clone());
        flat.saver().close();
        let blocks: Vec<_> = nine().map(|pos| block(&flat.load(pos))).collect();
        assert!(blocks.iter().all(|&b| b == blocks[0]), "{kill}: {blocks:?}");
        assert_eq!(flat.journals(), 0, "{kill}: one is left or set aside");
    }
}

/// Another thread keeps handing chunks over, as the generation does.
#[test]
fn a_flush_does_not_answer_for_what_was_handed_over_after_it() {
    let flat = Flat::new("save-flush-later");
    let saver = flat.saver();
    let (first, release, waited) = Written::by_hand();
    let (second, release_second, _) = Written::by_hand();
    let changed = |pos| vec![flat.changed(pos, Block::GOLD_BLOCK)];
    saver.save_after(changed(POS), 7, Some(&first));
    reached(&waited);
    let told = saver.ask_flush();
    saver.save_after(changed(OTHER), 7, Some(&second));
    drop(release);
    assert_eq!(told.recv_timeout(Duration::from_secs(30)), Ok(true));
    drop(release_second);
    saver.close();
}

/// The game saves its due chunks while fewer than so many of its own are under way.
#[test]
fn the_chunks_of_the_generation_are_counted_apart() {
    let flat = Flat::new("save-counted-apart");
    let saver = flat.patient();
    let (players, release, waited) = Written::by_hand();
    saver.save_together(flat.gold(&[POS, OTHER]), 7, Some(&players));
    reached(&waited);
    assert_eq!(saver.pending(), 0);
    saver.save(flat.gold(&[THIRD]), 7);
    assert_eq!(saver.pending(), 1);
    drop(release);
    saver.close();
}

/// A batch over two region files, one step of it failing once or for good: every chunk on
/// disk is the old or the new one, none which is not the new one is said saved, what
/// waits is written once the disk answers, and a start finds it all.
#[test]
fn a_batch_which_the_disk_fails_leaves_old_or_new_chunks_and_loses_none() {
    const FAR: ChunkPos = ChunkPos { x: 33, z: 2 };
    // The step, the file it fails on (the journal has none), and the successes before.
    let cases = [
        (Step::Journal, None, 0),
        (Step::Data, Some(0), 0),
        (Step::Data, Some(1), 0),
        (Step::Flush, Some(0), 0),
        (Step::Flush, Some(1), 0),
        (Step::Header, Some(0), 0),
        (Step::Header, Some(1), 0),
        (Step::Flush, Some(0), 1),
        (Step::Flush, Some(1), 1),
        (Step::Removal, None, 0),
    ];
    for (case, (step, file, skip)) in cases.into_iter().enumerate() {
        for times in [1, usize::MAX] {
            let what = format!("{step:?} of file {file:?} after {skip}, {times} times");
            let dir = test_dir(&format!("save-fault-{case}-{}", times == 1));
            let flat = Flat::at(dir.clone());
            let folder = &flat.source.folder;
            let journals = folder.parent().unwrap().to_path_buf();
            let target = file.map_or_else(
                || journals.clone(),
                |file| folder.join(format!("r.{file}.0.mca")),
            );
            let on_disk = |pos| block(&Flat::at(dir.clone()).load(pos));
            let start = || {
                let (retry, last) = (Duration::from_millis(20), Duration::from_millis(10));
                Saver::timed(&flat.source, Compression::Deflate, true, retry, last).unwrap()
            };
            let both = |block| vec![flat.changed(POS, block), flat.changed(FAR, block)];

            let saver = start();
            saver.save_together(both(Block::GOLD_BLOCK), 0, None);
            assert!(saver.flush(), "{what}");

            faults::fail(&target, step, skip, times);
            saver.save_together(both(Block::GLASS), 0, None);
            let answer = saver.flush();
            let mut waiting = false;
            for pos in [POS, FAR] {
                let unsaved = flat.source.unsaved().contains_key(&pos);
                let disk = on_disk(pos);
                waiting |= unsaved;
                assert!(
                    disk == Block::GLASS || unsaved && disk == Block::GOLD_BLOCK,
                    "{what}: {disk:?} on disk, waiting: {unsaved}"
                );
            }
            assert_eq!(answer, !waiting, "{what}");
            // What the journal stands for does not need it; a file which refuses does.
            assert_eq!(waiting, times > 1 && file.is_some(), "{what}");
            // A file which stays broken before its header: that is not to have moved.
            if waiting && skip == 0 {
                let pos = if file == Some(0) { POS } else { FAR };
                assert_eq!(on_disk(pos), Block::GOLD_BLOCK, "{what}");
            }
            faults::clear(&target);
            flat.wait_until_saved();
            assert_eq!([POS, FAR].map(on_disk), [Block::GLASS; 2], "{what}");

            saver.save_together(both(Block::STONE), 0, None);
            assert!(saver.flush(), "{what}");
            assert_eq!([POS, FAR].map(on_disk), [Block::STONE; 2], "{what}");
            saver.close();
            start().close();
            assert_eq!([POS, FAR].map(on_disk), [Block::STONE; 2], "{what}");
        }
    }
}

/// Single writes taken together on a disk which fails: the chunks on disk are old or new,
/// the refused one stays in memory, is not counted as still to be written, and is written
/// once the disk answers.
#[test]
fn single_writes_taken_together_keep_and_count_what_the_disk_refuses() {
    const FAR: ChunkPos = ChunkPos { x: 33, z: 2 };
    const BEFORE: ChunkPos = ChunkPos { x: 65, z: 2 };
    const AFTER: ChunkPos = ChunkPos { x: 97, z: 2 };
    let cases = [
        (Step::Data, 0),
        (Step::Flush, 0),
        (Step::Header, 0),
        (Step::Flush, 1),
    ];
    for (case, (step, skip)) in cases.into_iter().enumerate() {
        for times in [1, usize::MAX] {
            let what = format!("{step:?} after {skip}, {times} times");
            let dir = test_dir(&format!("save-refused-{case}-{}", times == 1));
            let flat = Flat::at(dir.clone());
            let file = flat.source.folder.join("r.0.0.mca");
            let on_disk = |pos| block(&Flat::at(dir.clone()).load(pos));
            let (retry, last) = (Duration::from_secs(3600), Duration::from_millis(10));
            let saver =
                Saver::timed(&flat.source, Compression::Deflate, true, retry, last).unwrap();
            saver.save(vec![flat.changed(POS, Block::GOLD_BLOCK)], 0);
            saver.save(vec![flat.changed(FAR, Block::GOLD_BLOCK)], 0);
            assert!(saver.flush(), "{what}");

            // The writer waits on the first one while the two others arrive.
            let (first, release, waited) = Written::by_hand();
            saver.save_after(vec![flat.changed(BEFORE, Block::GLASS)], 0, Some(&first));
            reached(&waited);
            faults::fail(&file, step, skip, times);
            saver.save(vec![flat.changed(POS, Block::GLASS)], 0);
            saver.save(vec![flat.changed(FAR, Block::GLASS)], 0);
            // It waits on this one when it is done with them.
            let (second, release_second, waited_second) = Written::by_hand();
            saver.save_together(vec![flat.changed(AFTER, Block::GLASS)], 0, Some(&second));
            drop(release);
            reached(&waited_second);

            let refused = flat.source.unsaved().contains_key(&POS);
            assert_eq!(refused, times > 1, "{what}");
            assert_eq!(saver.pending(), 0, "{what}");
            assert_eq!(on_disk(FAR), Block::GLASS, "{what}");
            // Old where the header did not move.
            let old = refused && skip == 0;
            let expected = if old { Block::GOLD_BLOCK } else { Block::GLASS };
            assert_eq!(on_disk(POS), expected, "{what}");

            faults::clear(&file);
            drop(release_second);
            assert!(saver.flush(), "{what}");
            assert_eq!([POS, FAR].map(on_disk), [Block::GLASS; 2], "{what}");
            saver.close();
        }
    }
}

/// The journal of a batch goes once its headers are written, not before.
#[test]
fn a_batch_publishes_before_its_journal_goes() {
    const FAR: ChunkPos = ChunkPos { x: 33, z: 2 };
    let flat = Flat::new("save-journal-last");
    let folder = flat.source.folder.clone();
    let journals = folder.parent().unwrap().to_path_buf();
    let files = [0, 1].map(|file| folder.join(format!("r.{file}.0.mca")));
    let time = Duration::from_millis(20);
    let saver = Saver::timed(&flat.source, Compression::Deflate, true, time, time).unwrap();
    // The removal fails, and every write after the batch's own.
    faults::fail(&journals, Step::Removal, 0, 1);
    for file in &files {
        faults::fail(file, Step::Data, 1, usize::MAX);
    }
    let chunks = [POS, FAR].map(|pos| flat.changed(pos, Block::GLASS));
    saver.save_together(chunks.to_vec(), 0, None);
    assert!(!saver.flush());
    let on_disk = |pos| flat.stored(pos).is_some();
    assert!([POS, FAR].into_iter().all(on_disk));
    for file in &files {
        faults::clear(file);
    }
    saver.close();
}

#[test]
fn a_search_of_portals_reads_the_records_and_generates_nothing() {
    let flat = Flat::new("save-poi-portals");
    let portals = |pos| {
        let found = flat.source.saved_portals()(pos);
        found.into_iter().map(|(at, _)| at).collect::<Vec<_>>()
    };
    // Nothing is stored, and nothing is made for being asked.
    assert!(portals(POS).is_empty());
    assert!(!flat.region.exists());
    save_one(&flat, flat.changed(OTHER, Block::COMPOSTER));
    assert!(portals(OTHER).is_empty());
    save_one(&flat, flat.changed(POS, Block::NETHER_PORTAL));
    let portal = [POS.x * 16, MIN_Y, POS.z * 16];
    assert_eq!(portals(POS), [portal]);
    // A chunk which records nothing is stored without a word in the `poi` files.
    let silent = ChunkPos {
        x: POS.x - 3,
        z: POS.z,
    };
    save_one(&flat, flat.changed(silent, Block::STONE));
    // The largest search, 289 chunks: of the three stored, the two with records are
    // answered by those alone, and the third is read.
    READ.with(|read| read.set((0, 0)));
    let read = flat.source.saved_portals();
    let square = (-8..=8).flat_map(|z| (-8..=8).map(move |x| ChunkPos { x, z }));
    let found: Vec<_> = square.flat_map(&read).collect();
    assert_eq!(found.len(), 1);
    let (chunks, bytes) = READ.with(std::cell::Cell::get);
    assert_eq!(chunks, 1);
    assert!(bytes > 0 && bytes < 100_000, "{bytes}");
    // Records which are not marked valid are not believed: the chunk says what it holds.
    let folder = flat.source.folder.with_file_name("poi");
    let mut root = poi_file(&flat);
    let Some(Tag::Compound(mut sections)) = root.get("Sections").cloned() else {
        unreachable!();
    };
    let empty = compound([("Records", Tag::List(Vec::new())), ("Valid", Tag::Byte(0))]);
    sections.insert("-4", empty);
    root.insert("Sections", Tag::Compound(sections));
    let mut bytes = Vec::new();
    blazerod_nbt::write_named(&root, &mut bytes);
    let compression = blazerod_world::region::Compression::Deflate;
    let mut regions = RegionStorage::new(folder, compression, false);
    regions.write(POS, &bytes).unwrap();
    regions.close().unwrap();
    assert_eq!(flat.source.saved_portals()(POS), found);
    // Nor is there anything to believe once the files are gone, as in a world made elsewhere.
    fs::remove_dir_all(flat.source.folder.with_file_name("poi")).unwrap();
    assert_eq!(flat.source.saved_portals()(POS), found);
}
