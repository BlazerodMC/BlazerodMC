//! Placing templates, against vanilla 26.4.1: the numbers come from a Java program, outside
//! the repository, which calls `StructureTemplate.placeInWorld` over a `WorldGenLevel` of
//! its own, chunk by chunk, with the settings of a shipwreck; and of whole shipwrecks, with
//! `ShipwreckPiece.postProcess`, of whole ocean ruins with `OceanRuinPiece.postProcess`, of
//! whole igloos with `IglooPiece.postProcess` and of whole ruined portals with
//! `RuinedPortalPiece.postProcess`.

use std::{collections::BTreeMap, fmt::Write as _, sync::Arc};

use blazerod_data::{Block, BlockState};
use blazerod_game::generation::templates::connect;
use blazerod_nbt::{Compound, Tag, snbt};
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
use blazerod_worldgen::{
    density::Registries,
    feature::Level,
    random::{LegacyRandom, Random, RandomSource, WorldgenRandom, XoroshiroRandom},
    region::{ProtoChunk, Region},
    structure::{
        BoundingBox, Igloo, Piece, PieceKind, Ruin, RuinConfig, Start, StructureType, Wreck, nbt,
        template::{Mirror, Placer, Rotation, Settings, by_name},
    },
    terrain::Terrain,
};

fn hash(x: i32, y: i32, z: i32) -> u32 {
    let mut h =
        x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ z.wrapping_mul(2_147_483_647);
    h ^= (h as u32 >> 13) as i32;
    h = h.wrapping_mul(1_274_126_177);
    h as u32 ^ (h as u32 >> 16)
}

