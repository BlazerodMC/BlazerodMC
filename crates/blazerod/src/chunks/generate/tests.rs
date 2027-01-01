use std::fs;
use std::time::Duration;

use blazerod_data::{Block, BlockState, ChunkStatus};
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
    noise_of(SEED)
}

fn noise_of(seed: i64) -> Arc<NoiseGenerator> {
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
    Arc::new(NoiseGenerator::new(&stem, seed, MIN_Y, HEIGHT).unwrap())
}

fn nether_of(seed: i64) -> Arc<NoiseGenerator> {
    let text = |text: &str| Tag::String(text.into());
    let source = compound([
        ("type", text("minecraft:multi_noise")),
        ("preset", text("minecraft:nether")),
    ]);
    let generator = compound([
        ("type", text("minecraft:noise")),
        ("settings", text("minecraft:nether")),
        ("biome_source", Tag::Compound(source)),
    ]);
    let stem = compound([
        ("type", text("minecraft:the_nether")),
        ("generator", Tag::Compound(generator)),
    ]);
    Arc::new(NoiseGenerator::new(&stem, seed, 0, 256).unwrap())
}

/// A server's chunks, without the server: a source, its writer and its generation.
struct Server {
    source: Arc<Source>,
    saver: Saver,
}

impl Server {
    fn start(dir: &std::path::Path, workers: usize) -> Self {
        Self::with(noise(), dir, workers)
    }

    fn with(noise: Arc<NoiseGenerator>, dir: &std::path::Path, workers: usize) -> Self {
        Self::of("minecraft:overworld", noise, dir, workers)
    }

    /// The chunks of one dimension.
    fn of(
        dimension: &str,
        noise: Arc<NoiseGenerator>,
        dir: &std::path::Path,
        workers: usize,
    ) -> Self {
        let world = WorldDir::open(dir).unwrap();
        let disk = Arc::new(super::super::Disk::new(world.root().to_owned()));
        let source = Source::of_dimension(&world, dimension, noise.clone(), disk);
        let source = Arc::new(source.unwrap());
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
        let shape = &self.source.dimension;
        let (min_y, height) = (shape.min_y, i32::from(shape.height));
        let blocks = |pos: &ChunkPos| {
            let chunk = &got[pos].chunk;
            let block = |i: i32| {
                let [x, z, y] = [i & 15, i >> 4 & 15, i >> 8];
                let y = y + min_y;
                chunk.block(pos.x * 16 + x, y, pos.z * 16 + z).id()
            };
            (0..16 * 16 * height).map(block).collect()
        };
        positions.iter().map(blocks).collect()
    }

    /// The chunk its file holds.
    fn saved(&self, pos: ChunkPos) -> Option<SavedChunk> {
        let mut regions = self.source.regions();
        let nbt = regions.regions.read(pos).unwrap()?;
        Some(super::super::decode(&nbt, pos, &self.source.dimension).unwrap())
    }

    fn status(&self, pos: ChunkPos) -> Option<ChunkStatus> {
        Some(self.saved(pos)?.status)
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
        let dir = test_dir("generate-whole");
        let server = Server::start(&dir, 3);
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

/// A world whose seed puts a swamp hut and a desert pyramid near its spawn: the chunks
/// they start in.
const STRUCTURES_SEED: i64 = 7531;
const HUT: ChunkPos = ChunkPos { x: 6, z: -18 };
const PYRAMID: ChunkPos = ChunkPos { x: -30, z: 19 };

fn child<'a>(compound: &'a Compound, key: &str) -> &'a Compound {
    match compound.get(key) {
        Some(Tag::Compound(found)) => found,
        other => panic!("{key}: {other:?}"),
    }
}

