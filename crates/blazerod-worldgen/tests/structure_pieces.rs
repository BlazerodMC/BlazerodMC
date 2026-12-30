//! The starts and the blocks of the pieces of structures, against vanilla 26.4.1: the
//! numbers come from a Java program, outside the repository, which loads the vanilla
//! datapack, calls `Structure.generate` for the overworld, and `StructureStart.placeInChunk`
//! over a `WorldGenLevel` of its own.

use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroUsize,
    path::Path,
    sync::Arc,
};

use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, BlockState};
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
use blazerod_worldgen::{
    biome::BiomeSource,
    density::Registries,
    random::{LegacyRandom, Random, WorldgenRandom, XoroshiroRandom},
    region::{ProtoChunk, Region},
    structure::{
        BoundingBox, Facing, Piece, PieceKind, Portal, Start, StructureType, Structures, Wreck,
        nbt::{add_reference, has_start, read_start, references, write_start},
        template::Rotation,
    },
    terrain::{Biome, Terrain},
};
use serde_json::{Value, json};

mod common;
use common::Digest;

const CASES: &str = include_str!("data/structure_pieces.json");

fn cases() -> Value {
    serde_json::from_str(CASES).unwrap()
}

fn read(file: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join(file)).expect("run `cargo xtask vanilla`");
    serde_json::from_str(&text).unwrap()
}

fn int(json: &Value) -> i32 {
    i32::try_from(json.as_i64().unwrap()).unwrap()
}

fn ints<const N: usize>(json: &Value) -> [i32; N] {
    std::array::from_fn(|i| int(&json[i]))
}

/// -1 is a piece which faces no way.
fn facing(data_2d: i32) -> Option<Facing> {
    let facing = [Facing::South, Facing::West, Facing::North, Facing::East];
    usize::try_from(data_2d).ok().map(|at| facing[at])
}

fn assert_piece(piece: &Piece, bounds: &Value, data_2d: &Value) {
    let [x0, y0, z0, x1, y1, z1] = ints(bounds);
    assert_eq!(piece.bounds.min, [x0, y0, z0], "{piece:?}");
    assert_eq!(piece.bounds.max, [x1, y1, z1], "{piece:?}");
    assert_eq!(piece.facing, facing(int(data_2d)), "{piece:?}");
}

/// Every biome of the registry, without what the terrain reads of them.
fn biomes() -> Vec<Biome> {
    let biome = |name: &&str| Biome {
        name: (*name).to_owned(),
        temperature: 0.0,
        frozen: false,
    };
    WORLDGEN_BIOME.registry.entries.iter().map(biome).collect()
}

fn overworld(registries: &Registries, biomes: &[Biome]) -> BiomeSource {
    let source = json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"});
    BiomeSource::from_json(registries, &source, biomes).unwrap()
}

/// Which chunks of the overworld a structure starts in, and its box and direction there:
/// the biomes and the noise of the terrain decide it.
#[test]
fn structures_start_where_vanilla_starts_them() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let biomes = biomes();
    let source = overworld(&registries, &biomes);
    let cases = cases();
    let mut seeds: BTreeMap<i64, Vec<&Value>> = BTreeMap::new();
    for case in cases["starts"].as_array().unwrap() {
        seeds
            .entry(case[1].as_i64().unwrap())
            .or_default()
            .push(case);
    }
    let mut found = 0;
    for (seed, cases) in seeds {
        let terrain = Terrain::new(&registries, "overworld", seed, -64, 384).unwrap();
        let structures = Structures::load(&registries, &biomes).unwrap();
        let threads = NonZeroUsize::new(4).unwrap();
        let state = terrain.structures(structures, &source, [0, 0], threads);
        for case in cases {
            let name = format!("minecraft:{}", case[0].as_str().unwrap());
            let chunk = [int(&case[2]), int(&case[3])];
            let starts = terrain.structure_starts(&state, &source, chunk);
            let start = starts
                .iter()
                .find(|start| state.structures().structures[start.structure].name == name);
            let Some(expected) = case[4].as_array() else {
                assert!(start.is_none(), "{name} at {chunk:?}, seed {seed}");
                continue;
            };
            let start = start.unwrap_or_else(|| panic!("{name} at {chunk:?}, seed {seed}"));
            assert_eq!((start.chunk, start.references), (chunk, 0));
            assert_eq!(start.pieces.len(), 1);
            assert_piece(&start.pieces[0], &expected[0], &expected[1]);
            found += 1;
        }
    }
    assert!(found >= 30, "{found} starts");
}

/// The biome asked of is that at the height of the ground, not one of the column: a swamp
/// hut which wants a biome of the caves starts nowhere.
#[test]
fn the_biome_at_the_ground_decides() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let biomes = biomes();
    let source = overworld(&registries, &biomes);
    let dripstone = biomes
        .iter()
        .position(|biome| biome.name == "minecraft:dripstone_caves")
        .unwrap() as u16;
    let terrain = Terrain::new(&registries, "overworld", 1, -64, 384).unwrap();
    let mut structures = Structures::load(&registries, &biomes).unwrap();
    for structure in &mut structures.structures {
        structure.biomes = vec![dripstone];
    }
    let threads = NonZeroUsize::new(4).unwrap();
    let state = terrain.structures(structures, &source, [0, 0], threads);
    let set = |set: &blazerod_worldgen::structure::StructureSet| set.name == "minecraft:swamp_huts";
    let set = state.structures().sets.iter().position(set).unwrap();
    let chunks = (0..400).flat_map(|x| (0..40).map(move |z| [x, z]));
    let chunks = chunks.filter(|&chunk| state.is_structure_chunk(set, chunk));
    let mut caves_below = 0;
    for chunk in chunks.take(60) {
        let column = terrain.noise_biomes(&source, chunk[0], chunk[1]);
        caves_below += u32::from((-16..80).any(|y| column.get(2, y, 2) == dripstone));
        let starts = terrain.structure_starts(&state, &source, chunk);
        let hut = |start: &Start| {
            state.structures().structures[start.structure].name == "minecraft:swamp_hut"
        };
        assert!(!starts.iter().any(hut), "{chunk:?}");
    }
    assert!(caves_below > 0);
}

