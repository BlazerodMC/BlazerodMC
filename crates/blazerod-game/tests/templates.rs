//! Placing templates, against vanilla 26.4.1: the numbers come from a Java program, outside
//! the repository, which calls `StructureTemplate.placeInWorld` over a `WorldGenLevel` of
//! its own, chunk by chunk, with the settings of a shipwreck; and of whole shipwrecks, with
//! `ShipwreckPiece.postProcess`.

use std::{collections::BTreeMap, fmt::Write as _, sync::Arc};

use blazerod_data::{Block, BlockState};
use blazerod_game::generation::templates::connect;
use blazerod_nbt::Compound;
use blazerod_world::{ChunkPos, chunk::Chunk, section::Section};
use blazerod_worldgen::{
    density::Registries,
    feature::Level,
    random::{LegacyRandom, Random, RandomSource, WorldgenRandom, XoroshiroRandom},
    region::{ProtoChunk, Region},
    structure::{
        BoundingBox, PieceKind, Start, StructureType, Wreck, nbt,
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

fn proto([x, z]: [i32; 2]) -> ProtoChunk {
    let air = Block::AIR.default_state().id();
    let sections = (0..24).map(|_| Arc::new(Section::new(air, 1)));
    let mut chunk = Chunk::new(ChunkPos { x, z }, -64, sections.collect());
    for x in x * 16..x * 16 + 16 {
        for z in z * 16..z * 16 + 16 {
            for y in 32..96 {
                chunk.set_generated_block(x, y, z, base(x, y, z));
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
            loot: None,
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
        loot: None,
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

/// What the Java program writes of a whole wreck, its start saved and read back between
/// two chunks, as over a restart.
fn wrecked(terrain: &Terrain, case: &Wrecked) -> (String, String, i32, usize, usize, String) {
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
    (
        name.to_owned(),
        turn.to_owned(),
        wreck.position[1],
        changed,
        loot.len(),
        digest(&text),
    )
}

#[test]
fn shipwrecks_are_built_as_vanilla_builds_them() {
    let cases: Vec<Wrecked> = serde_json::from_str(include_str!("data/shipwrecks.json")).unwrap();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data/generated/datapack_entries.json"
    );
    let entries = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let registries = Registries::from_entries(&entries).unwrap();
    let terrain = Terrain::new(&registries, "overworld", 1, -64, 384).unwrap();
    let mut wrong = Vec::new();
    for case in &cases {
        let got = wrecked(&terrain, case);
        let (.., template, turn, y, changed, looted, digest) = case.clone();
        if got != (template, turn, y, changed, looted, digest) {
            wrong.push(format!("{case:?}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