/// The piece of the start which a chunk's file holds for a structure.
fn piece<'a>(saved: &'a SavedChunk, name: &str) -> &'a Compound {
    let start = child(child(saved.structures().unwrap(), "starts"), name);
    match start.get("Children") {
        Some(Tag::List(pieces)) => match &pieces[..] {
            [Tag::Compound(piece)] => piece,
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

/// The chests of the pyramid: east, south and the seed of their loot, as vanilla 26.4.1's
/// own classes give them for this seed (`Structure.generate`, then `placeInChunk` with
/// the feature seed of `ChunkGenerator.applyBiomeDecoration`). All four are in the chunk
/// of the start: they depend on its decoration seed, the step and the place of the
/// pyramid in it.
const CHESTS: [(i32, i32, i64); 4] = [
    (-472, 314, -1_274_487_290_655_817_866),
    (-470, 312, -8_329_814_654_830_982_662),
    (-470, 316, -7_224_807_759_323_898_149),
    (-468, 314, -7_919_307_117_322_378_994),
];

/// A block entity of a chunk's file which holds a loot table.
#[derive(Debug)]
struct Loot {
    id: String,
    table: String,
    pos: [i32; 3],
    seed: i64,
}

fn loot(saved: &SavedChunk) -> Vec<Loot> {
    let text = |tag: Option<&Tag>| match tag {
        Some(Tag::String(text)) => text.to_string_lossy(),
        other => panic!("{other:?}"),
    };
    let held = saved.block_entities();
    let held = held.filter(|entity| entity.get("LootTable").is_some());
    held.map(|entity| {
        let pos = ["x", "y", "z"].map(|axis| match entity.get(axis) {
            Some(&Tag::Int(at)) => at,
            other => panic!("{axis}: {other:?}"),
        });
        let Some(&Tag::Long(seed)) = entity.get("LootTableSeed") else {
            panic!("no seed");
        };
        Loot {
            id: text(entity.get("id")),
            table: text(entity.get("LootTable")),
            pos,
            seed,
        }
    })
    .collect()
}

/// The decorated sandstone and the terracotta of each of the four chunks of the pyramid,
/// by its offset from the start: their number and a digest of their place, the height
/// counted from the lowest block of the piece, and state. From vanilla 26.4.1's own
/// classes placing the same start.
const PARTS: [([i32; 2], usize, u64); 4] = [
    ([0, 0], 263, 0xd669_598e_70e3_0b21),
    ([1, 0], 97, 0xfef9_952b_fd66_f6ad),
    ([0, 1], 14, 0x8d45_e266_fecb_7ac5),
    ([1, 1], 13, 0x2314_693d_f6ed_3b9a),
];

/// Those blocks of a chunk, as [`PARTS`] counts them.
fn decorated(saved: &SavedChunk, low: i32) -> (usize, u64) {
    let chunk = saved.chunk();
    let pos = chunk.pos();
    let kinds = [
        "cut_sandstone",
        "chiseled_sandstone",
        "sandstone_stairs",
        "sandstone_slab",
        "orange_terracotta",
        "blue_terracotta",
    ];
    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    let mut number = 0;
    for i in 0..16 * 16 * i32::from(HEIGHT) {
        let [x, z, y] = [
            pos.x * 16 + (i & 15),
            pos.z * 16 + (i >> 4 & 15),
            (i >> 8) + MIN_Y,
        ];
        let state = chunk.block(x, y, z);
        if !kinds.contains(&state.block().name().trim_start_matches("minecraft:")) {
            continue;
        }
        for value in [x, y - low, z, i32::from(state.id())] {
            digest = (digest ^ i64::from(value) as u64).wrapping_mul(0x100_0000_01b3);
        }
        number += 1;
    }
    (number, digest)
}

fn count(saved: &SavedChunk, block: Block) -> usize {
    let chunk = saved.chunk();
    let pos = chunk.pos();
    (0..16 * 16 * i32::from(HEIGHT))
        .filter(|i| {
            let [x, z, y] = [i & 15, i >> 4 & 15, i >> 8];
            chunk
                .block(pos.x * 16 + x, y + MIN_Y, pos.z * 16 + z)
                .block()
                == block
        })
        .count()
}

/// The structures of a new world, their chunks decorated in two runs: the first one
/// reaches the pyramid through a chunk which its start is not in, and what that one found
/// is in the file of the start, so that the second goes on at the same height.
#[test]
fn a_new_world_has_its_structures() {
    let at = |dx: i32, dz: i32| ChunkPos {
        x: PYRAMID.x + dx,
        z: PYRAMID.z + dz,
    };
    let dir = test_dir("generate-structures");
    let noise = noise_of(STRUCTURES_SEED);
    let start = |server: &Server| server.saved(PYRAMID).unwrap();
    let height = |saved: &SavedChunk| {
        let piece = piece(saved, "minecraft:desert_pyramid");
        match piece.get("HPos") {
            Some(&Tag::Int(height)) => height,
            other => panic!("{other:?}"),
        }
    };

    // Decorates the south-east part of the pyramid, not the chunk it starts in.
    let server = Server::with(noise.clone(), &dir, 3);
    server.blocks(&[at(2, 2)]);
    server.close();
    let server = Server::with(noise.clone(), &dir, 1);
    let found = height(&start(&server));
    assert!(found >= 0, "not kept: {found}");
    assert_eq!(server.status(at(1, 1)), Some(ChunkStatus::FEATURES));
    assert_ne!(server.status(at(0, 0)), Some(ChunkStatus::FEATURES));

    let parts = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
    let mut asked = parts.to_vec();
    asked.push(HUT);
    server.blocks(&asked);
    server.close();

    let server = Server::with(noise, &dir, 1);
    assert_eq!(height(&start(&server)), found);
    let piece = piece(&start(&server), "minecraft:desert_pyramid").clone();
    for chest in 0..4 {
        let key = format!("hasPlacedChest{chest}");
        assert_eq!(piece.get(key.as_str()), Some(&Tag::Byte(1)), "{key}");
    }
    let saved = parts.map(|pos| server.saved(pos).unwrap());
    let low = match piece.get("BB") {
        Some(Tag::IntArray(bounds)) => bounds[1],
        other => panic!("{other:?}"),
    };
    for ([dx, dz], number, digest) in PARTS {
        let chunk = server.saved(at(dx, dz)).unwrap();
        assert_eq!(decorated(&chunk, low), (number, digest), "{dx} {dz}");
    }
    let packed = i64::from(PYRAMID.x as u32) | i64::from(PYRAMID.z) << 32;
    for chunk in &saved {
        let references = child(chunk.structures().unwrap(), "References");
        assert_eq!(
            references.get("minecraft:desert_pyramid"),
            Some(&Tag::LongArray(vec![packed]))
        );
    }
    let tnt: usize = saved.iter().map(|chunk| count(chunk, Block::TNT)).sum();
    assert_eq!(tnt, 9);
    let held: Vec<_> = saved.iter().flat_map(loot).collect();
    let chests: Vec<_> = held.iter().filter(|e| e.id == "minecraft:chest").collect();
    let mut found: Vec<_> = chests
        .iter()
        .map(|c| (c.pos[0], c.pos[2], c.seed))
        .collect();
    found.sort_unstable();
    assert_eq!(found, CHESTS);
    let table = "minecraft:chests/desert_pyramid";
    // At one height, whichever run wrote them.
    assert!(
        chests
            .iter()
            .all(|c| c.table == table && c.pos[1] == chests[0].pos[1])
    );
    let sands = held.iter().filter(|e| e.id == "minecraft:brushable_block");
    let table = "minecraft:archaeology/desert_pyramid";
    assert!(sands.clone().count() >= 5 && sands.clone().all(|e| e.table == table));

    let hut = server.saved(HUT).unwrap();
    assert!(count(&hut, Block::SPRUCE_PLANKS) > 20);
    assert_eq!(count(&hut, Block::CAULDRON), 1);
    self::piece(&hut, "minecraft:swamp_hut");
    server.close();
}

/// A buried treasure of a new world: its chest under the sand of the beach, with the loot
/// seed which vanilla 26.4.1's own classes give it for this seed. A trial chamber lies
/// under it: vanilla's chunk has the chest of its entrance too, and no other.
#[test]
fn a_new_world_has_its_buried_treasure() {
    let chunk = ChunkPos { x: 7, z: 3 };
    let dir = test_dir("generate-treasure");
    let noise = noise_of(STRUCTURES_SEED);
    let server = Server::with(noise.clone(), &dir, 3);
    server.blocks(&[chunk]);
    server.close();
    let server = Server::with(noise, &dir, 1);
    let held = loot(&server.saved(chunk).unwrap());
    let (chambers, treasure): (Vec<_>, Vec<_>) = held
        .iter()
        .partition(|chest| chest.table.starts_with("minecraft:chests/trial_chambers/"));
    let [entrance] = &chambers[..] else {
        panic!("{held:?}");
    };
    assert_eq!(entrance.pos, [127, -14, 49]);
    assert_eq!(entrance.seed, 6_096_284_081_924_017_388);
    let [chest] = &treasure[..] else {
        panic!("{held:?}");
    };
    assert_eq!(chest.id, "minecraft:chest");
    assert_eq!(chest.table, "minecraft:chests/buried_treasure");
    assert_eq!(chest.pos, [121, 58, 57]);
    assert_eq!(chest.seed, -3_548_323_274_186_382_503);
    server.close();
}

/// The suspicious gravel of the trail ruins which start in the chunk [-9, -22] of a new
/// world: its places, loot tables and seeds as the chunk a 26.4.1 server saved has them.
#[test]
fn a_new_world_has_the_suspicious_gravel_of_its_trail_ruins() {
    let chunk = ChunkPos { x: -9, z: -22 };
    let dir = test_dir("generate-trail-ruins");
    let noise = noise_of(899);
    let server = Server::with(noise.clone(), &dir, 3);
    server.blocks(&[chunk]);
    server.close();
    let server = Server::with(noise, &dir, 1);
    let held = loot(&server.saved(chunk).unwrap());
    let mut found: Vec<_> = held
        .iter()
        .filter(|one| one.table.starts_with("minecraft:archaeology/"))
        .map(|one| (one.pos, one.table.as_str(), one.seed))
        .collect();
    found.sort_unstable();
    let common = "minecraft:archaeology/trail_ruins_common";
    let rare = "minecraft:archaeology/trail_ruins_rare";
    let vanillas = [
        ([-140, 54, -348], common, -4_710_840_658_559_288_170),
        ([-139, 53, -351], rare, -6_352_475_520_511_812_934),
        ([-139, 53, -350], common, -5_341_767_182_105_233_955),
        ([-138, 54, -352], common, 3_926_665_750_681_529_107),
        ([-138, 55, -350], rare, 7_892_035_869_024_787_674),
        ([-136, 54, -349], common, -4_103_199_180_379_745_824),
    ];
    assert_eq!(found, vanillas);
    server.close();
}

/// The banners of the watchtower vanilla 26.4.1 locates at 96, 3168 in seed 899 are
/// saved with the name and the rarity which make them ominous, as their template has them.
#[test]
fn a_new_world_has_the_ominous_banners_of_its_outposts() {
    let chunk = ChunkPos { x: 5, z: 197 };
    let dir = test_dir("generate-outpost");
    let noise = noise_of(899);
    let server = Server::with(noise.clone(), &dir, 3);
    server.blocks(&[chunk]);
    server.close();
    let server = Server::with(noise, &dir, 1);
    let saved = server.saved(chunk).unwrap();
    let banner = saved.block_entity(81, 82, 3158).expect("a banner");
    let Some(Tag::Compound(components)) = banner.get("components") else {
        panic!("{banner:?}");
    };
    let rarity = components.get("minecraft:rarity");
    assert_eq!(rarity, Some(&Tag::String("uncommon".into())));
    let Some(Tag::Compound(name)) = components.get("minecraft:item_name") else {
        panic!("{banner:?}");
    };
    let key = "block.minecraft.ominous_banner";
    assert_eq!(name.get("translate"), Some(&Tag::String(key.into())));
    server.close();
}

/// A wreck of a new world which starts in the chunk [-17, -13] and, turned, reaches the
/// one west of it: that one is decorated first and alone, sets the height of the wreck in
/// the file of its start, and the second run goes on at the same height.
#[test]
fn a_new_world_has_its_shipwrecks() {
    let start = ChunkPos { x: -17, z: -13 };
    let west = ChunkPos { x: -18, z: -13 };
    // Its ring of decorated chunks ends at the western one.
    let asked = ChunkPos { x: -19, z: -13 };
    let dir = test_dir("generate-shipwreck");
    let noise = noise_of(STRUCTURES_SEED);
    let number = |saved: &SavedChunk, key: &str| {
        let piece = piece(saved, "minecraft:shipwreck");
        match piece.get(key) {
            Some(&Tag::Int(number)) => number,
            Some(&Tag::Byte(number)) => number.into(),
            other => panic!("{key}: {other:?}"),
        }
    };

    let server = Server::with(noise.clone(), &dir, 3);
    server.blocks(&[asked]);
    server.close();
    let server = Server::with(noise.clone(), &dir, 1);
    let saved = server.saved(start).unwrap();
    assert_eq!(number(&saved, "height_adjusted"), 1);
    let height = number(&saved, "TPY");
    assert_ne!(server.status(start), Some(ChunkStatus::FEATURES));
    assert_eq!(server.status(west), Some(ChunkStatus::FEATURES));
    server.blocks(&[start]);
    server.close();

    let server = Server::with(noise, &dir, 1);
    assert_eq!(number(&server.saved(start).unwrap(), "TPY"), height);
    let saved = [west, start].map(|pos| server.saved(pos).unwrap());
    let held: Vec<_> = saved.iter().flat_map(loot).collect();
    let chests: Vec<_> = held
        .iter()
        .filter(|held| held.table.starts_with("minecraft:chests/shipwreck_"))
        .collect();
    assert!(!chests.is_empty(), "{held:?}");
    // The hull is some blocks high over the height of the piece, in both chunks.
    for chunk in &saved {
        let pos = chunk.chunk().pos();
        let wood = (0..16 * 16 * 9).filter(|i| {
            let [x, z, y] = [i & 15, i >> 4 & 15, i >> 8];
            let state = chunk
                .chunk()
                .block(pos.x * 16 + x, height + y, pos.z * 16 + z);
            let name = state.block().name();
            ["_planks", "_log", "_stairs", "_slab"]
                .iter()
                .any(|part| name.ends_with(part))
        });
        assert!(wood.count() > 10, "{pos:?}");
    }
    // A stair of the western half is as its neighbours make it, not as its file has it
    // (`outer_right`). Whether it holds water depends on the order of the chunks.
    let dry = |state: BlockState| state.with_property("waterlogged", "false").unwrap();
    let stair = [("facing", "south"), ("half", "top"), ("shape", "straight")];
    let stair = stair.iter().fold(
        Block::OAK_STAIRS.default_state(),
        |state, &(name, value)| state.with_property(name, value).unwrap(),
    );
    assert_eq!(dry(saved[0].chunk().block(-274, 45, -193)), dry(stair));
    server.close();
}

#[test]
fn a_new_world_has_its_ocean_ruins() {
    let dir = test_dir("generate-ocean-ruins");
    let noise = noise_of(STRUCTURES_SEED);
    // A large cold ruin with its cluster, and a small warm one.
    let [cold, warm] = [ChunkPos { x: 8, z: -52 }, ChunkPos { x: -16, z: 7 }];
    let around: Vec<ChunkPos> = (0..25)
        .map(|i| ChunkPos {
            x: cold.x - 2 + i % 5,
            z: cold.z - 2 + i / 5,
        })
        .collect();
    let server = Server::with(noise.clone(), &dir, 3);
    server.blocks(&around);
    server.blocks(&[warm]);
    server.close();

    let server = Server::with(noise, &dir, 1);
    let pieces = |pos: ChunkPos, name: &str| {
        let saved = server.saved(pos).unwrap();
        let start = child(child(saved.structures().unwrap(), "starts"), name);
        match start.get("Children") {
            Some(Tag::List(pieces)) => pieces.len(),
            other => panic!("{other:?}"),
        }
    };
    let cluster = pieces(cold, "minecraft:ocean_ruin_cold");
    assert!(cluster > 3, "{cluster}");
    assert_eq!(pieces(warm, "minecraft:ocean_ruin_warm"), 1);
    let held = |chunks: &[ChunkPos], table: &str| -> Vec<String> {
        let saved = chunks.iter().map(|&pos| server.saved(pos).unwrap());
        let held = saved.flat_map(|saved| loot(&saved));
        let held = held.filter(|held| held.table == table);
        held.map(|held| held.id).collect()
    };
    let chests = held(&around, "minecraft:chests/underwater_ruin_small");
    assert!(chests.len() > 3, "{chests:?}");
    assert!(chests.iter().all(|id| id == "minecraft:chest"));
    let big = held(&around, "minecraft:chests/underwater_ruin_big");
    assert!(!big.is_empty());
    let brushed = held(&around, "minecraft:archaeology/ocean_ruin_cold");
    assert!(brushed.len() > 5, "{brushed:?}");
    assert!(brushed.iter().all(|id| id == "minecraft:brushable_block"));
    let sand = held(&[warm], "minecraft:archaeology/ocean_ruin_warm");
    assert_eq!(sand.len(), 5);
    server.close();
}

/// An igloo with a shaft of seven pieces, in the chunk [-216, 169] of a new world: its
/// pieces, the loot of its chest and what its furnace, sign and brewing stand hold.
#[test]
fn a_new_world_has_its_igloos() {
    let dir = test_dir("generate-igloos");
    let noise = noise_of(STRUCTURES_SEED);
    let start = ChunkPos { x: -216, z: 169 };
    // The basement reaches north of the chunk it starts in.
    let around: Vec<ChunkPos> = (0..9)
        .map(|i| ChunkPos {
            x: start.x - 1 + i % 3,
            z: start.z - 1 + i / 3,
        })
        .collect();
    let server = Server::with(noise.clone(), &dir, 3);
    server.blocks(&around);
    server.close();

    let server = Server::with(noise, &dir, 1);
    let first = server.saved(start).unwrap();
    let structures = first.structures().unwrap();
    let igloo = child(child(structures, "starts"), "minecraft:igloo");
    let pieces = compounds(igloo, "Children");
    let templates: Vec<_> = pieces.iter().map(|p| named(p, "Template")).collect();
    assert_eq!(templates.len(), 7, "{templates:?}");
    assert_eq!(templates[0], "minecraft:igloo/bottom");
    assert_eq!(templates[6], "minecraft:igloo/top");

    let saved: Vec<SavedChunk> = around.iter().map(|&p| server.saved(p).unwrap()).collect();
    let chests: Vec<String> = saved
        .iter()
        .flat_map(loot)
        .filter(|held| held.table == "minecraft:chests/igloo_chest")
        .map(|held| held.id)
        .collect();
    assert_eq!(chests, ["minecraft:chest"]);
    let of = |id: &str| -> Vec<&Compound> {
        let held = saved.iter().flat_map(SavedChunk::block_entities);
        held.filter(|held| named(held, "id") == id).collect()
    };
    // In the dome and in the basement.
    assert_eq!(of("minecraft:furnace").len(), 1);
    let [sign] = of("minecraft:sign")[..] else {
        panic!("one sign");
    };
    let lines = child(sign, "front_text");
    assert!(lines.get("messages").is_some());
    let [stand] = of("minecraft:brewing_stand")[..] else {
        panic!("one brewing stand");
    };
    let [potion] = compounds(stand, "Items")[..] else {
        panic!("one potion");
    };
    assert_eq!(named(potion, "id"), "minecraft:splash_potion");
    let contents = child(child(potion, "components"), "minecraft:potion_contents");
    assert_eq!(named(contents, "potion"), "minecraft:weakness");
    let ladders: usize = saved.iter().map(|chunk| count(chunk, Block::LADDER)).sum();
    assert!(ladders > 12, "{ladders}");
    server.close();
}

/// The basement of this igloo begins two blocks north of the chunk it starts in: that
/// chunk is told of the start too, and writes them.
#[test]
fn an_igloo_reaches_the_chunk_north_of_its_start() {
    let dir = test_dir("generate-igloo-north");
    let noise = noise_of(STRUCTURES_SEED);
    let start = ChunkPos { x: -273, z: 168 };
    let north = ChunkPos { x: -273, z: 167 };
    let server = Server::with(noise.clone(), &dir, 3);
    server.blocks(&[north, start]);
    server.close();

    let server = Server::with(noise, &dir, 1);
    let saved = server.saved(north).unwrap();
    let wall = (-4368..=-4362)
        .flat_map(|x| (2686..2688).map(move |z| [x, z]))
        // As high as the ground put it.
        .flat_map(|[x, z]| (-60..90).map(move |y| [x, y, z]))
        .filter(|&[x, y, z]| {
            let name = saved.chunk().block(x, y, z).block().name();
            name.ends_with("stone_bricks")
        })
        .count();
    assert!(wall > 5, "{wall}");
    server.close();
}

/// The fossil of the chunk [-2, -8] of the Nether of seed 899, as a 26.4.1 server saved
/// it: its start, its bones and the dried ghast beside them.
#[test]
fn a_new_nether_has_its_fossils_with_their_dried_ghasts() {
    let dir = test_dir("generate-nether-fossil");
    let chunk = ChunkPos { x: -2, z: -8 };
    let around: Vec<ChunkPos> = (0..9)
        .map(|i| ChunkPos {
            x: chunk.x + i % 3 - 1,
            z: chunk.z + i / 3 - 1,
        })
        .collect();
    let nether = "minecraft:the_nether";
    let server = Server::of(nether, nether_of(899), &dir, 3);
    server.blocks(&around);
    server.close();

    let server = Server::of(nether, nether_of(899), &dir, 1);
    let saved: Vec<_> = around
        .iter()
        .map(|&pos| server.saved(pos).unwrap())
        .collect();
    let piece = piece(&saved[4], "minecraft:nether_fossil");
    let template = Tag::String("minecraft:nether_fossils/fossil_11".into());
    assert_eq!(piece.get("Template"), Some(&template));
    assert_eq!(piece.get("Rot"), Some(&Tag::String("NONE".into())));
    for (key, at) in [("TPX", -31), ("TPY", 33), ("TPZ", -126), ("O", 2)] {
        assert_eq!(piece.get(key), Some(&Tag::Int(at)), "{key}");
    }
    let state = |x: i32, y: i32, z: i32| {
        let of = saved.iter().find(|saved| {
            let pos = saved.chunk().pos();
            (pos.x, pos.z) == (x >> 4, z >> 4)
        });
        of.expect("a chunk around").chunk().block(x, y, z)
    };
    let cells = (33..=37)
        .flat_map(|y| (-126..=-120).flat_map(move |z| (-31..=-27).map(move |x| [x, y, z])));
    let bones = cells.filter(|&[x, y, z]| state(x, y, z).block() == Block::BONE_BLOCK);
    assert_eq!(bones.count(), 24);
    let ghast = Block::DRIED_GHAST.default_state();
    let ghast = ghast.with_property("facing", "west").unwrap();
    assert_eq!(state(-29, 33, -125), ghast);
    server.close();
}

/// Three ruined portals of a new world, on the grass, in the desert and on the floor of the
/// sea, where vanilla 26.4.1 starts them: their obsidian, their netherrack and their chest.
/// The one of the sea, mirrored, lies wholly beside the chunk it starts in.
#[test]
fn a_new_world_has_its_ruined_portals() {
    let dir = test_dir("generate-ruined-portals");
    let server = Server::with(noise_of(STRUCTURES_SEED), &dir, 3);
    let portals = [
        ([8, 5], "ruined_portal"),
        ([-34, 10], "ruined_portal_desert"),
        ([-27, -38], "ruined_portal_ocean"),
    ];
    let around = |[cx, cz]: [i32; 2]| -> Vec<ChunkPos> {
        let near = (0..9).map(|i| (i % 3 - 1, i / 3 - 1));
        near.map(|(x, z)| ChunkPos {
            x: cx + x,
            z: cz + z,
        })
        .collect()
    };
    for (at, _) in portals {
        server.blocks(&around(at));
    }
    server.close();

    let server = Server::with(noise_of(STRUCTURES_SEED), &dir, 1);
    for ([x, z], name) in portals {
        let saved: Vec<_> = around([x, z])
            .iter()
            .map(|&pos| server.saved(pos).unwrap())
            .collect();
        piece(&saved[4], &format!("minecraft:{name}"));
        // A chunk refers to the portal which reaches it: that of the sea does not reach
        // the one it starts in.
        let held = saved[4].structures().unwrap();
        let references = held.get("References").is_some_and(|held| match held {
            Tag::Compound(held) => held.get(&format!("minecraft:{name}")).is_some(),
            other => panic!("{other:?}"),
        });
        assert_eq!(references, name != "ruined_portal_ocean", "{name}");
        let total = |block| saved.iter().map(|saved| count(saved, block)).sum::<usize>();
        assert!(total(Block::OBSIDIAN) > 5, "{name}");
        assert!(total(Block::NETHERRACK) > 30, "{name}");
        let held = saved.iter().flat_map(loot);
        let chests: Vec<_> = held
            .filter(|held| held.table == "minecraft:chests/ruined_portal")
            .collect();
        assert_eq!(chests.len(), 1, "{name}");
        assert_eq!(chests[0].id, "minecraft:chest");
    }
    server.close();
}

/// The ruined portal which vanilla 26.4.1 built around the chunk [-36, -39] of the Nether
/// of seed 899: every block of its box, by a digest of their names taken from vanilla's
/// region file, and its chest with its seed.
#[test]
fn a_new_nether_has_its_ruined_portals() {
    let text = |text: &str| Tag::String(text.into());
    let source = compound([
        ("type", text("minecraft:multi_noise")),
        ("preset", text("minecraft:nether")),
    ]);
    let generator = compound([
        ("type", text("minecraft:noise")),
        ("settings", text("minecraft:nether")),
        ("biome_source", Tag::Compound(source)),
    ]);
    let stem = compound([
        ("type", text("minecraft:the_nether")),
        ("generator", Tag::Compound(generator)),
    ]);
    let noise = Arc::new(NoiseGenerator::new(&stem, 899, 0, 256).unwrap());
    let dir = test_dir("generate-nether-ruined-portal");
    let server = Server::with(noise.clone(), &dir, 3);
    let around: Vec<ChunkPos> = (0..9)
        .map(|i| ChunkPos {
            x: -37 + i % 3,
            z: -40 + i / 3,
        })
        .collect();
    server.blocks(&around);
    server.close();

    let server = Server::with(noise, &dir, 1);
    let saved: Vec<_> = around
        .iter()
        .map(|&pos| server.saved(pos).unwrap())
        .collect();
    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    for y in 27..=33 {
        for z in -627..=-623_i32 {
            for x in -577..=-571_i32 {
                let holds = |pos: &&ChunkPos| (pos.x, pos.z) == (x >> 4, z >> 4);
                let at = around.iter().position(|pos| holds(&pos)).unwrap();
                let name = saved[at].chunk().block(x, y, z).block().name();
                let name = name.trim_start_matches("minecraft:");
                for byte in name.bytes().chain(*b"\n") {
                    digest = (digest ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
                }
            }
        }
    }
    assert_eq!(format!("{digest:016x}"), "cf5df024ece41841");
    let chests: Vec<_> = saved.iter().flat_map(loot).collect();
    let [chest] = &chests[..] else {
        panic!("{chests:?}");
    };
    assert_eq!(chest.table, "minecraft:chests/ruined_portal");
    assert_eq!(
        (chest.pos, chest.seed),
        ([-575, 28, -624], -3_648_496_856_645_456_908)
    );
    server.close();
}

/// The compounds of a list of what a chunk's file keeps.
fn compounds<'a>(compound: &'a Compound, key: &str) -> Vec<&'a Compound> {
    let Some(Tag::List(list)) = compound.get(key) else {
        return Vec::new();
    };
    let compound = |tag: &'a Tag| match tag {
        Tag::Compound(found) => found,
        other => panic!("{key}: {other:?}"),
    };
    list.iter().map(compound).collect()
}

