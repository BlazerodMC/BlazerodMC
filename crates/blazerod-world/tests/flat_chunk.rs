//! Flat chunk and writes compared with vanilla 26.4.1. The hashes and counters come from a Java
//! program outside the repository that runs on the vanilla classes `adjustGenerationSettings`,
//! `FlatLevelSource.buildTerrain` and the remaining `FillLayerFeature`, then
//! `LevelChunk.setBlockState` with the same sequence of writes.

use std::sync::Arc;

use blazerod_data::{Block, BlockState};
use blazerod_world::{
    ChunkPos,
    chunk::Chunk,
    flat::{FlatSettings, Layer},
    heightmap::HeightmapType,
    section::Section,
};

/// Identifiers of the biome registry used by the Java program.
const BIOMES: u16 = 68;
const PLAINS: u16 = 42;
const DESERT: u16 = 15;

/// FNV-1a 64.
struct Hash(u64);

impl Hash {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn add(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    }

    fn state(&mut self, id: u16) {
        self.add(&id.to_le_bytes());
    }

    fn heightmaps(&mut self, chunk: &Chunk) {
        for kind in HeightmapType::ALL {
            let words = chunk.heightmap(kind).words();
            words.iter().for_each(|w| self.add(&w.to_be_bytes()));
        }
    }
}

/// Length and hash of the sections in network format.
fn sections(chunk: &Chunk) -> (usize, u64) {
    let mut bytes = Vec::new();
    chunk.sections().iter().for_each(|s| s.write(&mut bytes));
    let mut hash = Hash::new();
    hash.add(&bytes);
    (bytes.len(), hash.0)
}

/// Blocks and biomes, including 20 blocks beyond the world.
fn content(chunk: &Chunk) -> u64 {
    let mut hash = Hash::new();
    let top = chunk.min_y() + chunk.sections().len() as i32 * 16;
    for y in chunk.min_y() - 20..top + 20 {
        for z in 32..48 {
            for x in -48..-32 {
                hash.state(chunk.block(x, y, z).id());
                hash.add(&[chunk.biome(x, y, z) as u8]);
            }
        }
    }
    hash.0
}

fn layers(list: &[(u16, Block)]) -> Vec<Layer> {
    let layer = |&(height, block)| Layer { height, block };
    list.iter().map(layer).collect()
}

/// The layers of the Java program: world height, then expected hashes.
struct Case {
    settings: FlatSettings,
    min_y: i32,
    height: u16,
    /// Sections: length and hash; heightmaps; blocks and biomes.
    generated: (usize, u64, u64, u64),
    /// After 20,000 writes: blocks changed, hash of each step, sections, blocks.
    written: (usize, u64, usize, u64, u64),
}