/// The ground the Java program builds in: stone up to a height which varies from a column
/// to the next, water up to 62 where it is lower.
fn ground(x: i32, z: i32) -> i32 {
    58 + (x * 7 + z * 13).rem_euclid(9) + ((x >> 4) * 5 + (z >> 4) * 3).rem_euclid(11)
}

fn base(x: i32, y: i32, z: i32) -> BlockState {
    let block = if y <= ground(x, z) {
        Block::STONE
    } else if y <= 62 {
        Block::WATER
    } else {
        Block::AIR
    };
    block.default_state()
}

/// A chunk with that ground.
fn proto([x, z]: [i32; 2]) -> ProtoChunk {
    let pos = ChunkPos { x, z };
    let air = Block::AIR.default_state().id();
    let sections = (0..24).map(|_| Arc::new(Section::new(air, 1)));
    let mut chunk = Chunk::new(pos, -64, sections.collect());
    for dx in 0..16 {
        for dz in 0..16 {
            let [x, z] = [pos.x * 16 + dx, pos.z * 16 + dz];
            for y in -64..=ground(x, z).max(62) {
                chunk.set_generated_block(x, y, z, base(x, y, z));
            }
        }
    }
    ProtoChunk::new(chunk)
}

/// Where the `i`th of the nine chunks around `[x, z]` is.
fn near([x, z]: [i32; 2], i: usize) -> [i32; 2] {
    [x + i as i32 % 3 - 1, z + i as i32 / 3 - 1]
}

fn around(chunk: [i32; 2]) -> [ProtoChunk; 9] {
    std::array::from_fn(|i| proto(near(chunk, i)))
}

/// What differs from the ground in the chunk decorated, sorted as `BlockPos` is.
fn changed(proto: &ProtoChunk) -> Vec<[i32; 4]> {
    let chunk = proto.chunk();
    let pos = chunk.pos();
    let mut changed = Vec::new();
    for y in -64..320 {
        for z in pos.z * 16..pos.z * 16 + 16 {
            for x in pos.x * 16..pos.x * 16 + 16 {
                let state = chunk.block(x, y, z);
                if state != base(x, y, z) {
                    changed.push([x, y, z, i32::from(state.id())]);
                }
            }
        }
    }
    changed
}

/// Every block of swamp huts in the four directions, over uneven ground and water, with
/// the height the ground gives them and the blocks left to shape.
#[test]
fn pieces_are_written_as_vanilla_writes_them() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    for case in cases()["places"].as_array().unwrap() {
        let chunk: [i32; 2] = ints(&case["chunk"]);
        let seed = case["seed"].as_i64().unwrap();
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
        random.set_large_feature_seed(seed, chunk[0], chunk[1]);
        let mut start = Start {
            structure: 0,
            chunk,
            references: 0,
            pieces: vec![Piece::swamp_hut(chunk, &mut random)],
        };
        let unspawned = PieceKind::SwampHut {
            witch: false,
            cat: false,
        };
        assert_eq!(start.pieces[0].kind, unspawned);
        let mut protos = around(chunk);
        let terrain = Terrain::new(&registries, "overworld", seed, -64, 384).unwrap();
        start.place(
            &terrain,
            &mut Region::new(&mut protos),
            &mut random,
            &|_, _, state, _, _| state,
        );
        assert_piece(&start.pieces[0], &case["box"], &case["facing"]);

        let expected: Vec<[i32; 4]> = case["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(ints)
            .collect();
        let mut blocks = changed(&protos[4]);
        blocks.sort_unstable_by_key(|&[x, y, z, _]| (y, z, x));
        assert_eq!(blocks, expected, "{chunk:?}, seed {seed}");
        let marks: Vec<[i32; 3]> = case["marks"].as_array().unwrap().iter().map(ints).collect();
        assert_eq!(protos[4].post_processing, marks, "{chunk:?}, seed {seed}");
        // The Java program marks them spawned, to have no mobs to make.
        start.pieces[0].kind = PieceKind::SwampHut {
            witch: true,
            cat: true,
        };
        assert_file(&start, StructureType::SwampHut, case);
        assert!(protos[4].fluid_ticks.is_empty() && protos[4].block_ticks.is_empty());
    }
}

/// The height of a column without its chunk, which says where a structure may start: as
/// vanilla's, and as the chunk built whole has it.
#[test]
fn a_column_has_the_height_of_vanilla() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let cases = cases();
    let mut terrain: Option<(i64, Terrain)> = None;
    for case in cases["heights"].as_array().unwrap() {
        let seed = case[0].as_i64().unwrap();
        let [x, z, height] = [int(&case[1]), int(&case[2]), int(&case[3])];
        if terrain.as_ref().is_none_or(|(held, _)| *held != seed) {
            let made = Terrain::new(&registries, "overworld", seed, -64, 384).unwrap();
            terrain = Some((seed, made));
        }
        let (_, terrain) = terrain.as_ref().unwrap();
        assert_eq!(terrain.base_height(x, z), height, "{x} {z}, seed {seed}");
        let floor = terrain.ocean_floor_height(x, z);
        assert_eq!(floor, int(&case[4]), "{x} {z}, seed {seed}");
        let chunk = terrain.chunk(x >> 4, z >> 4);
        let (x, z) = ((x & 15) as usize, (z & 15) as usize);
        let whole = chunk.height_of(x, z, |block| !terrain.is_air(block));
        assert_eq!(whole, height, "{x} {z}, seed {seed}");
    }
}

