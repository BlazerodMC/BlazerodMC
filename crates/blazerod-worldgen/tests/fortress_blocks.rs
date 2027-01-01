//! The blocks of nether fortresses against vanilla 26.4.1: the mode `fortress` of
//! `xtask/java/StructureVectors.java` lays the pieces with vanilla's own
//! `NetherFortressStructure` and calls `postProcess` of each over a world of its own, chunk
//! after chunk, on the ground of `ground`. `data/fortress_blocks.txt`: seed, chunk, how
//! many lines the program printed of what was written, and their digest. The four cases hold
//! every piece turned every way.
//! Of what the program prints, the count and the digest leave out the `l` lines, and keep
//! of the `p` lines only those with `Mob` or `Chest`, as
//! `p <min x> <min y> <min z> Mob=..` or `Chest=..`.

use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
    sync::Arc,
};

use blazerod_data::{Block, BlockState};
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
use blazerod_worldgen::{
    density::Registries,
    random::{Random, WorldgenRandom, XoroshiroRandom},
    region::{ProtoChunk, Region},
    structure::{FortressPart, PieceKind, Start, fortress},
    terrain::Terrain,
};

const CASES: &str = include_str!("data/fortress_blocks.txt");

/// Air, water and stone, mixed, so that what a piece leaves or overwrites shows.
fn ground(x: i32, y: i32, z: i32) -> BlockState {
    let [x, y, z] = [x, y, z].map(i64::from);
    let h = x.wrapping_mul(73_428_767) ^ y.wrapping_mul(9_122_713) ^ z.wrapping_mul(42_317_861);
    let block = match (h ^ ((h as u64) >> 13) as i64).rem_euclid(8) {
        0..=2 => Block::AIR,
        3 => Block::WATER,
        _ => Block::STONE,
    };
    block.default_state()
}

/// A chunk of that ground between two heights.
fn proto(x: i32, z: i32, [low, high]: [i32; 2]) -> ProtoChunk {
    let sections = (0..24).map(|_| Arc::new(Section::new(0, 1)));
    let mut chunk = Chunk::new(ChunkPos { x, z }, -64, sections.collect());
    for y in low..=high {
        for bz in z * 16..z * 16 + 16 {
            for bx in x * 16..x * 16 + 16 {
                chunk.set_generated_block(bx, y, bz, ground(bx, y, bz));
            }
        }
    }
    ProtoChunk::new(chunk)
}

/// Lays a fortress and writes it chunk after chunk: the lines the Java program prints.
fn written(terrain: &Terrain, seed: i64, chunk: [i32; 2]) -> Vec<String> {
    let mut start = Start {
        structure: 0,
        chunk,
        references: 0,
        pieces: fortress(seed, chunk),
    };
    let all = start.bounds().unwrap();
    // The pillars go down far below the pieces.
    let height = [-64, all.max[1]];
    let near = |axis: usize, c: i32| {
        (all.min[axis] >> 4..=all.max[axis] >> 4).filter(move |&x| (x - c).abs() <= 8)
    };
    let mut world = HashMap::new();
    for x in near(0, chunk[0]) {
        for z in near(2, chunk[1]) {
            let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
                let at = (x + i as i32 % 3 - 1, z + i as i32 / 3 - 1);
                world
                    .remove(&at)
                    .unwrap_or_else(|| proto(at.0, at.1, height))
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
                let at = (x + i as i32 % 3 - 1, z + i as i32 / 3 - 1);
                world.insert(at, proto);
            }
        }
    }
    let mut blocks = Vec::new();
    let [mut ticks, mut marks, mut held] = [const { BTreeSet::new() }; 3];
    for proto in world.values() {
        let ChunkPos { x: cx, z: cz } = proto.chunk().pos();
        for y in height[0]..=height[1] {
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
        for (&pos, &spawner) in &proto.spawners {
            assert_eq!(spawner, "minecraft:blaze");
            held.insert(format!("s {}", at(pos)));
        }
    }
    // What the pieces have still to make, as they save it, in their order.
    let mut unmade = Vec::new();
    for piece in &start.pieces {
        let [x, y, z] = piece.bounds.min;
        let PieceKind::Fortress(part) = &piece.kind else {
            panic!("a piece of another structure");
        };
        let left = match *part {
            FortressPart::MonsterThrone { spawner } => ("Mob", spawner),
            FortressPart::RightTurn { chest } | FortressPart::LeftTurn { chest } => {
                ("Chest", chest)
            }
            _ => continue,
        };
        unmade.push(format!("p {x} {y} {z} {}={}b", left.0, u8::from(left.1)));
    }
    blocks.sort_unstable();
    let blocks = blocks
        .into_iter()
        .map(|([y, z, x], state)| format!("b {x} {y} {z} {state}"));
    blocks
        .chain(ticks)
        .chain(marks)
        .chain(held)
        .chain(unmade)
        .collect()
}

fn terrain() -> Terrain {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    let registries = Registries::from_entries(&serde_json::from_str(&text).unwrap()).unwrap();
    Terrain::new(&registries, "overworld", 0, -64, 384).unwrap()
}

/// Every block, tick, mark, chest, its seed, and spawner of whole fortresses.
#[test]
fn fortresses_are_written_as_vanilla_writes_them() {
    let terrain = terrain();
    let mut checked = 0;
    for line in CASES.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let [seed, x, z, count] = [0, 1, 2, 3].map(|i| words[i].parse::<i64>().unwrap());
        let lines = written(&terrain, seed, [x as i32, z as i32]);
        assert_eq!(lines.len() as i64, count, "{line}");
        let bytes = lines.iter().flat_map(|l| l.bytes().chain(*b"\n"));
        let digest = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
        });
        assert_eq!(format!("{digest:016x}"), words[4], "{line}");
        checked += 1;
    }
    assert_eq!(checked, 4);
}