fn named(compound: &Compound, key: &str) -> String {
    match compound.get(key) {
        Some(Tag::String(text)) => text.to_string_lossy(),
        other => panic!("{key}: {other:?}"),
    }
}

/// A mineshaft of a new world, which starts in the chunk [2, 7] and reaches far around
/// it: its blocks, references, spawners and minecarts in chunks too far from the start to
/// read its file, and what was found written back there.
#[test]
fn a_new_world_has_its_mineshafts() {
    let at = |x, z| ChunkPos { x, z };
    let start = at(2, 7);
    let cart = at(4, 4);
    let far = at(4, 6);
    let dir = test_dir("generate-mineshaft");
    let server = Server::with(noise_of(STRUCTURES_SEED), &dir, 3);
    server.blocks(&[cart]);
    server.blocks(&[far]);
    server.blocks(&[start]);
    server.close();
    let server = Server::with(noise_of(STRUCTURES_SEED), &dir, 1);

    let packed = i64::from(start.x as u32) | i64::from(start.z) << 32;
    for pos in [cart, far] {
        let saved = server.saved(pos).unwrap();
        let structures = saved.structures().unwrap();
        assert!(
            child(structures, "starts")
                .get("minecraft:mineshaft")
                .is_none()
        );
        let references = child(structures, "References");
        assert_eq!(
            references.get("minecraft:mineshaft"),
            Some(&Tag::LongArray(vec![packed]))
        );
        assert!(count(&saved, Block::OAK_PLANKS) > 0, "{pos:?}");
    }

    let saved = server.saved(cart).unwrap();
    let carts = compounds(&saved.kept, "entities");
    let [minecart] = &carts[..] else {
        panic!("{carts:?}");
    };
    assert_eq!(named(minecart, "id"), "minecraft:chest_minecart");
    let table = "minecraft:chests/abandoned_mineshaft";
    assert_eq!(named(minecart, "LootTable"), table);
    assert!(matches!(minecart.get("LootTableSeed"), Some(Tag::Long(_))));
    let Some(Tag::List(position)) = minecart.get("Pos") else {
        panic!("{minecart:?}");
    };
    let [Tag::Double(x), _, Tag::Double(z)] = position[..] else {
        panic!("{position:?}");
    };
    assert_eq!(
        [(x as i32) >> 4, (z as i32) >> 4],
        [cart.x, cart.z],
        "{position:?}"
    );

    let far_saved = server.saved(far).unwrap();
    assert_eq!(count(&far_saved, Block::SPAWNER), 1);
    let spawners: Vec<_> = far_saved
        .block_entities()
        .filter(|entity| named(entity, "id") == "minecraft:mob_spawner")
        .collect();
    let [spawner] = &spawners[..] else {
        panic!("{spawners:?}");
    };
    let spawned = child(child(spawner, "SpawnData"), "entity");
    assert_eq!(named(spawned, "id"), "minecraft:cave_spider");
    assert_eq!(spawner.get("Delay"), Some(&Tag::Short(20)));

    let saved = server.saved(start).unwrap();
    let held = child(
        child(saved.structures().unwrap(), "starts"),
        "minecraft:mineshaft",
    );
    let pieces = compounds(held, "Children");
    assert_eq!(pieces.len(), 177);
    // The spawner of the far chunk, which could not write in this file, is in it since
    // the decoration of the start.
    let at = ["x", "y", "z"].map(|axis| match spawner.get(axis) {
        Some(&Tag::Int(at)) => at,
        other => panic!("{axis}: {other:?}"),
    });
    let holds = |piece: &&&Compound| {
        let Some(Tag::IntArray(bounds)) = piece.get("BB") else {
            panic!("{piece:?}");
        };
        (0..3).all(|a| (bounds[a]..=bounds[a + 3]).contains(&at[a]))
    };
    let corridor = |piece: &&&Compound| piece.get("sc") == Some(&Tag::Byte(1));
    let set = pieces.iter().filter(corridor).find(holds).unwrap();
    assert_eq!(set.get("hps"), Some(&Tag::Byte(1)), "{set:?}");
    server.close();
}