/// Desert pyramids in the four directions, dry and over water, each decorated by the four
/// chunks it is in: every block, the chests and suspicious sand with their loot and seeds.
#[test]
fn pyramids_are_written_as_vanilla_writes_them() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let cases = cases();
    let cases = cases["pyramids"].as_array().unwrap();
    assert_eq!(cases.len(), 8);
    for case in cases {
        let chunk: [i32; 2] = ints(&case["chunk"]);
        let seed = case["seed"].as_i64().unwrap();
        let terrain = Terrain::new(&registries, "overworld", seed, -64, 384).unwrap();
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
        random.set_large_feature_seed(seed, chunk[0], chunk[1]);
        let mut start = Start {
            structure: 0,
            chunk,
            references: 0,
            pieces: vec![Piece::desert_pyramid(chunk, &mut random)],
        };
        let mut world = BTreeMap::new();
        for decorated in case["order"].as_array().unwrap() {
            let decorated: [i32; 2] = ints(decorated);
            let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
                let at = near(decorated, i);
                world.remove(&at).unwrap_or_else(|| proto(at))
            });
            let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
            let [x, z] = decorated.map(|c| c * 16);
            let decoration = random.set_decoration_seed(seed, x, z);
            random.set_feature_seed(decoration, 3, 4);
            start.place(
                &terrain,
                &mut Region::new(&mut protos),
                &mut random,
                &|_, _, state, _, _| state,
            );
            for (i, proto) in protos.into_iter().enumerate() {
                world.insert(near(decorated, i), proto);
            }
        }
        let piece = &start.pieces[0];
        assert_piece(piece, &case["box"], &case["facing"]);
        let chests = [true; 4];
        assert_eq!(piece.kind, PieceKind::DesertPyramid { chests });

        let mut blocks: Vec<[i32; 4]> = world.values().flat_map(changed).collect();
        blocks.sort_unstable_by_key(|&[x, y, z, _]| (y, z, x));
        let mut digest = Digest::new();
        for block in &blocks {
            for value in block {
                digest.add(i64::from(*value) as u64);
            }
        }
        assert_eq!(
            blocks.len() as u64,
            case["count"].as_u64().unwrap(),
            "{chunk:?}"
        );
        let digest = format!("{:x}", digest.0);
        assert_eq!(digest, case["digest"].as_str().unwrap(), "{chunk:?}");

        assert_file(&start, StructureType::DesertPyramid, case);
        let loot: BTreeMap<_, _> = world.values().flat_map(|proto| &proto.loot).collect();
        let expected: BTreeMap<[i32; 3], (&str, i64)> = case["loot"]
            .as_array()
            .unwrap()
            .iter()
            .map(|loot| {
                let pos = [int(&loot[0]), int(&loot[1]), int(&loot[2])];
                (pos, (loot[3].as_str().unwrap(), loot[4].as_i64().unwrap()))
            })
            .collect();
        let loot = loot
            .into_iter()
            .map(|(&pos, loot)| (pos, (loot.table, loot.seed)));
        assert_eq!(loot.collect::<BTreeMap<_, _>>(), expected, "{chunk:?}");
        // Each has its block entity, and no other block has one.
        let entities = world.values().flat_map(|proto| &proto.block_entities);
        let entities: BTreeSet<_> = entities.copied().collect();
        assert!(entities.iter().eq(expected.keys()), "{chunk:?}");
        let marks = case["marks"].as_array().unwrap();
        assert!(marks.is_empty() && world.values().all(|p| p.post_processing.is_empty()));
    }
}

fn compound(tag: Option<&Tag>) -> &Compound {
    match tag {
        Some(Tag::Compound(found)) => found,
        other => panic!("not a compound: {other:?}"),
    }
}

/// The start as the file of its chunk holds it: the tag vanilla makes of it once placed,
/// read back as it is, and the number of its chunk in a list of references.
fn assert_file(start: &Start, kind: StructureType, case: &Value) {
    let name = "minecraft:some";
    let mut structures = Compound::new();
    write_start(&mut structures, name, start);
    let written = compound(compound(structures.get("starts")).get(name));
    let tag: Vec<u16> = case["tag"].as_str().unwrap().encode_utf16().collect();
    let (expected, _) = snbt::parse_argument(&tag, 0).unwrap();
    assert_eq!(written, compound(Some(&expected)));
    let read = read_start(&structures, name, start.structure, kind, start.chunk);
    assert_eq!(read.as_ref(), Some(start));

    let near = [start.chunk[0] + 8, start.chunk[1] - 8];
    add_reference(&mut structures, name, start.chunk);
    add_reference(&mut structures, name, start.chunk);
    let packed = vec![case["packed"].as_i64().unwrap()];
    let held = compound(structures.get("References")).get(name);
    assert_eq!(held, Some(&Tag::LongArray(packed)));
    assert_eq!(references(&structures, name, near), [start.chunk]);
}