fn cases() -> Vec<Case> {
    let default = FlatSettings::default_with(PLAINS);
    let custom = |biome, list: &[(u16, Block)]| FlatSettings {
        layers: layers(list),
        biome,
    };
    let many = [
        Block::STONE,
        Block::GRANITE,
        Block::DIORITE,
        Block::ANDESITE,
        Block::DIRT,
        Block::COBBLESTONE,
        Block::OAK_PLANKS,
        Block::SPRUCE_PLANKS,
        Block::BIRCH_PLANKS,
        Block::SAND,
        Block::GRAVEL,
        Block::GOLD_ORE,
        Block::IRON_ORE,
        Block::COAL_ORE,
        Block::OAK_LOG,
        Block::GLASS,
    ];
    // Two sections with 17 values, one of which with `cave_air`: air leaves the head of the
    // palette.
    let mut many: Vec<(u16, Block)> = many.iter().chain(&many).map(|&b| (1, b)).collect();
    many[20] = (1, Block::CAVE_AIR);
    let case = |settings, (min_y, height), generated, written| Case {
        settings,
        min_y,
        height,
        generated,
        written,
    };
    let (overworld, nether) = ((-64, 384), (0, 256));
    vec![
        case(
            default.clone(),
            overworld,
            (
                2244,
                0xd7b73124b68254c8,
                0x954b7a418bf1e8c5,
                0x870da3cab93fac25,
            ),
            (
                17457,
                0x0cb1690624b3d0a1,
                95862,
                0x4de30da1c25f940e,
                0xe5b3c10167908915,
            ),
        ),
        case(
            default,
            nether,
            (
                2180,
                0x0ef182c8730ca5c8,
                0x954b7a418bf1e8c5,
                0xfa44365a2f3fac25,
            ),
            (
                17581,
                0xd21d8f7da8f94f1e,
                72164,
                0xa3343476e6cf4776,
                0xadd7f538e4d0a3c6,
            ),
        ),
        // The empty world: a single layer of air.
        case(
            custom(PLAINS, &[(1, Block::AIR)]),
            overworld,
            (
                192,
                0x6398c0b6ed23a425,
                0xf9ccb3a228990fa5,
                0x8295520312622325,
            ),
            (
                17375,
                0xa8122ed6a8199638,
                95912,
                0xaae892c6a74cea2f,
                0x26c534bdbe9188f0,
            ),
        ),
        case(
            custom(
                DESERT,
                &[
                    (1, Block::BEDROCK),
                    (40, Block::WATER),
                    (3, Block::AIR),
                    (2, Block::OAK_LEAVES),
                    (1, Block::SHORT_GRASS),
                    (1, Block::TORCH),
                    (2, Block::CAVE_AIR),
                    (1, Block::STONE),
                    (3, Block::LAVA),
                ],
            ),
            overworld,
            (
                8403,
                0x0edfc3e090832c95,
                0x3e26916d03cbf04c,
                0x0c460e627ae1ea25,
            ),
            (
                17989,
                0x4ba76ee440fcc2bf,
                95983,
                0x1fe1827ef9a36343,
                0x672b8e8a941efd74,
            ),
        ),
        case(
            custom(PLAINS, &many),
            overworld,
            (
                5710,
                0x81078ecfc54270f5,
                0x44e60712ed9a1365,
                0xb4e0d119bb0cf425,
            ),
            (
                18009,
                0x15adff47a4b6fb5f,
                95829,
                0xaae205622b39b842,
                0x6a04d9ee1756ec93,
            ),
        ),
        // More layers than height.
        case(
            custom(PLAINS, &[(300, Block::STONE), (100, Block::DIRT)]),
            nether,
            (
                32928,
                0xc196a910f0269225,
                0xd19363eba291413d,
                0x63ad17e1aa032325,
            ),
            (
                18586,
                0x3fe13e605049ce37,
                71868,
                0x2f1a80a5a304575a,
                0x8292fa425dda2d73,
            ),
        ),
        case(
            custom(
                PLAINS,
                &[
                    (20, Block::AIR),
                    (1, Block::STONE),
                    (16, Block::VOID_AIR),
                    (5, Block::SNOW),
                    (1, Block::COBWEB),
                ],
            ),
            nether,
            (
                4237,
                0x05938640e5a18f40,
                0x65a2238f59893fbc,
                0xd1751f356c0cc125,
            ),
            (
                17636,
                0xc300da971be0b1c6,
                71542,
                0x70fd8defbf1e76ff,
                0xa8b3e07888abe6a6,
            ),
        ),
        // The write order shows in the palette: the torch is placed after the stone.
        case(
            custom(
                PLAINS,
                &[(1, Block::BEDROCK), (1, Block::TORCH), (1, Block::STONE)],
            ),
            overworld,
            (
                2245,
                0xbae0f42a20b33d85,
                0xd83714f18fd4e52d,
                0x50482d966fac5725,
            ),
            (
                17420,
                0x1b81766958c4d1b6,
                95861,
                0x87cc8f7ee70c05c0,
                0x36c1a7fd88be0179,
            ),
        ),
        // A whole section of `cave_air`, which `LevelChunk` reads as air.
        case(
            custom(PLAINS, &[(16, Block::CAVE_AIR), (1, Block::STONE)]),
            overworld,
            (
                4294,
                0xf05076cda8fc087d,
                0x19dc61bfce6978ad,
                0x2d374862d6c7c425,
            ),
            (
                17690,
                0x797598564a53168b,
                95869,
                0x754eb50055841f05,
                0x6ee649b95330c0b5,
            ),
        ),
    ]
}

impl Case {
    fn generate(&self) -> Chunk {
        let pos = ChunkPos { x: -3, z: 2 };
        let generator = self.settings.generator(self.min_y, self.height, BIOMES);
        generator.generate(pos)
    }
}

#[test]
fn flat_chunks_match_vanilla() {
    for (i, case) in cases().iter().enumerate() {
        let chunk = case.generate();
        let (length, bytes) = sections(&chunk);
        let mut maps = Hash::new();
        maps.heightmaps(&chunk);
        let generated = (length, bytes, maps.0, content(&chunk));
        assert_eq!(generated, case.generated, "case {i}");
    }
}