/// What `wait` returns, failing instead of hanging if it never does.
fn in_time<T: Send + 'static>(wait: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, waited) = std::sync::mpsc::channel();
    thread::spawn(move || done.send(wait()));
    let waited = waited.recv_timeout(Duration::from_secs(120));
    waited.expect("still waiting after two minutes")
}

/// A server which stops makes nothing more: the jobs under way end, each worker's one,
/// and whoever waits for another chunk is told at once.
#[test]
fn a_halted_generation_answers_everything_and_starts_nothing() {
    let dir = test_dir("generate-halted");
    let server = Server::start(&dir, 2);
    let mut loader = super::super::Loader::start(&server.source).unwrap();
    let asked = square(5);
    let changes = asked.iter().map(|&pos| (pos, true)).collect();
    loader.request(changes, vec![ChunkPos { x: 0, z: 0 }]);
    let jobs = || server.source.jobs.load(Ordering::SeqCst);
    while jobs() < 3 {
        thread::sleep(Duration::from_millis(1));
    }
    // Somebody who already waits at the halt: it is told of the ask before the halt.
    let generation = server.source.generation.get().unwrap();
    let early = generation.ask_ahead(ChunkPos { x: 60, z: 60 }).unwrap();
    server.source.halt_generation();
    let taken = jobs();
    let mut got = HashMap::new();
    let mut wait = |loader: &mut super::super::Loader, count| {
        let patience = Instant::now() + Duration::from_secs(120);
        while got.len() < count {
            assert!(
                Instant::now() < patience,
                "{} of {count} answered",
                got.len()
            );
            got.extend(loader.arrived());
            thread::park_timeout(Duration::from_millis(10));
        }
        got.values().filter(|l| l.is_err()).count()
    };
    let halted = wait(&mut loader, asked.len());
    assert!(halted > 0);
    // Asked for after: the same.
    let late = ChunkPos { x: 40, z: 40 };
    loader.request(vec![(late, true)], vec![ChunkPos { x: 0, z: 0 }]);
    assert_eq!(wait(&mut loader, asked.len() + 1), halted + 1);
    let source = server.source.clone();
    let asked_alone = in_time(move || {
        let generation = source.generation.get().unwrap();
        generation.ask(ChunkPos { x: 41, z: 40 })
    });
    assert!(matches!(asked_alone, Some(Err(why)) if *why == *super::super::HALTED));
    // Time enough for more jobs, were any handed out: the waits here can only hide a
    // fault, never fail a right run.
    thread::sleep(Duration::from_secs(1));
    let early = early.recv_timeout(Duration::from_secs(120));
    assert!(matches!(early, Ok(Err(why)) if *why == *super::super::HALTED));
    let source = server.source.clone();
    loader.close();
    server.close();
    let after = source.jobs.load(Ordering::SeqCst);
    assert!(after - taken <= 2, "{taken} jobs, then {after}");
}