/// A file which says what vanilla cannot have written gives no start, and what it holds
/// stays there; a reference from too far is left out.
#[test]
fn a_hostile_file_gives_no_start() {
    let chunk = [-3, 5];
    let name = "minecraft:swamp_hut";
    // One which faces west: the box of a piece with no direction would fit it.
    let mut piece = (0..).map(|seed| {
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(seed)));
        Piece::swamp_hut(chunk, &mut random)
    });
    let piece = piece
        .find(|piece| piece.facing == Some(Facing::West))
        .unwrap();
    let start = Start {
        structure: 0,
        chunk,
        references: 0,
        pieces: vec![piece],
    };
    let mut good = Compound::new();
    write_start(&mut good, name, &start);
    let read =
        |structures: &Compound| read_start(structures, name, 0, StructureType::SwampHut, chunk);
    assert_eq!(read(&good), Some(start.clone()));
    assert_eq!(
        read_start(&good, name, 0, StructureType::DesertPyramid, chunk),
        None
    );
    assert_eq!(
        read_start(&good, name, 0, StructureType::SwampHut, [-3, 6]),
        None
    );

    // The start with one key of it, or of its piece, changed.
    let changed = |of_piece: bool, key: &str, value: Tag| {
        let mut starts = compound(good.get("starts")).clone();
        let mut tag = compound(starts.get(name)).clone();
        if of_piece {
            let Some(Tag::List(children)) = tag.get("Children") else {
                panic!("no children");
            };
            let mut piece = compound(children.first()).clone();
            piece.insert(key, value);
            tag.insert("Children", Tag::List(vec![Tag::Compound(piece)]));
        } else {
            tag.insert(key, value);
        }
        starts.insert(name, Tag::Compound(tag));
        let mut structures = good.clone();
        structures.insert("starts", Tag::Compound(starts));
        structures
    };
    let [x0, z0] = chunk.map(|c| c * 16);
    let BoundingBox { min, max } = start.pieces[0].bounds;
    let boxed = |min: [i32; 3], max: [i32; 3]| Tag::IntArray([min, max].concat());
    let piece = compound(
        match compound(compound(good.get("starts")).get(name)).get("Children") {
            Some(Tag::List(children)) => children.first(),
            _ => None,
        },
    );
    let one = Tag::Compound(piece.clone());
    for (of_piece, key, value) in [
        (false, "Children", Tag::List(Vec::new())),
        (false, "Children", Tag::List(vec![one.clone(), one])),
        (false, "Children", Tag::Int(1)),
        (false, "ChunkX", Tag::Int(0)),
        (true, "id", Tag::String("minecraft:iglu".into())),
        (true, "id", Tag::Int(0)),
        (true, "O", Tag::Int(-1)),
        (true, "BB", Tag::IntArray(vec![0; 5])),
        // Of another size, elsewhere, or too far up to move.
        (true, "BB", boxed(min, [max[0] + 1_000_000, max[1], max[2]])),
        (true, "BB", boxed(min, [max[0], i32::MAX, max[2]])),
        (
            true,
            "BB",
            boxed([x0 + 16, min[1], z0], [max[0] + 16, max[1], max[2]]),
        ),
        (
            true,
            "BB",
            boxed([x0, i32::MIN, z0], [max[0], i32::MIN + 6, max[2]]),
        ),
    ] {
        let structures = changed(of_piece, key, value.clone());
        assert_eq!(read(&structures), None, "{key}: {value:?}");
        // It is still a start: none is made over it.
        assert!(has_start(&structures, name));
    }
    // Numbers of another type, and an orientation past the four, are read as vanilla does.
    let facing = start.pieces[0].facing.unwrap().data_2d();
    for value in [Tag::Long(facing.into()), Tag::Int(facing + 4)] {
        assert_eq!(read(&changed(true, "O", value)), Some(start.clone()));
    }

    let packed = |[x, z]: [i32; 2]| i64::from(x as u32) | i64::from(z) << 32;
    let sources = [[-3, 5], [5, -3], [6, 5], [-3, -4], [i32::MIN, i32::MAX]];
    let mut list: Vec<i64> = sources.map(packed).to_vec();
    list.push(packed([-3, 5]));
    let mut all = Compound::new();
    all.insert(name, Tag::LongArray(list));
    let mut structures = Compound::new();
    structures.insert("References", Tag::Compound(all));
    assert_eq!(references(&structures, name, chunk), [[-3, 5], [5, -3]]);
    assert!(references(&structures, "minecraft:none", chunk).is_empty());
}

/// The ground the Java program sinks treasures into: many blocks, chosen by position, and
/// of every ten cases one holds
/// none a chest rests on and one only at the bottom.
fn layers(salt: i64, x: i32, y: i32, z: i32) -> BlockState {
    if y > 56 + (i64::from(x) * 3 + i64::from(z) * 5 + salt).rem_euclid(7) as i32 {
        let block = if y <= 62 { Block::WATER } else { Block::AIR };
        return block.default_state();
    }
    let v = (i64::from(x) * 73_428_767)
        ^ (i64::from(y) * 912_367)
        ^ (i64::from(z) * 438_289)
        ^ (salt * 2_654_435_761);
    let mixed = (v as u64).wrapping_mul(6_364_136_223_846_793_005) >> 33;
    let mut pick = (mixed % 24) as usize;
    if pick < 5 && (salt % 10 == 9 || salt % 10 == 8 && y != -64) {
        pick += 5;
    }
    let blocks = [
        Block::STONE,
        Block::SANDSTONE,
        Block::ANDESITE,
        Block::GRANITE,
        Block::DIORITE,
        Block::SAND,
        Block::SAND,
        Block::SAND,
        Block::GRAVEL,
        Block::DIRT,
        Block::DIRT,
        Block::CLAY,
        Block::AIR,
        Block::AIR,
        Block::AIR,
        Block::WATER,
        Block::WATER,
        Block::WATER,
        Block::LAVA,
        Block::CHEST,
        Block::DEEPSLATE,
        Block::OAK_LEAVES,
        Block::SEAGRASS,
        Block::TUFF,
    ];
    blocks[pick].default_state()
}

