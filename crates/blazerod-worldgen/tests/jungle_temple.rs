//! Jungle temples against vanilla 26.4.1: `xtask/java/StructureVectors.java` builds the
//! piece with vanilla's own `JungleTemplePiece` and calls `postProcess` over a world of its
//! own, chunk after chunk, on the ground of `ground`. `data/jungle_temple_blocks.txt`:
//! seed, chunk, how many lines the program printed of what was written, and their digest.

use std::{
    collections::{BTreeSet, HashMap},
    fmt::Write as _,
    path::Path,
    sync::Arc,
};

use blazerod_data::{Block, BlockState};
use blazerod_nbt::{Compound, Tag};
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
use blazerod_worldgen::{
    density::Registries,
    random::{LegacyRandom, Random, WorldgenRandom, XoroshiroRandom},
    region::{ProtoChunk, Region},
    structure::{
        Piece, Start, StructureType,
        nbt::{read_start, write_start},
    },
    terrain::Terrain,
};

const CASES: &str = include_str!("data/jungle_temple_blocks.txt");
/// The heights between which the temples of these cases are.
const HEIGHTS: [i32; 2] = [40, 100];

fn surface(x: i32, z: i32) -> i32 {
    70 + ((x >> 2) * 3 + (z >> 2) * 5).rem_euclid(9)
}

/// Air, water and stone, mixed, under an uneven floor of stone.
fn ground(x: i32, y: i32, z: i32) -> BlockState {
    let top = surface(x, z);
    let block = if y > top {
        Block::AIR
    } else if y == top {
        Block::STONE
    } else {
        let [x, y, z] = [x, y, z].map(i64::from);
        let h = x.wrapping_mul(73_428_767) ^ y.wrapping_mul(9_122_713) ^ z.wrapping_mul(42_317_861);
        match (h ^ ((h as u64) >> 13) as i64).rem_euclid(8) {
            0..=2 => Block::AIR,
            3 => Block::WATER,
            _ => Block::STONE,
        }
    };
    block.default_state()
}

fn proto(x: i32, z: i32) -> ProtoChunk {
    let sections = (0..24).map(|_| Arc::new(Section::new(0, 1)));
    let mut chunk = Chunk::new(ChunkPos { x, z }, -64, sections.collect());
    for y in HEIGHTS[0]..=HEIGHTS[1] {
        for bz in z * 16..z * 16 + 16 {
            for bx in x * 16..x * 16 + 16 {
                chunk.set_generated_block(bx, y, bz, ground(bx, y, bz));
            }
        }
    }
    ProtoChunk::new(chunk)
}

fn started(seed: i64, chunk: [i32; 2]) -> Start {
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
    random.set_large_feature_seed(seed, chunk[0], chunk[1]);
    Start {
        structure: 0,
        chunk,
        references: 0,
        pieces: vec![Piece::jungle_temple(chunk, &mut random)],
    }
}

/// The piece as the file of its chunk holds it, in the words of the Java program.
fn saved(start: &Start) -> String {
    let mut held = Compound::new();
    write_start(&mut held, "test:hold", start);
    let tag = |compound: &Compound, key: &str| match compound.get(key) {
        Some(Tag::Compound(found)) => found.clone(),
        _ => panic!("{key}"),
    };
    let started = tag(&tag(&held, "starts"), "test:hold");
    let Some(Tag::List(children)) = started.get("Children") else {
        panic!("no children");
    };
    let Some(Tag::Compound(piece)) = children.first() else {
        panic!("no piece");
    };
    let text = |key: &str| match piece.get(key) {
        Some(Tag::String(value)) => value.to_string_lossy().to_string(),
        Some(Tag::Byte(value)) => format!("{value}b"),
        Some(Tag::Int(value)) => value.to_string(),
        _ => panic!("{key}"),
    };
    let Some(Tag::IntArray(bounds)) = piece.get("BB") else {
        panic!("no box");
    };
    let mut line = format!("p {}", text("id").replace("minecraft:", ""));
    for value in bounds {
        let _ = write!(line, " {value}");
    }
    let _ = write!(line, " {} {}", text("O"), text("GD"));
    let mut keys: Vec<String> = piece
        .iter()
        .map(|(key, _)| key.to_string_lossy().to_string())
        .filter(|key| !["id", "BB", "O", "GD"].contains(&key.as_str()))
        .collect();
    keys.sort_unstable();
    for key in keys {
        let _ = write!(line, " {key}={}", text(&key));
    }
    // What is written reads back.
    let read = read_start(
        &held,
        "test:hold",
        0,
        StructureType::JungleTemple,
        start.chunk,
    );
    assert_eq!(read.as_ref(), Some(start));
    line
}