/// The light of a stopping server does not wait for what will not be made, and says
/// nothing of it.
#[test]
fn the_light_does_not_wait_for_chunks_which_will_not_be_made() {
    let dir = test_dir("generate-halted-light");
    let server = Server::start(&dir, 2);
    let mut light = crate::light::Light::start(&server.source).unwrap();
    let asked = square(7);
    let changes = asked.iter().map(|&pos| (pos, true)).collect();
    light.request(changes, vec![ChunkPos { x: 0, z: 0 }]);
    server.source.halt_generation();
    // Until nothing is being read.
    let mut light = in_time(move || {
        light.settle();
        light
    });
    let arrived = light.arrived_so_far();
    assert!(arrived.iter().all(|lit| lit.1.is_ok()));
    assert!(arrived.len() < asked.len(), "{}", arrived.len());
    light.close();
    server.close();
}

/// The chunks around the start of the village of seed 1, which is in chunk (40, 51).
fn village() -> Vec<ChunkPos> {
    (0..25)
        .map(|i| ChunkPos {
            x: 38 + i % 5,
            z: 49 + i / 5,
        })
        .collect()
}

fn paths(chunk: &[u16]) -> usize {
    let path = |&&id: &&u16| {
        BlockState::from_id(id).is_some_and(|state| state.block() == Block::DIRT_PATH)
    };
    chunk.iter().filter(path).count()
}