/// Buried treasures sunk through grounds of many blocks, among them air, liquids and
/// chests: every block, where the piece goes, and the loot with its seed.
#[test]
fn treasures_are_sunk_as_vanilla_sinks_them() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let cases = cases();
    let cases = cases["treasures"].as_array().unwrap();
    assert_eq!(cases.len(), 80);
    let terrain = Terrain::new(&registries, "overworld", 1, -64, 384).unwrap();
    for (salt, case) in cases.iter().enumerate() {
        let salt = salt as i64;
        let chunk: [i32; 2] = ints(&case["chunk"]);
        let seed = case["seed"].as_i64().unwrap();
        let mut protos: [ProtoChunk; 9] = std::array::from_fn(|i| {
            let [cx, cz] = near(chunk, i);
            let air = Block::AIR.default_state().id();
            let sections = (0..24).map(|_| Arc::new(Section::new(air, 1)));
            let mut chunk = Chunk::new(ChunkPos { x: cx, z: cz }, -64, sections.collect());
            // The chunk decorated alone is read.
            if i == 4 {
                for x in cx * 16..cx * 16 + 16 {
                    for z in cz * 16..cz * 16 + 16 {
                        for y in -64..=62 {
                            chunk.set_generated_block(x, y, z, layers(salt, x, y, z));
                        }
                    }
                }
            }
            ProtoChunk::new(chunk)
        });
        let mut start = Start {
            structure: 0,
            chunk,
            references: 0,
            pieces: vec![Piece::buried_treasure(chunk)],
        };
        let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
        let [x, z] = chunk.map(|c| c * 16);
        let decoration = random.set_decoration_seed(seed, x, z);
        random.set_feature_seed(decoration, 0, 3);
        start.place(
            &terrain,
            &mut Region::new(&mut protos),
            &mut random,
            &|_, _, state, _, _| state,
        );
        assert_piece(&start.pieces[0], &case["box"], &json!(-1));

        let mut blocks = Vec::new();
        for y in -64..=80 {
            for z in z..z + 16 {
                for x in x..x + 16 {
                    let state = protos[4].chunk().block(x, y, z);
                    if state != layers(salt, x, y, z) {
                        blocks.push([x, y, z, i32::from(state.id())]);
                    }
                }
            }
        }
        let expected = case["blocks"].as_array().unwrap().iter().map(ints);
        assert_eq!(blocks, expected.collect::<Vec<[i32; 4]>>(), "case {salt}");

        // Each chest written has its block entity; a chest copied from the ground beside
        // has no loot.
        let entities = case["loot"].as_array().unwrap().iter();
        let entities = entities.map(|loot| [int(&loot[0]), int(&loot[1]), int(&loot[2])]);
        let entities: BTreeSet<[i32; 3]> = entities.collect();
        assert_eq!(protos[4].block_entities, entities, "case {salt}");
        assert_file(&start, StructureType::BuriedTreasure, case);
        let loot = protos[4].loot.iter();
        let loot: Vec<_> = loot
            .map(|(&pos, loot)| (pos, loot.table, loot.seed))
            .collect();
        let expected = case["loot"].as_array().unwrap().iter();
        let expected = expected.filter(|loot| loot[3] != "").map(|loot| {
            let pos = [int(&loot[0]), int(&loot[1]), int(&loot[2])];
            (pos, loot[3].as_str().unwrap(), loot[4].as_i64().unwrap())
        });
        assert_eq!(loot, expected.collect::<Vec<_>>(), "case {salt}");
        assert!(protos[4].post_processing.is_empty() && protos[4].fluid_ticks.is_empty());
    }
}

/// A treasure which faces a way, is not one block or is not at 9, 9 of its chunk is none
/// vanilla made.
#[test]
fn a_hostile_treasure_gives_no_start() {
    let chunk = [-3, 5];
    let name = "minecraft:buried_treasure";
    let mut start = Start {
        structure: 0,
        chunk,
        references: 0,
        pieces: vec![Piece::buried_treasure(chunk)],
    };
    let [x, z] = [-39, 89];
    for (min, max, facing, read) in [
        ([x, 40, z], [x, 40, z], None, true),
        ([x, 40, z], [x, 40, z], Some(Facing::South), false),
        ([x, 40, z], [x + 1_000_000, 40, z], None, false),
        ([x, 40, z], [x, i32::MAX, z], None, false),
        ([x - 9, 40, z - 9], [x - 9, 40, z - 9], None, false),
        ([x, i32::MIN, z], [x, i32::MIN, z], None, false),
    ] {
        start.pieces[0].bounds = BoundingBox { min, max };
        start.pieces[0].facing = facing;
        let mut structures = Compound::new();
        write_start(&mut structures, name, &start);
        let found = read_start(&structures, name, 0, StructureType::BuriedTreasure, chunk);
        assert_eq!(
            found,
            read.then(|| start.clone()),
            "{min:?} {max:?} {facing:?}"
        );
    }
}

/// The biome asked of for a treasure is that at the floor of the sea, not at the top of
/// the water. The beaches of vanilla do not change with the height there: here one biome
/// is above the ground and another below.
#[test]
fn a_treasure_asks_the_biome_at_the_floor_of_the_sea() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let biomes = biomes();
    let at = |name: &str, depth: [f64; 2]| {
        let any = [-2.0, 2.0];
        let parameters = json!({"temperature": any, "humidity": any, "continentalness": any,
            "erosion": any, "weirdness": any, "depth": depth, "offset": 0.0});
        json!({"biome": name, "parameters": parameters})
    };
    let entries = [
        at("minecraft:desert", [-2.0, -0.1]),
        at("minecraft:plains", [-0.05, 2.0]),
    ];
    let source = json!({"type": "minecraft:multi_noise", "biomes": entries});
    let source = BiomeSource::from_json(&registries, &source, &biomes).unwrap();
    let plains = biomes
        .iter()
        .position(|biome| biome.name == "minecraft:plains")
        .unwrap() as u16;
    let terrain = Terrain::new(&registries, "overworld", 1, -64, 384).unwrap();
    let mut structures = Structures::load(&registries, &biomes).unwrap();
    for structure in &mut structures.structures {
        structure.biomes = vec![plains];
    }
    let threads = NonZeroUsize::new(4).unwrap();
    let state = terrain.structures(structures, &source, [0, 0], threads);
    let sets = &state.structures().sets;
    let set =
        |set: &blazerod_worldgen::structure::StructureSet| set.name == "minecraft:buried_treasures";
    let set = sets.iter().position(set).unwrap();
    let deep = |[x, z]: [i32; 2]| {
        let [x, z] = [x * 16 + 9, z * 16 + 9];
        terrain.base_height(x, z) - terrain.ocean_floor_height(x, z) >= 24
    };
    let chunks = (0..400).flat_map(|x| (-200..200).map(move |z| [x, z]));
    let chunks = chunks.filter(|&chunk| state.is_structure_chunk(set, chunk) && deep(chunk));
    let mut found = 0;
    for chunk in chunks.take(5) {
        let starts = terrain.structure_starts(&state, &source, chunk);
        let treasure = |start: &Start| {
            state.structures().structures[start.structure].name == "minecraft:buried_treasure"
        };
        assert!(starts.iter().any(treasure), "{chunk:?}");
        found += 1;
    }
    assert_eq!(found, 5);
}