#[test]
fn random_writes_match_vanilla() {
    let mixed = [
        Block::AIR,
        Block::AIR,
        Block::AIR,
        Block::CAVE_AIR,
        Block::VOID_AIR,
        Block::STONE,
        Block::WATER,
        Block::LAVA,
        Block::OAK_LEAVES,
        Block::SHORT_GRASS,
        Block::TORCH,
        Block::COBWEB,
        Block::SNOW,
        Block::GLASS,
    ];
    let writable: Vec<BlockState> = (0..BlockState::COUNT)
        .filter_map(BlockState::from_id)
        .filter(|state| !state.block_entity())
        .collect();
    for (i, case) in cases().iter().enumerate() {
        let mut chunk = case.generate();
        // The generator of the Java program.
        let mut seed = 1000 + i as u64;
        let mut next = |bound: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) % bound as u64) as i32
        };
        let (mut hash, mut changed) = (Hash::new(), 0);
        for _ in 0..20_000 {
            // Concentrated columns, to often remove the highest block.
            let x = if next(2) == 0 {
                next(3) - 48
            } else {
                next(64) - 32
            };
            let z = if next(2) == 0 {
                next(3) + 32
            } else {
                next(64) - 32
            };
            let y = case.min_y
                + match next(3) {
                    0 => next(usize::from(case.height)),
                    1 => next(48),
                    _ => next(8),
                };
            let state = if next(8) == 0 {
                writable[next(writable.len()) as usize]
            } else {
                mixed[next(mixed.len()) as usize].default_state()
            };
            let old = chunk.set_block(x, y, z, state);
            changed += usize::from(old.is_some());
            hash.state(old.map_or(u16::MAX, BlockState::id));
            hash.heightmaps(&chunk);
            hash.state(chunk.block(x, y, z).id());
        }
        let (length, bytes) = sections(&chunk);
        let written = (changed, hash.0, length, bytes, content(&chunk));
        assert_eq!(written, case.written, "case {i}");
    }
}

#[test]
fn writes_outside_the_world_change_nothing() {
    let mut chunk = cases()[0].generate();
    let before = sections(&chunk);
    for y in [i32::MIN, -65, 320, i32::MAX] {
        assert_eq!(chunk.set_block(0, y, 0, Block::STONE.default_state()), None);
        assert_eq!(chunk.block(0, y, 0), Block::AIR.default_state());
        assert_eq!(chunk.biome(0, y, 0), PLAINS);
    }
    assert_eq!(sections(&chunk), before);
}

#[test]
fn a_clone_is_a_snapshot_sharing_untouched_sections() {
    let mut chunk = cases()[0].generate();
    let snapshot = chunk.clone();
    let stone = Block::STONE.default_state();
    chunk.set_block(1, 100, 1, stone);
    assert_eq!(snapshot.block(1, 100, 1), Block::AIR.default_state());
    assert_eq!(chunk.block(1, 100, 1), stone);
    let shared = |a: &Arc<Section>, b: &Arc<Section>| Arc::ptr_eq(a, b);
    let pairs = chunk.sections().iter().zip(snapshot.sections());
    assert_eq!(pairs.filter(|(a, b)| !shared(a, b)).count(), 1);
}

#[test]
fn every_flat_chunk_is_the_same_but_for_its_position() {
    let generator = FlatSettings::default_with(PLAINS).generator(-64, 384, BIOMES);
    let pos = ChunkPos { x: 7, z: -9 };
    let chunk = generator.generate(pos);
    assert_eq!((chunk.pos(), chunk.min_y()), (pos, -64));
    let mut changed = chunk.clone();
    changed.set_block(0, 0, 0, Block::STONE.default_state());
    let other = generator.generate(ChunkPos { x: 0, z: 0 });
    assert_eq!(sections(&other), sections(&chunk));
    assert_ne!(sections(&changed), sections(&chunk));
}

/// Without this sharing, the entry of scattered players costs five times more (#333).
#[test]
fn flat_chunks_share_their_sections_and_heightmaps() {
    let generator = FlatSettings::default_with(PLAINS).generator(-64, 384, BIOMES);
    let [a, b] = [0, 1].map(|x| generator.generate(ChunkPos { x, z: 0 }));
    assert!(std::ptr::eq(a.sections(), b.sections()));
    for kind in HeightmapType::ALL {
        assert!(std::ptr::eq(a.heightmap(kind), b.heightmap(kind)));
    }
}

/// Everything a shared chunk gives to encoding: sections and heightmaps.
fn encoded(chunk: &Chunk) -> (usize, u64, u64) {
    let (length, bytes) = sections(chunk);
    let mut maps = Hash::new();
    maps.heightmaps(chunk);
    (length, bytes, maps.0)
}

