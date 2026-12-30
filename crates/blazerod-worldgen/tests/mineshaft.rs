//! The blocks of mineshafts against vanilla 26.4.1: a Java program, outside the
//! repository, builds the pieces and calls `postProcess` of each over a world of its own,
//! chunk after chunk, on the ground of `base`. `data/mineshaft_blocks.txt`: kind, seed,
//! chunk, how many chunks and blocks, and a digest of all they wrote.
//! `data/mineshaft_pieces.txt`: what the file of a chunk holds of some pieces afterwards,
//! of the oak mineshaft of the second line and of the dark oak one of the third.

use std::{fmt::Write as _, path::Path, sync::Arc};

use blazerod_data::{Block, BlockState, synced::WORLDGEN_BIOME};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
use blazerod_worldgen::{
    density::Registries,
    random::{Random, WorldgenRandom, XoroshiroRandom},
    region::{ProtoChunk, Region},
    structure::{PieceKind, Shaft, Start, mineshaft, nbt::write_start},
    terrain::Terrain,
};

const BLOCKS: &str = include_str!("data/mineshaft_blocks.txt");
const PIECES: &str = include_str!("data/mineshaft_pieces.txt");

fn hash(x: i32, y: i32, z: i32) -> u32 {
    let h =
        x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ z.wrapping_mul(2_147_483_647);
    let mut h = h as u32;
    h ^= h >> 13;
    h = h.wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

/// Stone with caves, pockets of water, lava and loose blocks, and odd single blocks, under
/// a floor which steps from 58 to 74; water up to 62 over what is lower.
fn base(x: i32, y: i32, z: i32) -> BlockState {
    let ground = 58 + ((x >> 3) * 5 + (z >> 3) * 3).rem_euclid(17);
    let block = if y > ground {
        if y <= 62 { Block::WATER } else { Block::AIR }
    } else if hash(x >> 3, y >> 2, z >> 3) % 100 < 18 {
        Block::AIR
    } else {
        match hash(x >> 2, y >> 2, z >> 2) % 256 {
            0 => Block::WATER,
            1 => Block::LAVA,
            2..10 => Block::GRAVEL,
            10..14 => Block::SAND,
            14..18 => Block::OAK_PLANKS,
            18..20 => Block::DARK_OAK_PLANKS,
            _ => match hash(x, y, z) % 64 {
                0 => Block::OAK_SLAB,
                1 => Block::CAVE_AIR,
                2 => Block::OAK_FENCE,
                3 => Block::IRON_CHAIN,
                4 => Block::GLOW_LICHEN,
                5 => Block::OAK_LOG,
                _ => Block::STONE,
            },
        }
    };
    block.default_state()
}

fn biome(name: &str) -> u16 {
    WORLDGEN_BIOME.registry.id(name).unwrap()
}

/// The chunk decorated, on that ground, one in eleven of them in the deep dark.
fn proto([x, z]: [i32; 2], filled: bool) -> ProtoChunk {
    let dark = (x + z).rem_euclid(11) == 0;
    let biome = biome(if dark {
        "minecraft:deep_dark"
    } else {
        "minecraft:plains"
    });
    let biomes = WORLDGEN_BIOME.registry.entries.len() as u16;
    let sections = (0..24).map(|_| Arc::new(Section::new(biome, biomes)));
    let mut chunk = Chunk::new(ChunkPos { x, z }, -64, sections.collect());
    // Nothing of a mineshaft here is above 128, nor writes a neighbour.
    for dx in 0..16 * i32::from(filled) {
        for dz in 0..16 {
            let [x, z] = [x * 16 + dx, z * 16 + dz];
            for y in -64..128 {
                chunk.set_generated_block(x, y, z, base(x, y, z));
            }
        }
    }
    ProtoChunk::new(chunk)
}

/// What the Java program prints of a chunk.
fn written(text: &mut String, proto: &ProtoChunk) -> usize {
    let chunk = proto.chunk();
    let ChunkPos { x: cx, z: cz } = chunk.pos();
    writeln!(text, "C {cx} {cz}").unwrap();
    let mut blocks = 0;
    for y in -64..128 {
        for z in cz * 16..cz * 16 + 16 {
            for x in cx * 16..cx * 16 + 16 {
                let state = chunk.block(x, y, z);
                if state == base(x, y, z) {
                    continue;
                }
                blocks += 1;
                writeln!(text, "B {x} {y} {z} {}", state.id()).unwrap();
                if state.block() == Block::SPAWNER {
                    writeln!(text, "S {x} {y} {z}").unwrap();
                    assert_eq!(proto.spawners[&[x, y, z]], "minecraft:cave_spider");
                }
            }
        }
    }
    for [x, y, z] in &proto.post_processing {
        writeln!(text, "M {x} {y} {z}").unwrap();
    }
    for ([x, y, z], loot) in &proto.minecarts {
        assert_eq!(loot.table, "minecraft:chests/abandoned_mineshaft");
        writeln!(text, "L {x} {y} {z} {}", loot.seed).unwrap();
    }
    assert!(proto.fluid_ticks.is_empty() && proto.block_ticks.is_empty());
    blocks
}

/// Lays out and writes a mineshaft, chunk after chunk: how many chunks and blocks, the
/// digest, and the start as the chunks left it.
fn build(seed: i64, mesa: bool, chunk: [i32; 2]) -> (usize, usize, u64, Start) {
    let terrain = terrain(seed);
    let surface = |_, _| 80;
    let dark: Option<&dyn Fn(i32, i32) -> i32> = if mesa { Some(&surface) } else { None };
    let mut start = Start {
        structure: 0,
        chunk,
        references: 0,
        pieces: mineshaft(seed, chunk, 63, -64, dark),
    };
    let all = start.bounds().unwrap();
    let (mut text, mut chunks, mut blocks) = (String::new(), 0, 0);
    for x in all.min[0] >> 4..=all.max[0] >> 4 {
        for z in all.min[2] >> 4..=all.max[2] >> 4 {
            let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
                proto([x + i as i32 % 3 - 1, z + i as i32 / 3 - 1], i == 4)
            });
            let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
            let decoration = random.set_decoration_seed(seed, x * 16, z * 16);
            random.set_feature_seed(decoration, 0, 3);
            start.place(
                &terrain,
                &mut Region::new(&mut protos),
                &mut random,
                &|_, _, state, _, _| state,
            );
            chunks += 1;
            blocks += written(&mut text, &protos[4]);
        }
    }
    text.push('H');
    for (i, piece) in start.pieces.iter().enumerate() {
        let spawned = matches!(
            piece.kind,
            PieceKind::Mineshaft {
                part: Shaft::Corridor { spawner: true, .. },
                ..
            }
        );
        if spawned {
            write!(text, " {i}").unwrap();
        }
    }
    text.push('\n');
    let digest = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    });
    (chunks, blocks, digest, start)
}