/// The ground the Java program builds in: uneven, with caves, water below 63 where the
/// ground is low, pockets of it, and blocks fences and stairs join.
fn base(x: i32, y: i32, z: i32) -> BlockState {
    let ground = 58 + ((x >> 3) * 5 + (z >> 3) * 3).rem_euclid(17);
    let block = if y > ground {
        if y <= 62 { Block::WATER } else { Block::AIR }
    } else if hash(x >> 3, y >> 2, z >> 3) % 100 < 18 {
        Block::AIR
    } else {
        match hash(x >> 2, y >> 2, z >> 2) % 256 {
            0 => Block::WATER,
            2..10 => Block::GRAVEL,
            10..14 => Block::SAND,
            14..18 => Block::OAK_PLANKS,
            18..20 => Block::DARK_OAK_PLANKS,
            1 => Block::LAVA,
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

fn proto(at: [i32; 2]) -> ProtoChunk {
    proto_of(at, base)
}

/// A chunk of `ground` between heights 32 and 96.
fn proto_of([x, z]: [i32; 2], ground: fn(i32, i32, i32) -> BlockState) -> ProtoChunk {
    let air = Block::AIR.default_state().id();
    let sections = (0..24).map(|_| Arc::new(Section::new(air, 1)));
    let mut chunk = Chunk::new(ChunkPos { x, z }, -64, sections.collect());
    for x in x * 16..x * 16 + 16 {
        for z in z * 16..z * 16 + 16 {
            for y in 32..96 {
                chunk.set_generated_block(x, y, z, ground(x, y, z));
            }
        }
    }
    ProtoChunk::new(chunk)
}

/// What the Java program writes of a case, hashed, and the blocks it changed.
fn placed(placer: &Placer, name: &str, settings: &Settings) -> (usize, String) {
    let template = by_name(&format!("minecraft:shipwreck/{name}")).unwrap();
    let all = settings.bounds(template);
    let mut chunks: BTreeMap<[i32; 2], ProtoChunk> = BTreeMap::new();
    let mut text = String::new();
    for x in all.min[0] >> 4..=all.max[0] >> 4 {
        for z in all.min[2] >> 4..=all.max[2] >> 4 {
            let keys: [[i32; 2]; 9] =
                std::array::from_fn(|i| [x + i as i32 % 3 - 1, z + i as i32 / 3 - 1]);
            let mut near = keys.map(|at| chunks.remove(&at).unwrap_or_else(|| proto(at)));
            let bounds = BoundingBox {
                min: [x * 16, -63, z * 16],
                max: [x * 16 + 15, 319, z * 16 + 15],
            };
            let source = Random::Xoroshiro(XoroshiroRandom::new(0));
            let mut random = WorldgenRandom::new(source);
            let seed = random.set_decoration_seed(1, x * 16, z * 16);
            random.set_feature_seed(seed, 0, 3);
            let mut region = Region::new(&mut near);
            placer.place(
                &mut region,
                template,
                settings,
                Some(bounds),
                &mut random,
                &connect,
            );
            writeln!(text, "C {x} {z} {}", random.next_long()).unwrap();
            for ([x, y, z], metadata) in settings.markers(template, bounds) {
                writeln!(text, "K {x} {y} {z} {metadata}").unwrap();
            }
            chunks.extend(keys.into_iter().zip(near));
        }
    }
    for chunk in chunks.values() {
        for ([x, y, z], _) in &chunk.fluid_ticks {
            writeln!(text, "T {x} {y} {z} fluid").unwrap();
        }
        for ([x, y, z], block) in &chunk.block_ticks {
            let block = block.name().trim_start_matches("minecraft:");
            writeln!(text, "T {x} {y} {z} {block}").unwrap();
        }
    }
    let mut changed = 0;
    for y in all.min[1] - 2..=all.max[1] + 2 {
        for z in all.min[2] - 2..=all.max[2] + 2 {
            for x in all.min[0] - 2..=all.max[0] + 2 {
                let Some(chunk) = chunks.get(&[x >> 4, z >> 4]) else {
                    continue;
                };
                let state = block_of(chunk, [x, y, z]);
                if state != base(x, y, z) {
                    changed += 1;
                    writeln!(text, "B {x} {y} {z} {}", state.id()).unwrap();
                }
            }
        }
    }
    (changed, digest(&text))
}

/// FNV-1a.
fn digest(text: &str) -> String {
    let digest = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    });
    format!("{digest:016x}")
}

fn block_of(chunk: &ProtoChunk, [x, y, z]: [i32; 3]) -> BlockState {
    chunk.chunk().block(x, y, z)
}

/// Template, rotation, mirror, position, blocks changed and digest.
type Case = (String, usize, usize, i32, i32, i32, usize, String);

#[test]
fn templates_are_placed_as_vanilla_places_them() {
    let cases: Vec<Case> = serde_json::from_str(include_str!("data/templates.json")).unwrap();
    let placer = Placer::load().unwrap();
    let mirrors = [Mirror::None, Mirror::LeftRight, Mirror::FrontBack];
    let rotations = [
        Rotation::None,
        Rotation::Quarter,
        Rotation::Half,
        Rotation::ThreeQuarters,
    ];
    let mut wrong = Vec::new();
    for (name, rotation, mirror, x, y, z, changed, digest) in cases {
        let settings = Settings {
            mirror: mirrors[mirror],
            rotation: rotations[rotation],
            pivot: [4, 0, 15],
            position: [x, y, z],
            ignored: &[Block::AIR, Block::STRUCTURE_BLOCK],
            own_random: false,
            processors: &[],
            archaeology: None,
            waterlogging: true,
        };
        let got = placed(&placer, &name, &settings);
        if got != (changed, digest) {
            wrong.push(format!("{name} {rotation} {mirror}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Without bounds all of the template is written, and lava around a block which holds
/// water does not get into it.
#[test]
fn a_template_is_placed_whole_without_bounds() {
    let template = by_name("minecraft:shipwreck/with_mast").unwrap();
    let settings = Settings {
        mirror: Mirror::None,
        rotation: Rotation::None,
        pivot: [0; 3],
        position: [2, 100, 2],
        ignored: &[Block::AIR, Block::STRUCTURE_BLOCK],
        own_random: false,
        processors: &[],
        archaeology: None,
        waterlogging: true,
    };
    let mut near = std::array::from_fn(|i| proto([i as i32 % 3 - 1, i as i32 / 3 - 1]));
    let mut region = Region::new(&mut near);
    let all = settings.bounds(template);
    let lava = Block::LAVA.default_state();
    for y in all.min[1]..=all.max[1] {
        for z in all.min[2]..=all.max[2] {
            region.set_block([all.min[0] - 1, y, z], lava, 2);
        }
    }
    let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
    let placer = Placer::load().unwrap();
    placer.place(
        &mut region,
        template,
        &settings,
        None,
        &mut random,
        &connect,
    );
    let mut placed = 0;
    let mut wet = 0;
    for y in all.min[1]..=all.max[1] {
        for z in all.min[2]..=all.max[2] {
            for x in all.min[0]..=all.max[0] {
                let state = region.block([x, y, z]);
                placed += usize::from(state != Block::AIR.default_state());
                wet += usize::from(state.properties().any(|p| p == ("waterlogged", "true")));
            }
        }
    }
    let ignored = |state: u16| {
        let state = BlockState::from_id(state).unwrap();
        settings.ignored.contains(&state.block())
    };
    let kept = template
        .blocks
        .iter()
        .filter(|block| !ignored(template.palettes[0][usize::from(block.1)][0]));
    assert_eq!(placed, kept.count());
    assert_eq!(wet, 0);
}

/// The kind, seed and chunk of a wreck, then what vanilla makes of it: template, turn,
/// height, blocks changed, chests with loot and digest.
type Wrecked = (
    String,
    i64,
    i32,
    i32,
    String,
    String,
    i32,
    usize,
    usize,
    String,
);

/// What a wreck made: template, turn, height, blocks changed, chests with loot, digest.
type Wrought = (String, String, i32, usize, usize, String);

/// What the Java program writes of a whole wreck, its start saved and read back between
/// two chunks, as over a restart. Then the start itself.
fn wrecked(terrain: &Terrain, case: &Wrecked) -> (Wrought, Start) {
    let &(ref kind, seed, cx, cz, ..) = case;
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
    random.set_large_feature_seed(seed, cx, cz);
    let piece = Wreck::start([cx, cz], kind == "beached", &mut random).unwrap();
    let mut start = Start {
        structure: 0,
        chunk: [cx, cz],
        references: 0,
        pieces: vec![piece],
    };
    let mut chunks: BTreeMap<[i32; 2], ProtoChunk> = BTreeMap::new();
    let mut text = String::new();
    for x in cx - 1..=cx + 1 {
        for z in cz - 1..=cz + 1 {
            let bounds = BoundingBox {
                min: [x * 16, -63, z * 16],
                max: [x * 16 + 15, 319, z * 16 + 15],
            };
            if !start.pieces[0].bounds.intersects(&bounds) {
                continue;
            }
            let keys: [[i32; 2]; 9] =
                std::array::from_fn(|i| [x + i as i32 % 3 - 1, z + i as i32 / 3 - 1]);
            let mut near = keys.map(|at| chunks.remove(&at).unwrap_or_else(|| proto(at)));
            let source = Random::Xoroshiro(XoroshiroRandom::new(0));
            let mut random = WorldgenRandom::new(source);
            let decoration = random.set_decoration_seed(seed, x * 16, z * 16);
            random.set_feature_seed(decoration, 0, 4);
            start.place(terrain, &mut Region::new(&mut near), &mut random, &connect);
            writeln!(text, "C {x} {z} {}", random.next_long()).unwrap();
            chunks.extend(keys.into_iter().zip(near));
            let mut held = Compound::new();
            nbt::write_start(&mut held, "test:wreck", &start);
            let read = nbt::read_start(&held, "test:wreck", 0, StructureType::Shipwreck, [cx, cz]);
            assert_eq!(read.as_ref(), Some(&start));
            start = read.unwrap();
        }
    }
    let PieceKind::Shipwreck(wreck) = start.pieces[0].kind else {
        panic!("not a wreck");
    };
    for chunk in chunks.values() {
        for ([x, y, z], _) in &chunk.fluid_ticks {
            writeln!(text, "T {x} {y} {z} fluid").unwrap();
        }
        for ([x, y, z], block) in &chunk.block_ticks {
            let block = block.name().trim_start_matches("minecraft:");
            writeln!(text, "T {x} {y} {z} {block}").unwrap();
        }
    }
    let all = start.pieces[0].bounds;
    let mut changed = 0;
    for y in all.min[1] - 2..=all.max[1] + 2 {
        for z in all.min[2] - 2..=all.max[2] + 2 {
            for x in all.min[0] - 2..=all.max[0] + 2 {
                let Some(chunk) = chunks.get(&[x >> 4, z >> 4]) else {
                    continue;
                };
                let state = block_of(chunk, [x, y, z]);
                if state != base(x, y, z) {
                    changed += 1;
                    writeln!(text, "B {x} {y} {z} {}", state.id()).unwrap();
                }
            }
        }
    }
    let mut loot: Vec<_> = chunks.values().flat_map(|chunk| &chunk.loot).collect();
    loot.sort_by_key(|&(&[x, y, z], _)| (y, z, x));
    for &(&[x, y, z], loot) in &loot {
        writeln!(text, "L {x} {y} {z} {} {}", loot.table, loot.seed).unwrap();
    }
    let name = wreck.template.trim_start_matches("minecraft:shipwreck/");
    let turn = match wreck.rotation {
        Rotation::None => "NONE",
        Rotation::Quarter => "CLOCKWISE_90",
        Rotation::Half => "CLOCKWISE_180",
        Rotation::ThreeQuarters => "COUNTERCLOCKWISE_90",
    };
    let made = (
        name.to_owned(),
        turn.to_owned(),
        wreck.position[1],
        changed,
        loot.len(),
        digest(&text),
    );
    (made, start)
}

#[test]
fn shipwrecks_are_built_as_vanilla_builds_them() {
    let cases: Vec<Wrecked> = serde_json::from_str(include_str!("data/shipwrecks.json")).unwrap();

    let mut wrong = Vec::new();
    for case in &cases {
        let (got, _) = wrecked(&overworld(case.1), case);
        let (.., template, turn, y, changed, looted, digest) = case.clone();
        if got != (template, turn, y, changed, looted, digest) {
            wrong.push(format!("{case:?}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The terrain of the overworld of a seed, which gives the pieces the seed of the world and
/// its sea level.
fn overworld(seed: i64) -> Terrain {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/generated/datapack_entries.json"
    );
    let entries = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let registries = Registries::from_entries(&entries).unwrap();
    Terrain::new(&registries, "overworld", seed, -64, 384).unwrap()
}

/// The kind, seed and chunk of an ocean ruin, then what vanilla makes of it: pieces and the
/// height of each, blocks changed, chests with loot, blocks to brush and digest.
type Ruined = (
    String,
    i64,
    i32,
    i32,
    usize,
    String,
    usize,
    usize,
    usize,
    String,
);

/// What a ruin made: pieces, their heights, blocks changed, chests with loot, blocks to
/// brush and digest.
type Built = (usize, String, usize, usize, usize, String);

/// What the Java program writes of a whole ruin, its start saved and read back after each
/// chunk, as over a restart. Then the start itself.
fn ruined(terrain: &Terrain, case: &Ruined) -> (Built, Start) {
    let &(ref kind, seed, cx, cz, ..) = case;
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
    random.set_large_feature_seed(seed, cx, cz);
    let config = RuinConfig {
        warm: kind == "warm",
        large_probability: 0.3,
        cluster_probability: 0.9,
    };
    let mut start = Start {
        structure: 0,
        chunk: [cx, cz],
        references: 0,
        pieces: Ruin::start([cx, cz], config, &mut random),
    };
    let all = start.bounds().unwrap();
    let mut chunks: BTreeMap<[i32; 2], ProtoChunk> = BTreeMap::new();
    let mut text = String::new();
    for x in all.min[0] >> 4..=all.max[0] >> 4 {
        for z in all.min[2] >> 4..=all.max[2] >> 4 {
            let keys: [[i32; 2]; 9] =
                std::array::from_fn(|i| [x + i as i32 % 3 - 1, z + i as i32 / 3 - 1]);
            let mut near = keys.map(|at| chunks.remove(&at).unwrap_or_else(|| proto(at)));
            let source = Random::Xoroshiro(XoroshiroRandom::new(0));
            let mut random = WorldgenRandom::new(source);
            let decoration = random.set_decoration_seed(seed, x * 16, z * 16);
            random.set_feature_seed(decoration, 0, 4);
            start.place(terrain, &mut Region::new(&mut near), &mut random, &connect);
            writeln!(text, "C {x} {z} {}", random.next_long()).unwrap();
            chunks.extend(keys.into_iter().zip(near));
            let mut held = Compound::new();
            nbt::write_start(&mut held, "test:ruin", &start);
            let read = nbt::read_start(&held, "test:ruin", 0, StructureType::OceanRuin, [cx, cz]);
            assert_eq!(read.as_ref(), Some(&start));
            start = read.unwrap();
        }
    }
    for chunk in chunks.values() {
        for ([x, y, z], _) in &chunk.fluid_ticks {
            writeln!(text, "T {x} {y} {z} fluid").unwrap();
        }
        for ([x, y, z], block) in &chunk.block_ticks {
            let block = block.name().trim_start_matches("minecraft:");
            writeln!(text, "T {x} {y} {z} {block}").unwrap();
        }
    }
    let mut changed = Vec::new();
    for (&[cx, cz], chunk) in &chunks {
        for x in cx * 16..cx * 16 + 16 {
            for z in cz * 16..cz * 16 + 16 {
                for y in 32..128 {
                    let state = block_of(chunk, [x, y, z]);
                    if state != base(x, y, z) {
                        changed.push((y, z, x, state.id()));
                    }
                }
            }
        }
    }
    changed.sort_unstable();
    for (y, z, x, state) in &changed {
        writeln!(text, "B {x} {y} {z} {state}").unwrap();
    }
    let mut loot: Vec<_> = chunks.values().flat_map(|chunk| &chunk.loot).collect();
    loot.sort_by_key(|&(&[x, y, z], _)| (y, z, x));
    let chests = loot
        .iter()
        .filter(|(_, held)| held.table.contains("chests/"));
    let chests = chests.count();
    for &(&[x, y, z], loot) in &loot {
        writeln!(text, "L {x} {y} {z} {} {}", loot.table, loot.seed).unwrap();
    }
    let mut heights = String::new();
    for piece in &start.pieces {
        let PieceKind::OceanRuin(ruin) = piece.kind else {
            panic!("not a ruin");
        };
        write!(heights, "{};", ruin.position[1]).unwrap();
    }
    let made = (
        start.pieces.len(),
        heights,
        changed.len(),
        chests,
        loot.len() - chests,
        digest(&text),
    );
    (made, start)
}

#[test]
fn ocean_ruins_are_built_as_vanilla_builds_them() {
    let cases: Vec<Ruined> = serde_json::from_str(include_str!("data/ocean_ruins.json")).unwrap();
    let mut wrong = Vec::new();
    for case in &cases {
        let (got, _) = ruined(&overworld(case.1), case);
        let (.., pieces, heights, changed, chests, sands, digest) = case.clone();
        if got != (pieces, heights, changed, chests, sands, digest) {
            wrong.push(format!("{case:?}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The seed and chunk of an igloo, then what vanilla makes of it: pieces and the floor of
/// each once placed, blocks changed, chests with loot and digest.
type Snowed = (i64, i32, i32, usize, String, usize, usize, String);

/// What an igloo made: pieces, their floors, blocks changed, chests with loot and digest.
type Raised = (usize, String, usize, usize, String);

/// The chunk of [`proto`], filled down to where a basement can reach.
fn deep([x, z]: [i32; 2]) -> ProtoChunk {
    let air = Block::AIR.default_state().id();
    let sections = (0..24).map(|_| Arc::new(Section::new(air, 1)));
    let mut chunk = Chunk::new(ChunkPos { x, z }, -64, sections.collect());
    for x in x * 16..x * 16 + 16 {
        for z in z * 16..z * 16 + 16 {
            for y in 0..96 {
                chunk.set_generated_block(x, y, z, base(x, y, z));
            }
        }
    }
    ProtoChunk::new(chunk)
}

/// What the Java program writes of a whole igloo, its start saved and read back after each
/// chunk, as over a restart. Then the start, its chunks, and the turn of its pieces.
fn raised(
    terrain: &Terrain,
    case: &Snowed,
) -> (Raised, Start, BTreeMap<[i32; 2], ProtoChunk>, Rotation) {
    let &(seed, cx, cz, ..) = case;
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
    random.set_large_feature_seed(seed, cx, cz);
    let mut start = Start {
        structure: 0,
        chunk: [cx, cz],
        references: 0,
        pieces: Igloo::start([cx, cz], &mut random),
    };
    let all = start.bounds().unwrap();
    let mut floors: Vec<i32> = start.pieces.iter().map(|p| p.bounds.min[1]).collect();
    let mut chunks: BTreeMap<[i32; 2], ProtoChunk> = BTreeMap::new();
    let mut text = String::new();
    for x in all.min[0] >> 4..=all.max[0] >> 4 {
        for z in all.min[2] >> 4..=all.max[2] >> 4 {
            let keys: [[i32; 2]; 9] =
                std::array::from_fn(|i| [x + i as i32 % 3 - 1, z + i as i32 / 3 - 1]);
            let mut near = keys.map(|at| chunks.remove(&at).unwrap_or_else(|| deep(at)));
            let source = Random::Xoroshiro(XoroshiroRandom::new(0));
            let mut random = WorldgenRandom::new(source);
            let decoration = random.set_decoration_seed(seed, x * 16, z * 16);
            random.set_feature_seed(decoration, 0, 4);
            start.place(terrain, &mut Region::new(&mut near), &mut random, &connect);
            writeln!(text, "C {x} {z} {}", random.next_long()).unwrap();
            chunks.extend(keys.into_iter().zip(near));
            for (floor, piece) in floors.iter_mut().zip(&start.pieces) {
                if piece.bounds.touches_chunk([x, z]) {
                    *floor = piece.bounds.min[1];
                }
            }
            let mut held = Compound::new();
            nbt::write_start(&mut held, "test:igloo", &start);
            let read = nbt::read_start(&held, "test:igloo", 0, StructureType::Igloo, [cx, cz]);
            // The box of a piece read back is that of its template where it was laid out.
            start = read.unwrap();
        }
    }
    for chunk in chunks.values() {
        for ([x, y, z], fluid) in &chunk.fluid_ticks {
            let fluid = fluid.name().trim_start_matches("minecraft:");
            writeln!(text, "T {x} {y} {z} fluid:{fluid}").unwrap();
        }
        for ([x, y, z], block) in &chunk.block_ticks {
            let block = block.name().trim_start_matches("minecraft:");
            writeln!(text, "T {x} {y} {z} {block}").unwrap();
        }
    }
    let mut changed = Vec::new();
    for (&[cx, cz], chunk) in &chunks {
        for x in cx * 16..cx * 16 + 16 {
            for z in cz * 16..cz * 16 + 16 {
                for y in 0..128 {
                    let state = block_of(chunk, [x, y, z]);
                    if state != base(x, y, z) {
                        changed.push((y, z, x, state.id()));
                    }
                }
            }
        }
    }
    changed.sort_unstable();
    for (y, z, x, state) in &changed {
        writeln!(text, "B {x} {y} {z} {state}").unwrap();
    }
    let mut loot: Vec<_> = chunks.values().flat_map(|chunk| &chunk.loot).collect();
    loot.sort_by_key(|&(&[x, y, z], _)| (y, z, x));
    for &(&[x, y, z], loot) in &loot {
        writeln!(text, "L {x} {y} {z} {} {}", loot.table, loot.seed).unwrap();
    }
    let floors = floors.iter().map(|floor| format!("{floor};")).collect();
    let PieceKind::Igloo(first) = start.pieces[0].kind else {
        panic!("not an igloo");
    };
    let made = (
        start.pieces.len(),
        floors,
        changed.len(),
        loot.len(),
        digest(&text),
    );
    (made, start, chunks, first.rotation)
}

#[test]
fn igloos_are_built_as_vanilla_builds_them() {
    let cases: Vec<Snowed> = serde_json::from_str(include_str!("data/igloos.json")).unwrap();
    let mut wrong = Vec::new();
    let mut turns = Vec::new();
    for case in &cases {
        let (got, _, chunks, turn) = raised(&overworld(case.0), case);
        let (.., pieces, floors, changed, chests, digest) = case.clone();
        if got != (pieces, floors, changed, chests, digest) {
            wrong.push(format!("{case:?}: {got:?}"));
        }
        turns.push((turn as usize, pieces > 1));
        // A basement has a furnace, a sign and a brewing stand which hold something.
        let held: usize = chunks.values().map(|chunk| chunk.block_data.len()).sum();
        assert_eq!(held, if pieces > 1 { 3 } else { 1 }, "{case:?}");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    turns.sort_unstable();
    turns.dedup();
    assert_eq!(turns.len(), 8, "every turn, with and without a basement");
}

/// The first piece of a start as the file of its chunk holds it.
fn saved_piece(start: &Start) -> Compound {
    let mut held = Compound::new();
    nbt::write_start(&mut held, "test:start", start);
    let compound = |tag: Option<&Tag>| match tag {
        Some(Tag::Compound(found)) => found.clone(),
        other => panic!("not a compound: {other:?}"),
    };
    let written = compound(compound(held.get("starts")).get("test:start"));
    match written.get("Children") {
        Some(Tag::List(pieces)) => compound(pieces.first()),
        other => panic!("not a list: {other:?}"),
    }
}

/// What vanilla's `createTag` writes of the first piece of wrecks and of a ruin, placed:
/// each name a rotation can have is among them.
#[test]
fn wrecks_and_a_ruin_are_saved_as_vanilla_saves_them() {
    let new = String::new;
    let wreck = |kind: &str, seed, cx, cz| {
        let case = (kind.to_owned(), seed, cx, cz, new(), new(), 0, 0, 0, new());
        wrecked(&overworld(seed), &case).1
    };
    let ruin = ("cold".to_owned(), 1, -56, -36, 0, new(), 0, 0, 0, new());
    for (start, expected) in [
        (
            wreck("beached", 42, -8, -25),
            r#"{BB:[I;-128,57,-397,-120,65,-370],GD:0,O:2,Rot:"CLOCKWISE_180",TPX:-128,TPY:57,TPZ:-400,Template:"minecraft:shipwreck/rightsideup_full_degraded",height_adjusted:1b,id:"minecraft:shipwreck",isBeached:1b}"#,
        ),
        (
            wreck("ocean", 1, 55, -40),
            r#"{BB:[I;872,66,-629,899,74,-621],GD:0,O:2,Rot:"CLOCKWISE_90",TPX:880,TPY:66,TPZ:-640,Template:"minecraft:shipwreck/sideways_full",height_adjusted:1b,id:"minecraft:shipwreck",isBeached:0b}"#,
        ),
        (
            wreck("ocean", -7, -35, 9),
            r#"{BB:[I;-571,69,155,-544,89,163],GD:0,O:2,Rot:"COUNTERCLOCKWISE_90",TPX:-560,TPY:69,TPZ:144,Template:"minecraft:shipwreck/with_mast_degraded",height_adjusted:1b,id:"minecraft:shipwreck",isBeached:0b}"#,
        ),
        (
            ruined(&overworld(1), &ruin).1,
            r#"{BB:[I;-896,65,-576,-891,71,-570],BiomeType:"COLD",GD:0,Integrity:0.8f,IsLarge:0b,O:2,Rot:"NONE",TPX:-896,TPY:65,TPZ:-576,Template:"minecraft:underwater_ruin/brick_5",id:"minecraft:orp"}"#,
        ),
    ] {
        let expected: Vec<u16> = expected.encode_utf16().collect();
        let (expected, _) = snbt::parse_argument(&expected, 0).unwrap();
        assert_eq!(Tag::Compound(saved_piece(&start)), expected);
    }
}

/// A file which says of a ruin what vanilla cannot have written gives no start.
#[test]
fn a_ruin_no_vanilla_wrote_is_not_read() {
    let new = String::new;
    let case = ("cold".to_owned(), 1, -56, -36, 0, new(), 0, 0, 0, new());
    let start = ruined(&overworld(1), &case).1;
    let mut held = Compound::new();
    nbt::write_start(&mut held, "test:ruin", &start);
    let chunk = start.chunk;
    let read =
        |held: &Compound| nbt::read_start(held, "test:ruin", 0, StructureType::OceanRuin, chunk);
    assert_eq!(read(&held).as_ref(), Some(&start));

    let compound = |tag: Option<&Tag>| match tag {
        Some(Tag::Compound(found)) => found.clone(),
        other => panic!("not a compound: {other:?}"),
    };
    let written = compound(compound(held.get("starts")).get("test:ruin"));
    let Some(Tag::List(children)) = written.get("Children") else {
        panic!("no children");
    };
    let first = compound(children.first());
    let with = |children: Vec<Tag>| {
        let mut start = written.clone();
        start.insert("Children", Tag::List(children));
        let mut starts = Compound::new();
        starts.insert("test:ruin", Tag::Compound(start));
        let mut held = Compound::new();
        held.insert("starts", Tag::Compound(starts));
        read(&held)
    };
    let changed = |key: &str, value: Tag| {
        let mut piece = first.clone();
        piece.insert(key, value);
        with(vec![Tag::Compound(piece)])
    };
    let text = |text: &str| Tag::String(text.into());
    assert!(changed("IsLarge", Tag::Byte(1)).is_some());
    for (key, value) in [
        ("Template", text("minecraft:underwater_ruin/none")),
        ("Template", text("minecraft:shipwreck/with_mast")),
        ("Rot", text("SIDEWAYS")),
        ("BiomeType", text("LUKEWARM")),
        ("Integrity", Tag::Float(1.001)),
        ("Integrity", Tag::Float(-0.001)),
        ("Integrity", Tag::Float(f32::NAN)),
        ("TPX", Tag::Int(-896 + 49)),
        ("TPZ", Tag::Int(-576 - 49)),
        ("TPY", Tag::Int(i32::MAX)),
        ("id", text("minecraft:shipwreck")),
    ] {
        assert_eq!(changed(key, value.clone()), None, "{key} {value:?}");
    }
    // Both ends of the integrity, and the furthest a ruin of a cluster may be.
    for (key, value) in [
        ("Integrity", Tag::Float(0.0)),
        ("Integrity", Tag::Float(1.0)),
        ("TPX", Tag::Int(-896 + 48)),
        ("TPZ", Tag::Int(-576 - 48)),
    ] {
        assert!(changed(key, value.clone()).is_some(), "{key} {value:?}");
    }
    let many = |count| vec![Tag::Compound(first.clone()); count];
    assert!(with(many(27)).is_some());
    assert_eq!(with(many(28)), None);
    assert_eq!(with(Vec::new()), None);
}

/// An igloo is read from a file only no deeper than its longest shaft goes, and with no
/// more pieces than that shaft makes.
#[test]
fn an_igloo_no_vanilla_wrote_is_not_read() {
    let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(1)));
    let mut start = Start {
        structure: 0,
        chunk: [2, -3],
        references: 0,
        pieces: Igloo::start([2, -3], &mut random),
    };
    // The dome alone, then copies of it.
    let dome = start.pieces.pop().unwrap();
    let read = |pieces: Vec<Piece>| {
        let written = Start {
            pieces,
            ..start.clone()
        };
        let mut held = Compound::new();
        nbt::write_start(&mut held, "test:igloo", &written);
        nbt::read_start(&held, "test:igloo", 0, StructureType::Igloo, [2, -3])
    };
    assert!(read(vec![dome.clone(); 12]).is_some());
    assert!(read(vec![dome.clone(); 13]).is_none());
    // Laid out at 90, and at most ten lengths of three blocks and the basement below.
    let at = |height: i32| {
        let mut piece = dome.clone();
        let PieceKind::Igloo(mut igloo) = piece.kind else {
            panic!("not an igloo");
        };
        igloo.position[1] = height;
        piece.kind = PieceKind::Igloo(igloo);
        read(vec![piece])
    };
    for (height, read) in [(91, false), (90, true), (57, true), (56, false)] {
        assert_eq!(at(height).is_some(), read, "{height}");
    }
    // And nowhere but over the corner its chunk gives it, on either side of it.
    for (axis, by) in [(0, -1), (0, 1), (2, -1), (2, 1)] {
        let mut piece = dome.clone();
        let PieceKind::Igloo(mut igloo) = piece.kind else {
            panic!("not an igloo");
        };
        igloo.position[axis] += by;
        piece.kind = PieceKind::Igloo(igloo);
        assert!(read(vec![piece]).is_none(), "{axis} {by}");
    }
}

/// A file which says of a portal what vanilla cannot have written gives no start, and what
/// is written of one is read back.
#[test]
fn a_portal_no_vanilla_wrote_is_not_read() {
    let kind = StructureType::RuinedPortal;
    let (_, start) = portal_start("giant_portal_2,1,-7,9,58,1,1,5,1,0.5,1,1,1,1");
    let mut held = Compound::new();
    nbt::write_start(&mut held, "test:portal", &start);
    let chunk = start.chunk;
    let read = |held: &Compound| nbt::read_start(held, "test:portal", 0, kind, chunk);
    assert_eq!(read(&held).as_ref(), Some(&start));

    let text = |held: &Compound| snbt::to_string(&Tag::Compound(held.clone()));
    let written = text(&held);
    let changed = |from: &str, to: &str| {
        assert!(written.contains(from), "{from} in {written}");
        let changed: Vec<u16> = written.replace(from, to).encode_utf16().collect();
        let (Tag::Compound(changed), _) = snbt::parse_argument(&changed, 0).unwrap() else {
            panic!("not a compound");
        };
        read(&changed)
    };
    for (from, to) in [
        ("TPX:-112", "TPX:-111"),
        ("TPZ:144", "TPZ:160"),
        ("TPY:58", "TPY:4097"),
        ("TPY:58", "TPY:-4097"),
        ("giant_portal_2", "giant_portal_4"),
        ("ruined_portal/", "igloo/"),
        ("CLOCKWISE_90", "SIDEWAYS"),
        ("FRONT_BACK", "LEFT_RIGHT"),
        ("in_nether", "in_the_air"),
        ("mossiness:0.5f", "mossiness:1.001f"),
        ("mossiness:0.5f", "mossiness:-0.001f"),
        ("mossiness:0.5f", "mossiness:0.5d"),
        ("Properties:", "Other:"),
    ] {
        assert_eq!(changed(from, to), None, "{to}");
    }
    for (from, to) in [
        ("TPY:58", "TPY:4096"),
        ("TPY:58", "TPY:-4096"),
        ("mossiness:0.5f", "mossiness:0.0f"),
        ("mossiness:0.5f", "mossiness:1.0f"),
        ("FRONT_BACK", "NONE"),
    ] {
        assert!(changed(from, to).is_some(), "{to}");
    }
}

/// The case of a ruined portal, as the Java program reads it: template, seed, chunk, height,
/// rotation, mirrored, placement, cold, mossiness, air pocket, overgrown, vines and
/// blackstone, then 1 over lava. Then the blocks vanilla changes, its chests with loot and its digest.
type Portaled = (String, usize, usize, String);

/// The start of the case, read as from a file.
fn portal_start(case: &str) -> (i64, Start) {
    let words: Vec<&str> = case.split(',').collect();
    let number = |i: usize| words[i].parse::<i32>().unwrap();
    let (cx, cz) = (number(2), number(3));
    let turns = [
        "NONE",
        "CLOCKWISE_90",
        "CLOCKWISE_180",
        "COUNTERCLOCKWISE_90",
    ];
    let sites = [
        "on_land_surface",
        "partly_buried",
        "on_ocean_floor",
        "in_mountain",
        "underground",
        "in_nether",
    ];
    let mirror = ["NONE", "FRONT_BACK"][number(6) as usize];
    let text = format!(
        "{{starts:{{'test:portal':{{ChunkX:{cx},ChunkZ:{cz},Children:[{{id:'minecraft:rupo',\
         TPX:{x},TPY:{y},TPZ:{z},Template:'minecraft:ruined_portal/{name}',Rotation:'{turn}',\
         Mirror:'{mirror}',VerticalPlacement:'{site}',Properties:{{cold:{cold}b,\
         mossiness:{mossiness}f,air_pocket:{air}b,overgrown:{over}b,vines:{vines}b,\
         replace_with_blackstone:{black}b}}}}]}}}}}}",
        x = cx * 16,
        y = number(4),
        z = cz * 16,
        name = words[0],
        turn = turns[number(5) as usize],
        site = sites[number(7) as usize],
        cold = words[8],
        mossiness = words[9],
        air = words[10],
        over = words[11],
        vines = words[12],
        black = words[13],
    );
    let units: Vec<u16> = text.encode_utf16().collect();
    let (Tag::Compound(held), _) = snbt::parse_argument(&units, 0).unwrap() else {
        panic!("not a compound");
    };
    let kind = StructureType::RuinedPortal;
    let start = nbt::read_start(&held, "test:portal", 0, kind, [cx, cz]);
    let start = start.unwrap_or_else(|| panic!("not read: {text}"));
    (words[1].parse().unwrap(), start)
}

/// The ground of [`base`], with bedrock here and there, which a portal leaves.
fn rocky(x: i32, y: i32, z: i32) -> BlockState {
    let open = [Block::AIR, Block::CAVE_AIR].contains(&base(x, y, z).block());
    if !open && hash(y, z, x) % 53 == 0 {
        Block::BEDROCK.default_state()
    } else {
        base(x, y, z)
    }
}

/// A ground full of lava, where only the whole blocks of a portal stay.
fn flooded(_: i32, y: i32, _: i32) -> BlockState {
    if (32..96).contains(&y) {
        Block::LAVA.default_state()
    } else {
        Block::AIR.default_state()
    }
}

/// What the Java program writes of a whole portal: what it changed, its chests and the
/// digest.
fn portaled(
    terrain: &Terrain,
    seed: i64,
    start: &mut Start,
    ground: fn(i32, i32, i32) -> BlockState,
) -> (usize, usize, String) {
    let all = start.bounds().unwrap();
    let mut chunks: BTreeMap<[i32; 2], ProtoChunk> = BTreeMap::new();
    let mut text = String::new();
    for x in all.min[0] >> 4..=all.max[0] >> 4 {
        for z in all.min[2] >> 4..=all.max[2] >> 4 {
            let keys: [[i32; 2]; 9] =
                std::array::from_fn(|i| [x + i as i32 % 3 - 1, z + i as i32 / 3 - 1]);
            let mut near =
                keys.map(|at| chunks.remove(&at).unwrap_or_else(|| proto_of(at, ground)));
            let source = Random::Xoroshiro(XoroshiroRandom::new(0));
            let mut random = WorldgenRandom::new(source);
            let decoration = random.set_decoration_seed(seed, x * 16, z * 16);
            random.set_feature_seed(decoration, 0, 4);
            start.place(terrain, &mut Region::new(&mut near), &mut random, &connect);
            writeln!(text, "C {x} {z} {}", random.next_long()).unwrap();
            chunks.extend(keys.into_iter().zip(near));
        }
    }
    let mut ticks = Vec::new();
    for (&[cx, cz], chunk) in &chunks {
        for &([x, y, z], fluid) in &chunk.fluid_ticks {
            let name = fluid.name().trim_start_matches("minecraft:");
            ticks.push((cx, cz, false, format!("T {x} {y} {z} fluid:{name}")));
        }
        for &([x, y, z], block) in &chunk.block_ticks {
            let name = block.name().trim_start_matches("minecraft:");
            ticks.push((cx, cz, true, format!("T {x} {y} {z} {name}")));
        }
    }
    ticks.sort_unstable();
    ticks.dedup();
    for (.., line) in ticks {
        writeln!(text, "{line}").unwrap();
    }
    let mut changed = Vec::new();
    for (&[cx, cz], chunk) in &chunks {
        for x in cx * 16..cx * 16 + 16 {
            for z in cz * 16..cz * 16 + 16 {
                for y in 0..128 {
                    let state = block_of(chunk, [x, y, z]);
                    let before = if (32..96).contains(&y) {
                        ground(x, y, z)
                    } else {
                        Block::AIR.default_state()
                    };
                    if state != before {
                        changed.push((y, z, x, state.id()));
                    }
                }
            }
        }
    }
    changed.sort_unstable();
    for (y, z, x, state) in &changed {
        writeln!(text, "B {x} {y} {z} {state}").unwrap();
    }
    let mut loot: Vec<_> = chunks.values().flat_map(|chunk| &chunk.loot).collect();
    loot.sort_by_key(|&(&[x, y, z], _)| (y, z, x));
    for &(&[x, y, z], loot) in &loot {
        writeln!(text, "L {x} {y} {z} {} {}", loot.table, loot.seed).unwrap();
    }
    (changed.len(), loot.len(), digest(&text))
}

#[test]
fn ruined_portals_are_built_as_vanilla_builds_them() {
    let cases: Vec<Portaled> = serde_json::from_str(include_str!("data/portals.json")).unwrap();
    let terrain = overworld(1);
    let mut wrong = Vec::new();
    for case in &cases {
        let (seed, mut start) = portal_start(&case.0);
        // A fifteenth word sets the ground full of lava.
        let lava = case.0.split(',').nth(14) == Some("1");
        let ground = if lava { flooded } else { rocky };
        let got = portaled(&terrain, seed, &mut start, ground);
        if got != (case.1, case.2, case.3.clone()) {
            wrong.push(format!("{case:?}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