/// `seed x z none`, or `seed x z structure pieces box`: what vanilla 26.4.1 starts in
/// chunks of the overworld which the set of the mineshafts chooses.
const MINESHAFTS: &str = include_str!("data/mineshaft_starts.txt");

#[test]
fn mineshafts_start_where_vanilla_starts_them() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let biomes = biomes();
    let source = overworld(&registries, &biomes);
    let threads = NonZeroUsize::new(4).unwrap();
    let mut worlds = BTreeMap::new();
    for line in MINESHAFTS.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let seed: i64 = words[0].parse().unwrap();
        let chunk = [words[1], words[2]].map(|word| word.parse::<i32>().unwrap());
        let (terrain, state) = worlds.entry(seed).or_insert_with(|| {
            let terrain = Terrain::new(&registries, "overworld", seed, -64, 384).unwrap();
            let structures = Structures::load(&registries, &biomes).unwrap();
            let state = terrain.structures(structures, &source, [0, 0], threads);
            (terrain, state)
        });
        let starts = terrain.structure_starts(state, &source, chunk);
        let name = |start: &Start| &state.structures().structures[start.structure].name;
        let found = starts
            .iter()
            .find(|start| name(start).contains("mineshaft"));
        let Some(start) = found else {
            assert_eq!(words[3], "none", "{line}");
            continue;
        };
        let mut found = format!(
            "{} {}",
            &name(start)["minecraft:".len()..],
            start.pieces.len()
        );
        let held = start.pieces.iter().map(|piece| piece.bounds);
        let held = held.reduce(|a, b| BoundingBox {
            min: std::array::from_fn(|i| a.min[i].min(b.min[i])),
            max: std::array::from_fn(|i| a.max[i].max(b.max[i])),
        });
        let held = held.unwrap();
        for value in held.min.into_iter().chain(held.max) {
            found += &format!(" {value}");
        }
        assert_eq!(found, words[3..].join(" "), "{line}");

        // And back from the file of their chunk, as they were.
        let mut tag = Compound::new();
        write_start(&mut tag, name(start), start);
        let kind = StructureType::Mineshaft;
        let read = read_start(&tag, name(start), start.structure, kind, chunk).unwrap();
        assert_eq!(read.pieces, start.pieces, "{line}");
    }
}

/// What a file may claim of a mineshaft: nothing which vanilla cannot have made is read.
#[test]
fn a_hostile_mineshaft_gives_no_start() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let structures = Structures::load(&registries, &biomes()).unwrap();
    let index = |structure: &blazerod_worldgen::structure::Structure| {
        structure.name == "minecraft:mineshaft"
    };
    let index = structures.structures.iter().position(index).unwrap();
    let ints = |values: &[i32]| Tag::IntArray(values.to_vec());
    let piece = |id: &str, bounds: &[i32], more: &[(&str, Tag)]| {
        let mut tag = Compound::new();
        tag.insert("id", Tag::String(id.into()));
        tag.insert("BB", ints(bounds));
        tag.insert("O", Tag::Int(-1));
        for (key, value) in more {
            tag.insert(*key, value.clone());
        }
        Tag::Compound(tag)
    };
    let room = piece("minecraft:msroom", &[2, 50, 2, 12, 56, 12], &[]);
    let read = |children: Vec<Tag>| {
        let mut start = Compound::new();
        start.insert("id", Tag::String("minecraft:mineshaft".into()));
        start.insert("ChunkX", Tag::Int(0));
        start.insert("ChunkZ", Tag::Int(0));
        start.insert("Children", Tag::List(children));
        let mut starts = Compound::new();
        starts.insert("minecraft:mineshaft", Tag::Compound(start));
        let mut tag = Compound::new();
        tag.insert("starts", Tag::Compound(starts));
        let kind = StructureType::Mineshaft;
        read_start(&tag, "minecraft:mineshaft", index, kind, [0, 0])
    };
    let corridor = |bounds: &[i32], sections: i32| {
        let more = [("O", Tag::Int(0)), ("Num", Tag::Int(sections))];
        piece("minecraft:mscorridor", bounds, &more)
    };
    let fine = corridor(&[2, 50, 13, 4, 52, 22], 2);
    let start = read(vec![room.clone(), fine]).unwrap();
    assert_eq!(start.pieces.len(), 2);

    let hostile = [
        corridor(&[2, 50, 13, 4, 52, 22], 3),
        corridor(&[2, 50, 13, 4, 52, 17], i32::MAX),
        corridor(&[200, 50, 13, 202, 52, 22], 2),
        corridor(&[2, 5000, 13, 4, 5002, 22], 2),
        piece("minecraft:msstairs", &[2, 50, 13, 4, 57, 21], &[]),
        piece("minecraft:mscrossing", &[2, 50, 13, 90, 52, 90], &[]),
        piece("minecraft:shwp", &[2, 50, 13, 4, 52, 22], &[]),
        room_of(&piece, &[2, 50, 2, 3000, 56, 3000], Vec::new()),
        room_of(
            &piece,
            &[2, 50, 2, 12, 56, 12],
            vec![ints(&[2, 50, 2, 3, 51, 3]); 17],
        ),
        room_of(
            &piece,
            &[2, 50, 2, 12, 56, 12],
            vec![ints(&[-900, 50, 2, 900, 51, 3])],
        ),
        // Each of its own size, and near: too large for what vanilla makes.
        corridor(&[2, 50, 13, 4, 52, 37], 5),
        room_of(&piece, &[2, 50, 2, 21, 56, 12], Vec::new()),
        Tag::Int(1),
    ];
    for child in hostile {
        assert!(
            read(vec![room.clone(), child.clone()]).is_none(),
            "{child:?}"
        );
    }
    assert!(read(vec![room.clone(); 3000]).is_none());
    assert!(read(Vec::new()).is_none());
    // The room is where the chunk of the start puts it.
    let moved = piece("minecraft:msroom", &[3, 50, 2, 13, 56, 12], &[]);
    assert!(read(vec![moved]).is_none());
}