fn terrain(seed: i64) -> Terrain {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    let registries = Registries::from_entries(&serde_json::from_str(&text).unwrap()).unwrap();
    Terrain::new(&registries, "overworld", seed, -64, 384).unwrap()
}

/// Every block, mark, spawner, minecart and seed of eight mineshafts of both kinds, the
/// deep dark and the liquids which keep pieces out included.
#[test]
fn mineshafts_are_written_as_vanilla_writes_them() {
    let mut checked = 0;
    for line in BLOCKS.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let [seed, x, z, chunks, blocks] =
            [2, 3, 4, 5, 6].map(|i| words[i].parse::<i64>().unwrap());
        let (our_chunks, our_blocks, digest, _) =
            build(seed, words[1] == "mesa", [x as i32, z as i32]);
        let at = format!("{} {seed} {x} {z}", words[1]);
        assert_eq!(
            (our_chunks as i64, our_blocks as i64),
            (chunks, blocks),
            "{at}"
        );
        assert_eq!(format!("{digest:016x}"), words[7], "{at}");
        checked += 1;
    }
    assert_eq!(checked, 8);
}

/// The room, two corridors, a crossing, stairs and a corridor of dark oak, as their file
/// holds them.
#[test]
fn the_pieces_are_saved_as_vanilla_saves_them() {
    let saved = |seed, mesa, chunk| {
        let (.., start) = build(seed, mesa, chunk);
        let mut structures = Compound::new();
        write_start(&mut structures, "minecraft:mineshaft", &start);
        let Some(Tag::Compound(starts)) = structures.get("starts") else {
            panic!("{structures:?}");
        };
        let Some(Tag::Compound(saved)) = starts.get("minecraft:mineshaft") else {
            panic!("{starts:?}");
        };
        let Some(Tag::List(pieces)) = saved.get("Children") else {
            panic!("{saved:?}");
        };
        pieces.clone()
    };
    let oak = saved(2, false, [-16, 3]);
    let dark = saved(2, true, [22, -6]);
    for line in PIECES.lines() {
        let mut words = line.splitn(3, ' ');
        let [wood, at, expected] = std::array::from_fn(|_| words.next().unwrap());
        let pieces = if wood == "mesa" { &dark } else { &oak };
        let expected: Vec<u16> = expected.encode_utf16().collect();
        let (expected, _) = snbt::parse_argument(&expected, 0).unwrap();
        assert_eq!(
            pieces[at.parse::<usize>().unwrap()],
            expected,
            "{wood} {at}"
        );
    }
}
