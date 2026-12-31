use std::fs::File;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use blazerod_data::Block;
use blazerod_game::generation::{Generator, NoiseGenerator, Stored};
use blazerod_nbt::{Compound, Tag, write_named};
use blazerod_text::json::Json;
use blazerod_world::chunk::Chunk;
use blazerod_world::flat::{FlatGenerator, FlatSettings};
use blazerod_world::light::{ChunkLight, SectionLight};
use blazerod_world::region::{Compression, RegionStorage};
use blazerod_world::saved_chunk::Unfinished;

use super::*;
use crate::light::Light;
use crate::scratch::Scratch;
use crate::test_dir;
use crate::world::flat_generator;

const SPAWN: ChunkPos = ChunkPos { x: 1, z: 2 };

fn without(compound: &Compound, keys: &[&str]) -> Compound {
    let mut kept = Compound::new();
    for (key, value) in compound.iter() {
        if !keys.iter().any(|removed| *key == **removed) {
            kept.insert(key.clone(), value.clone());
        }
    }
    kept
}

fn flat_light() -> ChunkLight {
    let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
    flat_generator(&FlatSettings::default_with(plains)).light(true)
}

struct Flat {
    dir: Scratch,
    source: Arc<Source>,
}

impl Flat {
    fn new(name: &str) -> Self {
        let dir = test_dir(name);
        let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
        let generator = flat_generator(&FlatSettings::default_with(plains));
        let world = WorldDir::open(&dir).unwrap();
        let source = Arc::new(Source::new(&world, generator).unwrap());
        fs::create_dir_all(&source.folder).unwrap();
        Self { dir, source }
    }

    fn region(&self) -> PathBuf {
        self.source.folder.join("r.0.0.mca")
    }

    /// A chunk with a stone block at the bottom of (0, 0), as this server writes it.
    fn chunk(&self, pos: ChunkPos) -> Compound {
        let mut chunk = self.source.generate(pos).chunk;
        chunk.set_block(0, MIN_Y, 0, Block::STONE.default_state());
        let light = flat_light();
        let dimension = Dimension {
            min_y: MIN_Y,
            height: HEIGHT,
            sky_light: true,
            biomes: &WORLDGEN_BIOME.registry,
        };
        SavedChunk::new(chunk, light).write(&dimension)
    }

    fn store(&self, pos: ChunkPos, nbt: &[u8]) {
        let mut regions = RegionStorage::new(&self.source.folder, Compression::Deflate, false);
        regions.write(pos, nbt).unwrap();
        regions.close().unwrap();
    }

    fn store_chunk(&self, pos: ChunkPos, root: &Compound) {
        let mut nbt = Vec::new();
        write_named(root, &mut nbt);
        self.store(pos, &nbt);
    }

    fn load(&self, pos: ChunkPos) -> Loading {
        self.source.load(&mut self.source.regions(), pos)
    }

    /// The names of the region folder, and the bytes of its files.
    fn files(&self) -> Vec<(String, Vec<u8>)> {
        let entries = fs::read_dir(&self.source.folder).unwrap();
        let mut files: Vec<_> = entries
            .map(|entry| {
                let entry = entry.unwrap();
                let name = entry.file_name().into_string().unwrap();
                (name, fs::read(entry.path()).unwrap_or_default())
            })
            .collect();
        files.sort();
        files
    }

    fn copies(&self) -> Vec<Vec<u8>> {
        let copy = |(name, data): (String, Vec<u8>)| name.contains(".corrupted_").then_some(data);
        self.files().into_iter().filter_map(copy).collect()
    }

    fn is_stored(&self, loaded: &LoadedChunk) -> bool {
        loaded.chunk.block(0, MIN_Y, 0) == Block::STONE.default_state()
    }
}

#[test]
fn a_stored_chunk_is_read_and_an_absent_one_generated() {
    let flat = Flat::new("chunks-stored");
    let absent = flat.load(SPAWN).unwrap();
    assert!(!flat.is_stored(&absent) && flat.files().is_empty());
    flat.store_chunk(SPAWN, &flat.chunk(SPAWN));
    let before = flat.files();
    assert!(flat.is_stored(&flat.load(SPAWN).unwrap()));
    // Its neighbour in the same file is not stored.
    let other = ChunkPos { x: 2, z: 2 };
    assert!(!flat.is_stored(&flat.load(other).unwrap()));
    assert_eq!(flat.files(), before);
}