fn room_of(
    piece: &impl Fn(&str, &[i32], &[(&str, Tag)]) -> Tag,
    bounds: &[i32],
    entrances: Vec<Tag>,
) -> Tag {
    piece(
        "minecraft:msroom",
        bounds,
        &[("Entrances", Tag::List(entrances))],
    )
}

/// A structure reads one column of the biomes of its chunk, made on its own.
#[test]
fn a_column_of_biomes_is_that_of_its_chunk() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let biomes = biomes();
    let source = overworld(&registries, &biomes);
    let terrain = Terrain::new(&registries, "overworld", 1, -64, 384).unwrap();
    let mut found = BTreeSet::new();
    for chunk in (-40..40).map(|i| [i * 13, i * -7 + 3]) {
        let whole = terrain.noise_biomes(&source, chunk[0], chunk[1]);
        for [x, z] in [[2, 0], [2, 2]] {
            let column = terrain.biome_column(&source, [chunk[0] * 4 + x, chunk[1] * 4 + z]);
            let expected: Vec<u16> = (-16..80).map(|y| whole.get(x, y, z)).collect();
            assert_eq!(column, expected, "{chunk:?} {x} {z}");
            found.extend(column);
        }
    }
    assert!(found.len() > 10, "{found:?}");
}

/// Where the wrecks of the overworld start, on the beach or under the sea, as which
/// template turned how. The last case has a cave biome on the floor of its sea and an
/// ocean at its surface: it starts none.
#[test]
fn shipwrecks_start_where_vanilla_starts_them() {
    let registries = Registries::from_entries(&read("datapack_entries.json")).unwrap();
    let biomes = biomes();
    let source = overworld(&registries, &biomes);
    let cases = include_str!("data/shipwreck_starts.json");
    let cases: Vec<Vec<Value>> = serde_json::from_str(cases).unwrap();
    let mut seeds: BTreeMap<i64, Vec<&Vec<Value>>> = BTreeMap::new();
    for case in &cases {
        seeds
            .entry(case[0].as_i64().unwrap())
            .or_default()
            .push(case);
    }
    let turns = [
        ("NONE", Rotation::None),
        ("CLOCKWISE_90", Rotation::Quarter),
        ("CLOCKWISE_180", Rotation::Half),
        ("COUNTERCLOCKWISE_90", Rotation::ThreeQuarters),
    ];
    for (seed, cases) in seeds {
        let terrain = Terrain::new(&registries, "overworld", seed, -64, 384).unwrap();
        let structures = Structures::load(&registries, &biomes).unwrap();
        let threads = NonZeroUsize::new(4).unwrap();
        let state = terrain.structures(structures, &source, [0, 0], threads);
        for case in cases {
            let chunk = [int(&case[1]), int(&case[2])];
            let starts = terrain.structure_starts(&state, &source, chunk);
            let wreck = starts.iter().find_map(|start| {
                let kind = &state.structures().structures[start.structure];
                (kind.kind == StructureType::Shipwreck).then_some((start, kind))
            });
            let Some(beached) = case.get(3).and_then(Value::as_i64) else {
                assert!(wreck.is_none(), "{chunk:?}, seed {seed}");
                continue;
            };
            let (start, structure) = wreck.unwrap_or_else(|| panic!("{chunk:?}, seed {seed}"));
            assert_eq!(structure.beached, beached == 1, "{chunk:?}");
            let PieceKind::Shipwreck(wreck) = start.pieces[0].kind else {
                panic!("not a wreck");
            };
            assert_eq!(wreck.template, case[4].as_str().unwrap());
            let turn = turns
                .iter()
                .find(|turn| turn.0 == case[5].as_str().unwrap());
            assert_eq!(wreck.rotation, turn.unwrap().1);
            let BoundingBox { min, max } = start.pieces[0].bounds;
            let got = [min[0], min[2], max[0], max[2]];
            assert_eq!(got, [6, 7, 8, 9].map(|i| int(&case[i])));
        }
    }
}

/// A wreck a file holds is read only if vanilla could have made it.
#[test]
fn a_wreck_vanilla_cannot_have_made_is_not_read() {
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(1)));
    let piece = Wreck::start([2, -3], false, &mut random).unwrap();
    let start = Start {
        structure: 0,
        chunk: [2, -3],
        references: 0,
        pieces: vec![piece],
    };
    let mut held = Compound::new();
    write_start(&mut held, "test:wreck", &start);
    let read =
        |held: &Compound| read_start(held, "test:wreck", 0, StructureType::Shipwreck, [2, -3]);
    assert_eq!(read(&held), Some(start));
    let text = |held: &Compound| snbt::to_string(&Tag::Compound(held.clone()));
    let written = text(&held);
    for (from, to) in [
        ("TPX:32", "TPX:33"),
        ("TPZ:-48", "TPZ:-32"),
        ("TPY:90", "TPY:5000"),
        ("TPY:90", "TPY:-5000"),
        ("TPY:90", "TPY:2147483647"),
        ("shipwreck/", "igloo/"),
        ("Rot:\"", "Rot:\"X"),
    ] {
        assert!(written.contains(from), "{from} in {written}");
        let changed: Vec<u16> = written.replace(from, to).encode_utf16().collect();
        let (Tag::Compound(changed), _) = snbt::parse_argument(&changed, 0).unwrap() else {
            panic!("not a compound");
        };
        assert_eq!(read(&changed), None, "{to}");
    }
}