/// Writes a temple chunk after chunk: the lines the Java program prints.
fn written(terrain: &Terrain, seed: i64, chunk: [i32; 2]) -> Vec<String> {
    let mut start = started(seed, chunk);
    let all = start.bounds().unwrap();
    let mut world = HashMap::new();
    for x in all.min[0] >> 4..=all.max[0] >> 4 {
        for z in all.min[2] >> 4..=all.max[2] >> 4 {
            let at = |i: usize| (x + i as i32 % 3 - 1, z + i as i32 / 3 - 1);
            let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
                let (x, z) = at(i);
                world.remove(&(x, z)).unwrap_or_else(|| proto(x, z))
            });
            let mixed = seed
                .wrapping_add(i64::from(x).wrapping_mul(341_873_128_712))
                .wrapping_add(i64::from(z).wrapping_mul(132_897_987_541));
            let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(mixed)));
            start.place(
                terrain,
                &mut Region::new(&mut protos),
                &mut random,
                &|_, _, state, _, _| state,
            );
            for (i, proto) in protos.into_iter().enumerate() {
                world.insert(at(i), proto);
            }
        }
    }
    let mut blocks = Vec::new();
    let [mut ticks, mut marks, mut held] = [const { BTreeSet::new() }; 3];
    for proto in world.values() {
        let ChunkPos { x: cx, z: cz } = proto.chunk().pos();
        for y in HEIGHTS[0]..=HEIGHTS[1] {
            for z in cz * 16..cz * 16 + 16 {
                for x in cx * 16..cx * 16 + 16 {
                    let state = proto.chunk().block(x, y, z);
                    if state != ground(x, y, z) {
                        blocks.push(([y, z, x], state.id()));
                    }
                }
            }
        }
        let at = |[x, y, z]: [i32; 3]| format!("{x} {y} {z}");
        ticks.extend(proto.fluid_ticks.iter().map(|t| format!("t {}", at(t.0))));
        marks.extend(
            proto
                .post_processing
                .iter()
                .map(|&p| format!("m {}", at(p))),
        );
        let loot = proto.loot.iter();
        held.extend(loot.map(|(&p, l)| format!("c {} {} {}", at(p), l.table, l.seed)));
    }
    blocks.sort_unstable();
    let blocks = blocks
        .into_iter()
        .map(|([y, z, x], state)| format!("b {x} {y} {z} {state}"));
    let mut lines: Vec<String> = blocks.chain(ticks).chain(marks).chain(held).collect();
    lines.push(saved(&start));
    lines
}

fn terrain() -> Terrain {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    let registries = Registries::from_entries(&serde_json::from_str(&text).unwrap()).unwrap();
    Terrain::new(&registries, "overworld", 0, -64, 384).unwrap()
}

/// Every block, tick, mark, chest and dispenser with its seed, and what the piece saves,
/// of temples facing each way.
#[test]
fn jungle_temples_are_written_as_vanilla_writes_them() {
    let terrain = terrain();
    let mut faced = BTreeSet::new();
    for line in CASES.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let [seed, x, z, count] = [0, 1, 2, 3].map(|i| words[i].parse::<i64>().unwrap());
        let chunk = [x as i32, z as i32];
        faced.insert(started(seed, chunk).pieces[0].facing.map(|f| f.data_2d()));
        let lines = written(&terrain, seed, chunk);
        assert_eq!(lines.len() as i64, count, "{line}");
        let bytes = lines.iter().flat_map(|l| l.bytes().chain(*b"\n"));
        let digest = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
        assert_eq!(format!("{digest:016x}"), words[4], "{line}");
    }
    assert_eq!(faced.len(), 4, "{faced:?}");
}