/// Writes that raise, lower or leave the heightmaps, each in a new chunk, then again in an already
/// modified chunk. Neither the neighbor, nor the snapshot handed to another thread, nor the
/// generator's next chunk sees any of it.
#[test]
fn a_write_never_reaches_a_chunk_that_shares_its_data() {
    let generator = FlatSettings::default_with(PLAINS).generator(-64, 384, BIOMES);
    let generate = |x| generator.generate(ChunkPos { x, z: 0 });
    let neighbour = generate(1);
    let pristine = encoded(&neighbour);
    for y in [-62, -61, -60, 100] {
        for state in [Block::STONE, Block::AIR] {
            let state = state.default_state();
            let mut chunk = generate(0);
            let snapshot = chunk.clone();
            let changed = chunk.set_block(1, y, 2, state).is_some();
            assert_eq!(encoded(&snapshot), pristine, "{y}");
            assert_eq!(encoded(&chunk) != pristine, changed, "{y}");

            // Chunk already copied, then shared again with a snapshot.
            let taken = chunk.clone();
            let before = encoded(&taken);
            let sender = std::thread::spawn(move || encoded(&taken));
            assert!(
                chunk
                    .set_block(1, 200, 2, Block::DIRT.default_state())
                    .is_some()
            );
            assert_eq!(sender.join().expect("encoding"), before);
            assert_ne!(encoded(&chunk), before);

            // Writing into the snapshot does not change the original.
            let original = encoded(&chunk);
            let mut copy = chunk.clone();
            assert!(
                copy.set_block(1, 250, 2, Block::DIRT.default_state())
                    .is_some()
            );
            assert_eq!(encoded(&chunk), original);
        }
    }
    assert_eq!(encoded(&neighbour), pristine);
    assert_eq!(encoded(&generate(2)), pristine);
}

#[test]
fn each_biome_is_read_from_its_section_and_position() {
    // One biome per position and per section.
    let expected = |section: usize, x: usize, y: usize, z: usize| {
        (section * 16 + x + 3 * y + 7 * z) as u16 % BIOMES
    };
    let sections = (0..3).map(|i| {
        let mut section = Section::new(PLAINS, BIOMES);
        for (x, y, z) in (0..4096).map(|n| (n % 16, n / 256, n / 16 % 16)) {
            let index = blazerod_world::section::index(x, y, z);
            section.biomes_mut().set(index, expected(i, x, y, z));
        }
        Arc::new(section)
    });
    let chunk = Chunk::new(ChunkPos { x: 0, z: 0 }, -16, sections.collect());
    for y in -16..32 {
        for (x, z) in [(0, 0), (5, 11), (-3, 40)] {
            let (lx, lz) = ((x & 15) as usize, (z & 15) as usize);
            let (section, ly) = (((y + 16) / 16) as usize, ((y + 16) % 16) as usize);
            assert_eq!(chunk.biome(x, y, z), expected(section, lx, ly, lz));
        }
    }
    // Outside the world, `y` is clamped into its bounds.
    assert_eq!(chunk.biome(1, -500, 2), expected(0, 1, 0, 2));
    assert_eq!(chunk.biome(1, 500, 2), expected(2, 1, 15, 2));
}

/// `Heightmap.Types`: identifier and `sendToClient`.
#[test]
fn heightmap_types_have_vanilla_ids_and_client_flags() {
    let types = HeightmapType::ALL.map(|kind| (kind, kind.id(), kind.sent_to_client()));
    let vanilla = [
        (HeightmapType::WorldSurface, 1, true),
        (HeightmapType::OceanFloor, 3, false),
        (HeightmapType::MotionBlocking, 4, true),
        (HeightmapType::MotionBlockingNoLeaves, 5, true),
    ];
    assert_eq!(types, vanilla);
}

#[test]
#[should_panic(expected = "min_y")]
fn a_world_starts_on_a_section() {
    let section = Arc::new(Section::new(PLAINS, BIOMES));
    let _ = Chunk::new(ChunkPos { x: 0, z: 0 }, 8, vec![section]);
}

#[test]
#[should_panic(expected = "height")]
fn a_flat_world_is_made_of_whole_sections() {
    let _ = FlatSettings::default_with(PLAINS).generator(0, 40, BIOMES);
}

#[test]
#[should_panic]
fn a_heightmap_column_is_inside_the_chunk() {
    let chunk = cases()[0].generate();
    let _ = chunk.heightmap(HeightmapType::WorldSurface).get(16, 0);
}