/// The kinds of the entities and block entities the files hold, chunk by chunk.
fn held_by_the_files(dir: &std::path::Path, positions: &[ChunkPos]) -> Vec<Vec<String>> {
    let server = Server::with(noise_of(1), dir, 1);
    let ids = |&pos: &ChunkPos| {
        let saved = server.saved(pos).unwrap();
        let root = saved.write(&super::super::DIMENSION);
        let mut ids = Vec::new();
        for list in ["entities", "block_entities"] {
            if let Some(Tag::List(held)) = root.get(list) {
                for tag in held {
                    let Tag::Compound(held) = tag else {
                        panic!("{list}")
                    };
                    ids.push(format!("{list} {:?}", held.get("id")));
                }
            }
        }
        ids.sort();
        ids
    };
    let ids = positions.iter().map(ids).collect();
    server.close();
    ids
}

/// A stop with a village half made: the next run ends with the village of one which was
/// never stopped, nothing in it twice.
#[test]
fn a_village_half_made_at_a_stop_is_finished_as_if_there_had_been_none() {
    let asked = village();
    let whole_dir = test_dir("generate-village-whole");
    let server = Server::with(noise_of(1), &whole_dir, 3);
    let whole = server.blocks(&asked);
    server.close();
    assert!(whole.iter().any(|chunk| paths(chunk) > 0));
    let dir = test_dir("generate-village-stopped");
    let server = Server::with(noise_of(1), &dir, 3);
    // The first of them in the order in which they are decorated (from the center of
    // `blocks`, then by their place), up to the one the village starts in. Asked alone,
    // the rest cannot be made before the stop.
    let start = ChunkPos { x: 40, z: 51 };
    let mut first = asked.clone();
    first.sort_by_key(|pos| (pos.x.max(pos.z), pos.x, pos.z));
    first.truncate(first.iter().position(|&pos| pos == start).unwrap() + 1);
    server.blocks(&first);
    server.close();
    let server = Server::with(noise_of(1), &dir, 3);
    let features = |&&pos: &&ChunkPos| server.status(pos) == Some(ChunkStatus::FEATURES);
    let done = asked.iter().filter(features).count();
    assert!((first.len()..25).contains(&done), "{done}");
    assert_eq!(server.status(start), Some(ChunkStatus::FEATURES));
    assert!(server.blocks(&asked) == whole);
    server.close();
    let held = held_by_the_files(&dir, &asked);
    assert!(held.iter().any(|ids| !ids.is_empty()));
    assert_eq!(held, held_by_the_files(&whole_dir, &asked));
}