#[test]
fn a_chunk_without_terrain_is_generated_without_a_copy() {
    let flat = Flat::new("chunks-proto");
    let mut root = without(&flat.chunk(SPAWN), &["sections", "Heightmaps"]);
    root.insert("status", Tag::String("minecraft:structure_starts".into()));
    assert!(!flat.is_stored(&flat.load(SPAWN).unwrap()));
    assert_eq!(flat.copies(), Vec::<Vec<u8>>::new());
}

/// Every kind of proven corruption: the files are copied once, and the chunk generated.
#[test]
fn a_corrupt_chunk_is_copied_then_generated() {
    let broken_nbt = |flat: &Flat| flat.store(SPAWN, b"\x0a\x00\x00\x07");
    let no_status = |flat: &Flat| {
        flat.store_chunk(SPAWN, &without(&flat.chunk(SPAWN), &["status"]));
    };
    let broken_stream = |flat: &Flat| {
        flat.store_chunk(SPAWN, &flat.chunk(SPAWN));
        let mut data = fs::read(flat.region()).unwrap();
        // The first byte of the zlib stream, after the two header sectors.
        data[8192 + 5] ^= 0xff;
        fs::write(flat.region(), data).unwrap();
    };
    // The file ends before the sector of the chunk: vanilla takes it as absent.
    let cut_before = |flat: &Flat| {
        flat.store_chunk(SPAWN, &flat.chunk(SPAWN));
        let data = fs::read(flat.region()).unwrap();
        fs::write(flat.region(), &data[..6000]).unwrap();
    };
    let cut_within = |flat: &Flat| {
        flat.store_chunk(SPAWN, &flat.chunk(SPAWN));
        let data = fs::read(flat.region()).unwrap();
        fs::write(flat.region(), &data[..8192 + 20]).unwrap();
    };
    let cases: [&dyn Fn(&Flat); 5] = [
        &broken_nbt,
        &no_status,
        &broken_stream,
        &cut_before,
        &cut_within,
    ];
    for (i, damage) in cases.into_iter().enumerate() {
        let flat = Flat::new(&format!("chunks-corrupt-{i}"));
        damage(&flat);
        let data = fs::read(flat.region()).unwrap();
        assert!(!flat.is_stored(&flat.load(SPAWN).unwrap()), "{i}");
        assert!(!flat.is_stored(&flat.load(SPAWN).unwrap()), "{i}");
        assert_eq!(flat.copies(), std::slice::from_ref(&data), "{i}");
        assert_eq!(fs::read(flat.region()).unwrap(), data, "{i}");
    }
}

#[test]
fn a_corrupt_chunk_whose_file_cannot_be_copied_is_not_replaced() {
    let flat = Flat::new("chunks-no-copy");
    flat.store(SPAWN, b"\x0a\x00\x00\x07");
    // A folder where the copy would be written under its unfinished name.
    let modified = fs::metadata(flat.region()).unwrap().modified().unwrap();
    let stamp = modified.duration_since(UNIX_EPOCH).unwrap().as_millis();
    let unfinished = format!("r.0.0.mca.corrupted_{stamp}.tmp");
    fs::create_dir(flat.source.folder.join(unfinished)).unwrap();
    let reason = flat.load(SPAWN).unwrap_err();
    assert!(reason.contains("cannot be copied"), "{reason}");
}