/// [`biomes`] with their temperatures, which say whether a portal is cold.
fn temperate_biomes(entries: &Value) -> Vec<Biome> {
    let mut biomes = biomes();
    for biome in &mut biomes {
        let json = entries["worldgen/biome"][&biome.name].as_str().unwrap();
        let json: Value = serde_json::from_str(json).unwrap();
        biome.temperature = json["temperature"].as_f64().unwrap() as f32;
        biome.frozen = json["temperature_modifier"] == "frozen";
    }
    biomes
}

/// Where the ruined portals of the overworld start, on or under the ground, as which
/// template turned how, with an air pocket or not and cold or not.
#[test]
fn ruined_portals_start_where_vanilla_starts_them() {
    let entries = read("datapack_entries.json");
    let registries = Registries::from_entries(&entries).unwrap();
    let biomes = temperate_biomes(&entries);
    let source = overworld(&registries, &biomes);
    let cases: Vec<Vec<Value>> =
        serde_json::from_str(include_str!("data/portal_starts.json")).unwrap();
    let turns = [
        ("NONE", Rotation::None),
        ("CLOCKWISE_90", Rotation::Quarter),
        ("CLOCKWISE_180", Rotation::Half),
        ("COUNTERCLOCKWISE_90", Rotation::ThreeQuarters),
    ];
    let seed = cases[0][0].as_i64().unwrap();
    let terrain = Terrain::new(&registries, "overworld", seed, -64, 384).unwrap();
    let structures = Structures::load(&registries, &biomes).unwrap();
    let threads = NonZeroUsize::new(4).unwrap();
    let state = terrain.structures(structures, &source, [0, 0], threads);
    let mut wrong = Vec::new();
    for case in &cases {
        assert_eq!(case[0].as_i64(), Some(seed));
        let chunk = [int(&case[1]), int(&case[2])];
        let name = format!("minecraft:{}", case[3].as_str().unwrap());
        let starts = terrain.structure_starts(&state, &source, chunk);
        let found = starts.iter().find_map(|start| {
            let structure = &state.structures().structures[start.structure];
            match start.pieces[0].kind {
                PieceKind::RuinedPortal(portal) => Some((structure, portal)),
                _ => None,
            }
        });
        let Some((structure, portal)) = found else {
            wrong.push(format!("{case:?}: none"));
            continue;
        };
        let turn = turns.iter().find(|turn| turn.1 == portal.rotation).unwrap();
        let got = (
            structure.name.clone(),
            portal.position[1],
            portal.template,
            turn.0,
            portal.mirrored,
            portal.air_pocket,
            portal.cold,
        );
        let expected = (
            name,
            int(&case[4]),
            case[5].as_str().unwrap(),
            case[6].as_str().unwrap(),
            case[7] == "FRONT_BACK",
            case[8] == true,
            case[9] == true,
        );
        if got != expected {
            wrong.push(format!("{case:?}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The portal of `chunk` with the one setup of a pack in the standard structure.
fn portal_of_a_setup(
    placement: &str,
    air_pocket: f64,
    can_be_cold: bool,
    seed: i64,
    chunk: [i32; 2],
) -> Option<Portal> {
    let mut entries = read("datapack_entries.json");
    let name = "minecraft:ruined_portal";
    let text = entries["worldgen/structure"][name].as_str().unwrap();
    let mut json: Value = serde_json::from_str(text).unwrap();
    json["setups"] = json!([{"placement": placement, "air_pocket_probability": air_pocket,
        "mossiness": 0.2, "overgrown": false, "vines": false, "can_be_cold": can_be_cold,
        "replace_with_blackstone": false, "weight": 1.0}]);
    entries["worldgen/structure"][name] = Value::String(json.to_string());
    let registries = Registries::from_entries(&entries).unwrap();
    let biomes = temperate_biomes(&entries);
    let source = overworld(&registries, &biomes);
    let terrain = Terrain::new(&registries, "overworld", seed, -64, 384).unwrap();
    let structures = Structures::load(&registries, &biomes).unwrap();
    let threads = NonZeroUsize::new(4).unwrap();
    let state = terrain.structures(structures, &source, [0, 0], threads);
    let starts = terrain.structure_starts(&state, &source, chunk);
    starts.iter().find_map(|start| {
        let found = &state.structures().structures[start.structure];
        match start.pieces[0].kind {
            PieceKind::RuinedPortal(portal) if found.name == name => Some(portal),
            _ => None,
        }
    })
}

/// The heights of the placements which the overworld of vanilla gives no portal, or few:
/// vanilla's for a structure of one setup.
#[test]
fn a_portal_of_every_placement_is_as_high_as_vanillas() {
    let cases: Vec<(String, f64, i64, i32, i32, i32)> =
        serde_json::from_str(include_str!("data/portal_heights.json")).unwrap();
    let mut wrong = Vec::new();
    for case in &cases {
        let (placement, air_pocket, seed, x, z, y) = case;
        let portal = portal_of_a_setup(placement, *air_pocket, true, *seed, [*x, *z]);
        let got = portal.map(|portal| portal.position[1]);
        if got != Some(*y) {
            wrong.push(format!("{case:?}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A portal which may not be cold is not, where one which may is.
#[test]
fn a_portal_which_may_not_be_cold_is_not() {
    let cold =
        |may| portal_of_a_setup("on_land_surface", 0.0, may, 7531, [-355, -269]).map(|p| p.cold);
    assert_eq!((cold(true), cold(false)), (Some(true), Some(false)));
}