/// Land saved without the village, as of a world played before villages: nothing of it
/// appears beside its start, and it is cut at the edge of land which starts elsewhere.
#[test]
fn a_village_is_not_built_beside_land_saved_without_it() {
    let old = |name: &str, pos: ChunkPos| {
        let dir = test_dir(name);
        let server = Server::with(noise_of(1), &dir, 3);
        let held = noise().held(pos);
        let mut root = held.saved.write(&super::super::DIMENSION);
        root.insert("Heightmaps", Tag::Compound(Compound::new()));
        root.insert("structures", Tag::Compound(Compound::new()));
        let mut nbt = Vec::new();
        blazerod_nbt::write_named(&root, &mut nbt);
        let mut regions = blazerod_world::region::RegionStorage::new(
            &server.source.folder,
            Compression::Deflate,
            false,
        );
        regions.write(pos, &nbt).unwrap();
        regions.close().unwrap();
        let blocks = server.blocks(&village());
        let saved = server.saved(pos).unwrap();
        assert_eq!(saved.status, ChunkStatus::TERRAIN, "{name}");
        server.close();
        blocks
    };
    let start = ChunkPos { x: 40, z: 51 };
    let beside = old("generate-village-old-start", start);
    assert_eq!(beside.iter().map(|chunk| paths(chunk)).sum::<usize>(), 0);
    let cut = old("generate-village-old-edge", ChunkPos { x: 42, z: 51 });
    let at = village().iter().position(|&pos| pos.x == 42 && pos.z == 51);
    assert_eq!(paths(&cut[at.unwrap()]), 0);
    assert!(cut.iter().any(|chunk| paths(chunk) > 0));
}

/// A part of a fortress as a file holds it.
struct Part {
    id: String,
    bounds: Vec<i32>,
    turned: i32,
    spawner: bool,
    needs_chest: bool,
}

impl Part {
    fn read(structures: &Compound) -> Vec<Self> {
        let compound = |of: &Compound, key: &str| match of.get(key) {
            Some(Tag::Compound(found)) => found.clone(),
            _ => panic!("no {key}"),
        };
        let start = compound(&compound(structures, "starts"), "minecraft:fortress");
        let Some(Tag::List(children)) = start.get("Children") else {
            panic!("no parts");
        };
        let part = |child: &Tag| {
            let Tag::Compound(child) = child else {
                panic!("no part");
            };
            let Some(Tag::String(id)) = child.get("id") else {
                panic!("no id");
            };
            let Some(Tag::IntArray(bounds)) = child.get("BB") else {
                panic!("no box");
            };
            let Some(&Tag::Int(turned)) = child.get("O") else {
                panic!("no way");
            };
            let flag = |key: &str| matches!(child.get(key), Some(Tag::Byte(1)));
            Part {
                id: id.to_string_lossy().to_string(),
                bounds: bounds.clone(),
                turned,
                spawner: flag("Mob"),
                needs_chest: flag("Chest"),
            }
        };
        children.iter().map(part).collect()
    }

    /// `StructurePiece.getWorldPos`, by the way it is turned.
    fn at(&self, [x, y, z]: [i32; 3]) -> [i32; 3] {
        let [x0, y0, z0, x1, _, z1] = self.bounds[..] else {
            panic!("no box");
        };
        let [x, z] = match self.turned {
            0 => [x0 + x, z0 + z],
            1 => [x1 - z, z0 + x],
            2 => [x0 + x, z1 - z],
            _ => [x0 + z, z0 + x],
        };
        [x, y0 + y, z]
    }
}

/// A fortress built in two runs of a server, half of its chunks in each: every spawner and
/// every chest of its parts is there, once as a part has one place for it, and the file of
/// the chunk of its start says so for the parts next to it (further ones are not written
/// back).
#[test]
fn a_fortress_of_two_runs_has_each_spawner_and_chest() {
    let noise = nether_noise_of(899);
    // A fortress of vanilla's world of this seed, with two spawners and four chests.
    let at = ChunkPos { x: 10, z: -5 };
    let (_, unfinished) = blazerod_game::generation::Generator::generate(&*noise, at);
    // The chunks of the spawners and of the chests, and the start's.
    let mut wanted = vec![at];
    let mut places = Vec::new();
    for part in Part::read(&unfinished.unwrap().structures) {
        let (block, local) = match part.id.as_str() {
            "minecraft:nemt" => (Block::SPAWNER, [3, 5, 5]),
            "minecraft:nesclt" if part.needs_chest => (Block::CHEST, [3, 2, 3]),
            "minecraft:nescrt" if part.needs_chest => (Block::CHEST, [1, 2, 3]),
            _ => continue,
        };
        let pos = part.at(local);
        let chunk = ChunkPos {
            x: pos[0] >> 4,
            z: pos[2] >> 4,
        };
        places.push((block, pos, chunk, part.bounds));
        if !wanted.contains(&chunk) {
            wanted.push(chunk);
        }
    }
    assert!(places.iter().any(|place| place.0 == Block::SPAWNER));
    assert!(places.iter().any(|place| place.0 == Block::CHEST));

    let dir = test_dir("generate-fortress");
    let build = |chunks: &[ChunkPos]| {
        let server = Server::with(noise.clone(), &dir, 4);
        let mut loader = super::super::Loader::start(&server.source).unwrap();
        let changes = chunks.iter().map(|&pos| (pos, true)).collect();
        loader.request(changes, vec![at]);
        let mut got = 0;
        while got < chunks.len() {
            got += loader.arrived().count();
            thread::park_timeout(Duration::from_millis(10));
        }
        server.close();
    };
    build(&wanted[..wanted.len().div_ceil(2)]);
    build(&wanted);

    let server = Server::with(noise.clone(), &dir, 1);
    let dimension = super::super::dimension_of(blazerod_game::generation::Shape::NETHER);
    let saved = |pos: ChunkPos| {
        let nbt = server.source.regions().regions.read(pos).unwrap().unwrap();
        super::super::decode(&nbt, pos, &dimension).unwrap()
    };
    let kept = Part::read(saved(at).structures().unwrap());
    let mut near_ones = 0;
    for (block, [x, y, z], chunk, bounds) in places {
        let found = saved(chunk).chunk().block(x & 15, y, z & 15).block();
        assert_eq!(found, block, "{bounds:?}");
        if (chunk.x - at.x).abs() > 1 || (chunk.z - at.z).abs() > 1 {
            continue;
        }
        near_ones += 1;
        let part = kept.iter().find(|part| part.bounds == bounds).unwrap();
        let made = if block == Block::SPAWNER {
            part.spawner
        } else {
            !part.needs_chest
        };
        assert!(made, "{bounds:?}");
    }
    server.close();
    assert!(near_ones > 0);
}