/// `reportChunkLoadFailure`: a chunk which cannot be read asks about the disk.
#[test]
fn a_chunk_which_cannot_be_read_asks_about_the_disk() {
    let corrupt = |flat: &Flat| flat.store(SPAWN, b"\x0a\x00\x00\x07");
    // Left untouched: another version of the game.
    let unreadable = |flat: &Flat| {
        let mut root = flat.chunk(SPAWN);
        root.insert("DataVersion", Tag::Int(1));
        flat.store_chunk(SPAWN, &root);
    };
    let cases: [&dyn Fn(&Flat); 2] = [&corrupt, &unreadable];
    for (i, damage) in cases.into_iter().enumerate() {
        let flat = Flat::new(&format!("chunks-low-disk-{i}"));
        flat.source.disk.left.store(0, Ordering::Relaxed);
        drop(flat.load(ChunkPos { x: 3, z: 2 }));
        assert_eq!(flat.source.disk.take_warnings(), 0, "{i}");
        damage(&flat);
        drop(flat.load(SPAWN));
        assert_eq!(flat.source.disk.take_warnings(), 1, "{i}");
    }
}

/// `reportMisplacedChunk`: a chunk which says it is elsewhere is taken, and reported.
#[test]
fn a_misplaced_chunk_is_reported() {
    let flat = Flat::new("chunks-misplaced");
    flat.source.disk.report_in(&flat.dir);
    flat.store_chunk(SPAWN, &flat.chunk(SPAWN));
    drop(flat.load(SPAWN));
    assert!(crate::disk::reports(&flat.dir).is_empty());
    let mut root = flat.chunk(SPAWN);
    root.insert("xPos", Tag::Int(SPAWN.x + 9));
    flat.store_chunk(SPAWN, &root);
    drop(flat.load(SPAWN));
    let [report] = <[_; 1]>::try_from(crate::disk::reports(&flat.dir)).unwrap();
    for part in [
        "Description: Chunk found in invalid location",
        &format!("Stored Position: [{}, {}]", SPAWN.x + 9, SPAWN.z),
        &format!("Position: [{}, {}]", SPAWN.x, SPAWN.z),
        "Storage: chunk",
    ] {
        assert!(report.contains(part), "{part}: {report}");
    }
}

/// Vanilla converts another version: nothing to report, at any load.
#[test]
fn a_chunk_of_another_version_is_not_reported() {
    let flat = Flat::new("chunks-version");
    flat.source.disk.report_in(&flat.dir);
    let mut root = flat.chunk(SPAWN);
    root.insert("DataVersion", Tag::Int(1));
    flat.store_chunk(SPAWN, &root);
    assert!(flat.source.load(&mut flat.source.regions(), SPAWN).is_err());
    assert!(crate::disk::reports(&flat.dir).is_empty());
}

#[test]
fn a_corrupt_external_chunk_is_copied_with_its_mcc() {
    let flat = Flat::new("chunks-mcc");
    flat.store_chunk(SPAWN, &flat.chunk(SPAWN));
    let mut data = fs::read(flat.region()).unwrap();
    let i = (SPAWN.x + SPAWN.z * 32) as usize * 4;
    let start = (u32::from_be_bytes(data[i..i + 4].try_into().unwrap()) >> 8) as usize * 4096;
    data[start + 4] = 0x82;
    fs::write(flat.region(), &data).unwrap();
    fs::write(flat.source.folder.join("c.1.2.mcc"), b"garbage").unwrap();
    assert!(!flat.is_stored(&flat.load(SPAWN).unwrap()));
    assert!(
        flat.copies().iter().any(|c| c == b"garbage"),
        "no copy of the .mcc"
    );
}

#[test]
fn a_copy_is_never_written_over() {
    let flat = Flat::new("chunks-copy-once");
    flat.store(SPAWN, b"\x0a\x00\x00\x07");
    flat.load(SPAWN).unwrap();
    let copy = flat.files().into_iter().map(|(name, _)| name);
    let copy = copy.filter(|name| name.contains(".corrupted_"));
    let copy = flat.source.folder.join(copy.collect::<Vec<_>>().concat());
    fs::write(&copy, b"mark").unwrap();
    flat.load(SPAWN).unwrap();
    flat.load(SPAWN).unwrap();
    // What differs gets a copy of its own.
    let data = fs::read(flat.region()).unwrap();
    assert_eq!(flat.copies(), [b"mark".to_vec(), data]);
}