fn nether_noise_of(seed: i64) -> Arc<NoiseGenerator> {
    let text = |text: &str| Tag::String(text.into());
    let source = compound([
        ("type", text("minecraft:multi_noise")),
        ("preset", text("minecraft:nether")),
    ]);
    let generator = compound([
        ("type", text("minecraft:noise")),
        ("settings", text("minecraft:nether")),
        ("biome_source", Tag::Compound(source)),
    ]);
    let stem = compound([
        ("type", text("minecraft:the_nether")),
        ("generator", Tag::Compound(generator)),
    ]);
    Arc::new(NoiseGenerator::new(&stem, seed, 0, 256).unwrap())
}

/// A creature as the line of `bastions.txt` says it: kind, place, yaw, age, hand, armor and
/// home.
fn creature_line(entity: &Compound) -> String {
    let word = |tag: Option<&Tag>| match tag {
        Some(Tag::String(text)) => text.to_string_lossy().replace("minecraft:", ""),
        _ => "-".into(),
    };
    let compound = |of: &Compound, key: &str| match of.get(key) {
        Some(Tag::Compound(found)) => found.clone(),
        _ => Compound::new(),
    };
    let numbers = |key: &str| match entity.get(key) {
        Some(Tag::List(list)) => list.clone(),
        _ => panic!("no {key} in {entity:?}"),
    };
    let pos: Vec<f64> = numbers("Pos")
        .iter()
        .map(|tag| match tag {
            Tag::Double(value) => *value,
            _ => panic!("{tag:?}"),
        })
        .collect();
    let Some(&Tag::Float(yaw)) = numbers("Rotation").first() else {
        panic!("no yaw");
    };
    let baby = matches!(entity.get("IsBaby"), Some(Tag::Byte(1)))
        || matches!(entity.get("Age"), Some(Tag::Int(age)) if *age < 0);
    let worn = compound(entity, "equipment");
    let item = |slot: &str| word(compound(&worn, slot).get("id"));
    let mut armor: Vec<String> = ["head", "chest", "legs", "feet"]
        .map(item)
        .into_iter()
        .filter(|item| item != "-")
        .collect();
    armor.sort();
    let home = compound(
        &compound(&compound(entity, "Brain"), "memories"),
        "minecraft:home",
    );
    let home = match compound(&home, "value").get("pos") {
        Some(Tag::IntArray(at)) => format!("{},{},{}", at[0], at[1], at[2]),
        _ => "-".into(),
    };
    assert!(
        matches!(entity.get("PersistenceRequired"), Some(Tag::Byte(1))),
        "{entity:?}"
    );
    format!(
        "{} {:.2} {:.1} {:.2} {:.1} {} {} {} {home}",
        word(entity.get("id")),
        pos[0],
        pos[1],
        pos[2],
        yaw,
        if baby { "baby" } else { "adult" },
        item("mainhand"),
        if armor.is_empty() {
            "-".into()
        } else {
            armor.join(",")
        },
    )
}

/// A chest or spawner as the line of `bastions.txt` says it.
fn block_line(entity: &Compound) -> String {
    let number = |key: &str| match entity.get(key) {
        Some(&Tag::Int(value)) => value,
        _ => panic!("no {key} in {entity:?}"),
    };
    let mut line = format!(
        "{} {} {} {}",
        named(entity, "id"),
        number("x"),
        number("y"),
        number("z")
    );
    if let Some(Tag::String(table)) = entity.get("LootTable") {
        line += &format!(" LootTable={}", table.to_string_lossy());
    }
    if let Some(Tag::Long(seed)) = entity.get("LootTableSeed") {
        line += &format!(" LootTableSeed={seed}");
    }
    if let Some(Tag::Compound(data)) = entity.get("SpawnData")
        && let Some(Tag::Compound(mob)) = data.get("entity")
    {
        line += &format!(" mob={}", named(mob, "id"));
    }
    line
}

/// `bastions.txt`: the four bastions of a world of seed 2 which vanilla 26.4.1 made and
/// saved, with the chunks they lie in, their chests and spawners, and their 150 creatures.
/// Ours, built through a server which is stopped half way and started again, hold the same,
/// each once.
#[test]
fn the_bastions_of_two_runs_hold_what_vanillas_world_holds() {
    let noise = nether_noise_of(2);
    let mut expected: Vec<(&str, Vec<ChunkPos>, Vec<String>)> = Vec::new();
    for line in include_str!("bastions.txt").lines() {
        let (first, rest) = line.split_once(' ').unwrap();
        if first == "rect" {
            let words: Vec<&str> = rest.split(' ').collect();
            let number = |i: usize| words[i].parse::<i32>().unwrap();
            let chunks = (number(1)..=number(3))
                .flat_map(|x| (number(2)..=number(4)).map(move |z| ChunkPos { x, z }))
                .collect();
            expected.push((words[0], chunks, Vec::new()));
        } else if first == "creature" {
            let (kind, creature) = rest.split_once(' ').unwrap();
            let of = expected.iter_mut().find(|bastion| bastion.0 == kind);
            of.unwrap().2.push(creature.into());
        } else {
            expected.last_mut().unwrap().2.push(rest.into());
        }
    }
    assert_eq!(expected.len(), 4);

    let dir = test_dir("generate-bastions");
    let chunks: Vec<ChunkPos> = expected.iter().flat_map(|b| b.1.clone()).collect();
    let build = |chunks: &[ChunkPos]| {
        let server = Server::with(noise.clone(), &dir, 4);
        let mut loader = super::super::Loader::start(&server.source).unwrap();
        let changes = chunks.iter().map(|&pos| (pos, true)).collect();
        loader.request(changes, vec![chunks[0]]);
        let mut got = 0;
        while got < chunks.len() {
            got += loader.arrived().count();
            thread::park_timeout(Duration::from_millis(10));
        }
        server.close();
    };
    build(&chunks[..chunks.len() / 2]);
    build(&chunks);

    let server = Server::with(noise.clone(), &dir, 1);
    let dimension = super::super::dimension_of(blazerod_game::generation::Shape::NETHER);
    for (kind, chunks, mut wanted) in expected {
        let mut found = Vec::new();
        for pos in chunks {
            let nbt = server.source.regions().regions.read(pos).unwrap().unwrap();
            let saved = super::super::decode(&nbt, pos, &dimension).unwrap();
            found.extend(saved.block_entities().map(block_line));
            found.extend(
                compounds(&saved.kept, "entities")
                    .into_iter()
                    .map(creature_line),
            );
        }
        found.sort();
        wanted.sort();
        let missing: Vec<_> = wanted.iter().filter(|line| !found.contains(line)).collect();
        let more: Vec<_> = found.iter().filter(|line| !wanted.contains(line)).collect();
        assert!(
            found == wanted,
            "{kind}: {} for {}, missing {:#?}, more {:#?}",
            found.len(),
            wanted.len(),
            &missing[..missing.len().min(10)],
            &more[..more.len().min(10)]
        );
    }
    server.close();
}