/// Several threads on the same corrupt chunk: all generate it, and one whole copy is left.
#[test]
fn a_corrupt_chunk_is_copied_once_by_threads_together() {
    let flat = Flat::new("chunks-together");
    flat.store(SPAWN, b"\x0a\x00\x00\x07");
    let data = fs::read(flat.region()).unwrap();
    for _ in 0..50 {
        thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| assert!(flat.load(SPAWN).is_ok()));
            }
        });
        assert_eq!(flat.copies(), std::slice::from_ref(&data));
        assert_eq!(flat.files().len(), 2);
        for (name, _) in flat.files() {
            if name.contains(".corrupted_") {
                fs::remove_file(flat.source.folder.join(name)).unwrap();
            }
        }
    }
}

/// Nothing of the region files is opened for writing: one which cannot be written is read.
#[test]
fn a_read_only_region_file_is_read() {
    let flat = Flat::new("chunks-read-only");
    flat.store_chunk(SPAWN, &flat.chunk(SPAWN));
    let writable = fs::metadata(flat.region()).unwrap().permissions();
    let mut read_only = writable.clone();
    read_only.set_readonly(true);
    fs::set_permissions(flat.region(), read_only).unwrap();
    let loaded = flat.load(SPAWN);
    fs::set_permissions(flat.region(), writable).unwrap();
    assert!(flat.is_stored(&loaded.unwrap()));
}

#[test]
fn another_version_is_neither_generated_nor_touched() {
    let flat = Flat::new("chunks-version-report");
    let mut root = flat.chunk(SPAWN);
    root.insert("DataVersion", Tag::Int(1));
    flat.store_chunk(SPAWN, &root);
    let before = flat.files();
    let reason = flat.load(SPAWN).unwrap_err();
    assert!(reason.contains("version"), "{reason}");
    assert_eq!(flat.files(), before);
}

#[test]
fn a_file_the_system_refuses_is_neither_generated_nor_touched() {
    let flat = Flat::new("chunks-refused");
    flat.store_chunk(SPAWN, &flat.chunk(SPAWN));
    let before = flat.files();
    #[cfg(windows)]
    let held = {
        use std::os::windows::fs::OpenOptionsExt;
        let mut options = fs::OpenOptions::new();
        options
            .read(true)
            .share_mode(0)
            .open(flat.region())
            .unwrap()
    };
    #[cfg(unix)]
    let held = {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(flat.region(), fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads it all the same: nothing to test then.
        if fs::File::open(flat.region()).is_ok() {
            return;
        }
        fs::Permissions::from_mode(0o644)
    };
    assert!(flat.load(SPAWN).is_err());
    #[cfg(windows)]
    drop(held);
    #[cfg(unix)]
    fs::set_permissions(flat.region(), held).unwrap();
    assert_eq!(flat.files(), before);
    // Readable again, it is read.
    assert!(flat.is_stored(&flat.load(SPAWN).unwrap()));
}

/// The loader gives the light of the file as it is, and says whether it is that of the blocks:
/// the light thread keeps it or computes it again.
#[test]
fn stored_light_is_given_as_it_is() {
    let flat = Flat::new("chunks-light");
    let mut root = flat.chunk(SPAWN);
    flat.store_chunk(SPAWN, &root);
    let loaded = flat.load(SPAWN).unwrap();
    // A layer of one level is read back without an array, as it was. The block layers of zeros
    // are not in the file.
    let mut expected = flat_light();
    let dark = SectionLight::Uniform(0);
    for layer in expected.block.iter_mut().filter(|layer| **layer == dark) {
        *layer = SectionLight::Absent;
    }
    assert_eq!(*loaded.light, expected);
    assert!(loaded.saved().unwrap().light_is_correct());
    root.insert("isLightOn", Tag::Byte(0));
    flat.store_chunk(SPAWN, &root);
    assert!(
        !flat
            .load(SPAWN)
            .unwrap()
            .saved()
            .unwrap()
            .light_is_correct()
    );
    // What is generated has no light at all.
    let generated = flat.load(ChunkPos { x: 2, z: 2 }).unwrap();
    assert_eq!(*generated.light, ChunkLight::absent(24));
}

fn at(x: i32, z: i32) -> ChunkPos {
    ChunkPos { x, z }
}

#[test]
fn the_queue_gives_the_nearest_first_and_follows_the_centers() {
    let (sender, commands) = mpsc::channel();
    let mut queue = Queue::new(commands);
    let wanted = [at(9, 0), at(0, 1), at(5, 5), at(0, 0), at(-2, 0)];
    let changes = wanted.map(|pos| (pos, Some(0))).to_vec();
    sender.send((changes, Some(vec![at(0, 0)]))).unwrap();
    assert_eq!(queue.next(), Some((at(0, 0), 0)));
    assert_eq!(queue.next(), Some((at(0, 1), 0)));
    // The player went far: what is near it now comes first, and what was dropped never.
    let changes = vec![(at(-2, 0), None), (at(8, 1), Some(0))];
    sender.send((changes, Some(vec![at(8, 0)]))).unwrap();
    assert_eq!(queue.next(), Some((at(8, 1), 0)));
    assert_eq!(queue.next(), Some((at(9, 0), 0)));
    // With two players, each is served.
    let centers = Some(vec![at(5, 6), at(100, 0)]);
    sender.send((vec![(at(99, 0), Some(0))], centers)).unwrap();
    assert_eq!(queue.next(), Some((at(5, 5), 0)));
    assert_eq!(queue.next(), Some((at(99, 0), 0)));
    // A move alone, with nothing new, is enough to change the order.
    let changes = [at(20, 0), at(30, 0), at(80, 0)].map(|pos| (pos, Some(0)));
    sender
        .send((changes.to_vec(), Some(vec![at(0, 0)])))
        .unwrap();
    assert_eq!(queue.next(), Some((at(20, 0), 0)));
    sender.send((Vec::new(), Some(vec![at(90, 0)]))).unwrap();
    assert_eq!(queue.next(), Some((at(80, 0), 0)));
    // Closed, whatever still waits.
    sender.send((vec![(at(1, 1), Some(0))], None)).unwrap();
    drop(sender);
    assert_eq!(queue.next(), None);
}

/// A drop which follows a sort, with nothing else to sort again.
#[test]
fn a_chunk_dropped_after_the_sort_is_skipped() {
    let (sender, commands) = mpsc::channel();
    let mut queue = Queue::new(commands);
    let changes = [at(0, 0), at(1, 0), at(2, 0)].map(|pos| (pos, Some(0)));
    sender
        .send((changes.to_vec(), Some(vec![at(0, 0)])))
        .unwrap();
    assert_eq!(queue.next(), Some((at(0, 0), 0)));
    sender.send((vec![(at(1, 0), None)], None)).unwrap();
    assert_eq!(queue.next(), Some((at(2, 0), 0)));
    sender.send((vec![(at(1, 0), Some(0))], None)).unwrap();
    assert_eq!(queue.next(), Some((at(1, 0), 0)));
}

#[test]
fn workers_load_what_is_asked_and_stop_with_work_left() {
    let flat = Flat::new("chunks-workers");
    flat.store_chunk(SPAWN, &flat.chunk(SPAWN));
    let mut loader = Loader::start(&flat.source).unwrap();
    loader.request(vec![(SPAWN, true)], vec![SPAWN]);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let (pos, loading) = loop {
        if let Some(arrived) = loader.arrived().next() {
            break arrived;
        }
        assert!(std::time::Instant::now() < deadline);
        thread::yield_now();
    };
    assert_eq!(pos, SPAWN);
    assert!(flat.is_stored(&loading.unwrap()));
    let many = (0..100_000).map(|x| (at(x, 0), true)).collect();
    loader.request(many, vec![SPAWN]);
    loader.close();
}

/// What answers a request given up, then made again, was read before the chunk was let go.
#[test]
fn only_the_latest_request_of_a_chunk_is_answered() {
    let flat = Flat::new("chunks-stale");
    let (mut loader, _received, answers) = Loader::scripted();
    for wanted in [true, false, true] {
        loader.request(vec![(SPAWN, wanted)], Vec::new());
    }
    let chunk = Arc::new(flat.source.generate(SPAWN));
    answers.send((SPAWN, 1, Ok(chunk.clone()))).unwrap();
    assert_eq!(loader.arrived().count(), 0);
    answers.send((SPAWN, 2, Ok(chunk.clone()))).unwrap();
    answers.send((SPAWN, 2, Ok(chunk))).unwrap();
    assert_eq!(loader.arrived().count(), 1);
}

/// The copy of a corrupt file is not told apart by its date alone.
#[test]
fn two_versions_of_a_file_with_the_same_date_are_both_kept() {
    let flat = Flat::new("chunks-same-date");
    flat.store(SPAWN, b"first");
    let date = fs::metadata(flat.region()).unwrap().modified().unwrap();
    flat.load(SPAWN).unwrap();
    flat.store(SPAWN, b"second");
    let region = File::options().write(true).open(flat.region()).unwrap();
    region.set_modified(date).unwrap();
    drop(region);
    flat.load(SPAWN).unwrap();
    flat.load(SPAWN).unwrap();
    assert_eq!(flat.copies().len(), 2);
}

/// The workers and the light thread take any generator; nothing gives them this one yet.
#[test]
fn a_noise_chunk_comes_out_of_the_workers_lit() {
    let dir = test_dir("chunks-noise");
    let world = WorldDir::open(&dir).unwrap();
    let dimensions = crate::generator::dimensions("minecraft:normal", &Json::Null).unwrap();
    let Some(Tag::Compound(overworld)) = dimensions.get("minecraft:overworld") else {
        panic!("no overworld");
    };
    let generator = NoiseGenerator::new(overworld, 1, MIN_Y, HEIGHT).unwrap();
    let source = Arc::new(Source::new(&world, generator).unwrap());
    let mut light = Light::start(&source).unwrap();
    light.request(vec![(SPAWN, true)], vec![SPAWN]);
    // Lit, but not sendable: its neighbours are read, not lit.
    let waited = Instant::now();
    let chunk = loop {
        if let Some(lit) = light.arrived().into_iter().find(|lit| lit.0 == SPAWN) {
            break lit.1.unwrap();
        }
        assert!(waited.elapsed() < Duration::from_secs(60), "no chunk");
        thread::sleep(Duration::from_millis(10));
    };
    let bottom = chunk.chunk.block(0, MIN_Y, 0);
    assert_eq!(bottom, Block::BEDROCK.default_state());
    // Nothing is above the highest section: the sky is at its brightest there.
    assert_eq!(chunk.light.brightness(chunk.chunk.sections().len(), 0), 15);
    assert_eq!(chunk.light.brightness(1, 0), 0);
    light.close();
    let _ = fs::remove_dir_all(dir);
}

/// What `/locate biome` answers is a block of that biome in the chunk as it is generated.
#[test]
fn a_located_biome_is_the_one_the_chunk_is_generated_with() {
    let dimensions = crate::generator::dimensions("minecraft:normal", &Json::Null).unwrap();
    let Some(Tag::Compound(overworld)) = dimensions.get("minecraft:overworld") else {
        panic!("no overworld");
    };
    let generator = NoiseGenerator::new(overworld, 1, MIN_Y, HEIGHT).unwrap();
    let biome_at = |[x, y, z]: [i32; 3]| {
        let pos = ChunkPos {
            x: x >> 4,
            z: z >> 4,
        };
        generator.generate(pos).0.biome(x & 15, y, z & 15)
    };
    // Far from the origin of the world, where a wrong scale would sample elsewhere.
    let origin = [5000, 64, -3000];
    let here = biome_at(origin);
    let elsewhere: Vec<u16> = (0..200).filter(|&biome| biome != here).collect();
    let names = &blazerod_data::synced::WORLDGEN_BIOME.registry.entries;
    let named = |biome: u16| names[usize::from(biome)];
    let (found, biome) = generator.closest_biome(origin, &elsewhere).unwrap();
    assert_ne!(biome, named(here));
    assert_eq!(named(biome_at(found)), biome, "{found:?}");
    assert_eq!(
        generator.closest_biome(origin, &[here]),
        Some((origin, named(here)))
    );
    assert_eq!(generator.closest_biome(origin, &[]), None);
}

#[test]
fn half_the_processors_make_chunks_twelve_at_most() {
    let workers = [1, 2, 4, 8, 20, 24, 32, 128].map(worker_count);
    assert_eq!(workers, [1, 1, 2, 4, 10, 12, 12, 12]);
}

/// A generator which notes what it is told of the chunk at the spawn.
struct Asks {
    flat: FlatGenerator,
    seen: Arc<Mutex<Vec<Option<Compound>>>>,
}

impl Generator for Asks {
    fn generate(&self, pos: ChunkPos) -> (Chunk, Option<Arc<Unfinished>>) {
        (self.flat.generate(pos), None)
    }

    fn generate_beside(
        &self,
        pos: ChunkPos,
        stored: Stored<'_>,
    ) -> (Chunk, Option<Arc<Unfinished>>) {
        self.seen.lock().unwrap().push(stored(SPAWN));
        self.generate(pos)
    }
}

/// What a village of a chunk is asked of: land saved before it has no start.
#[test]
fn a_chunk_made_beside_saved_land_is_told_what_that_land_holds() {
    let flat = Flat::new("chunks-beside");
    let dir = WorldDir::open(&flat.dir).unwrap();
    let plains = WORLDGEN_BIOME.registry.id("minecraft:plains").unwrap();
    let seen = Arc::default();
    let asks = Asks {
        flat: flat_generator(&FlatSettings::default_with(plains)),
        seen: Arc::clone(&seen),
    };
    // Behind an `Arc`, as the generator of a running server is.
    let source = Source::new(&dir, Arc::new(asks)).unwrap();
    let mut reader = source.regions();
    let next = ChunkPos {
        x: SPAWN.x + 1,
        z: SPAWN.z,
    };
    source.load(&mut reader, next).unwrap();
    let mut root = flat.chunk(SPAWN);
    let held = |start: Compound| {
        let mut starts = Compound::new();
        starts.insert("minecraft:village_plains", Tag::Compound(start));
        let mut structures = Compound::new();
        structures.insert("starts", Tag::Compound(starts));
        structures
    };
    let mut start = Compound::new();
    start.insert("ChunkX", Tag::Int(SPAWN.x));
    root.insert("structures", Tag::Compound(held(start)));
    // Its name alone is kept.
    let structures = held(Compound::new());
    flat.store_chunk(SPAWN, &root);
    source.load(&mut source.regions(), next).unwrap();
    assert_eq!(*seen.lock().unwrap(), [None, Some(structures.clone())]);
    // A chunk saved without its terrain is made beside the same land.
    let west = ChunkPos {
        x: SPAWN.x - 1,
        z: SPAWN.z,
    };
    let mut unbuilt = without(&flat.chunk(west), &["sections", "Heightmaps"]);
    unbuilt.insert("status", Tag::String("minecraft:structure_starts".into()));
    flat.store_chunk(west, &unbuilt);
    source.load(&mut source.regions(), west).unwrap();
    assert_eq!(seen.lock().unwrap()[2], Some(structures.clone()));
    // What `/locate` is given answers the same.
    let source = Arc::new(source);
    let stored = source.stored_structures();
    assert_eq!(stored(SPAWN), Some(structures));
    assert_eq!(stored(next), None);
    // Read once, whoever asks and however often; what is not saved is asked again.
    assert_eq!(source.checks.load(Ordering::SeqCst), 1);
    flat.store_chunk(next, &flat.chunk(next));
    assert!(source.stored_structures()(next).is_some());
    assert_eq!(source.checks.load(Ordering::SeqCst), 2);
    // What is kept is bounded: once full it is emptied.
    let far = |x| ChunkPos { x, z: 1000 };
    let full = (0..super::CHECKED as i32).map(|x| (far(x), Compound::new()));
    *source.checked() = full.collect();
    assert!(source.stored_structures()(next).is_some());
    assert_eq!(source.checked().len(), 1);
}
