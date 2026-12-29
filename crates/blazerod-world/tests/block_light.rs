//! The block light engine on hand-written cases, and against itself: after changes, the same result
//! as a fresh lighting. The comparison with vanilla is in `light_vectors.rs`.

use std::collections::BTreeMap;
use std::sync::Arc;

use blazerod_data::Block;
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::light::{
    ChunkLight, LightArea, LightEngine, SectionLight, has_different_light_properties,
};
use blazerod_world::section::Section;

type Chunks = BTreeMap<(i32, i32), (Chunk, ChunkLight)>;

fn empty(x: i32, z: i32) -> (Chunk, ChunkLight) {
    let section = Arc::new(Section::new(0, 1));
    let chunk = Chunk::new(ChunkPos { x, z }, 0, vec![section; 4]);
    (chunk, ChunkLight::absent(4))
}

/// All chunks of `chunks` are loaded.
fn area(chunks: &mut Chunks) -> LightArea<'_> {
    let loaded: Vec<(i32, i32)> = chunks.keys().copied().collect();
    let chunks = chunks.values_mut().map(|(chunk, light)| (&*chunk, light));
    LightArea::new(chunks, move |pos| loaded.contains(&(pos.x, pos.z)))
}

/// Both steps in a row: arrival then lighting, with the light of the chunks already there pulled.
fn arrive(engine: &mut LightEngine, chunks: &mut Chunks, positions: &[ChunkPos]) {
    engine.initialize(&mut area(chunks), positions);
    let mut area = area(chunks).pull_from(|pos| !positions.contains(&pos));
    engine.light(&mut area, positions);
}

/// Writes blocks and lights, without filtering by light properties.
fn set(
    engine: &mut LightEngine,
    chunks: &mut Chunks,
    writes: &[([i32; 3], Block)],
) -> Vec<(ChunkPos, usize)> {
    let (mut blocks, mut sections) = (Vec::new(), Vec::new());
    for &([x, y, z], block) in writes {
        let Some((chunk, _)) = chunks.get_mut(&(x >> 4, z >> 4)) else {
            continue;
        };
        if chunk.set_block(x, y, z, block.default_state()).is_some() {
            blocks.push([x, y, z]);
            sections.push([x >> 4, y >> 4, z >> 4]);
        }
    }
    engine
        .update(&mut area(chunks), &blocks, &sections)
        .to_vec()
}

fn level(chunks: &Chunks, [x, y, z]: [i32; 3]) -> Option<u8> {
    let light = &chunks.get(&(x >> 4, z >> 4))?.1;
    match &light.block[usize::try_from((y >> 4) + 1).ok()?] {
        SectionLight::Absent => None,
        SectionLight::Uniform(level) => Some(*level),
        SectionLight::Data(data) | SectionLight::Waiting(data) => {
            let index = ((y & 15) << 8 | (z & 15) << 4 | (x & 15)) as usize;
            Some(data[index / 2] >> (4 * (index % 2)) & 15)
        }
    }
}

#[test]
fn a_torch_creates_sections_and_its_removal_drops_them() {
    let mut engine = LightEngine::default();
    let mut chunks = Chunks::from([((0, 0), empty(0, 0)), ((1, 0), empty(1, 0))]);
    arrive(&mut engine, &mut chunks, &[ChunkPos { x: 0, z: 0 }]);
    arrive(&mut engine, &mut chunks, &[ChunkPos { x: 1, z: 0 }]);
    let absent = ChunkLight::absent(4);
    assert!(chunks.values().all(|(_, light)| *light == absent));

    let changed = set(&mut engine, &mut chunks, &[([15, 20, 8], Block::TORCH)]);
    assert_eq!(level(&chunks, [15, 20, 8]), Some(14));
    assert_eq!(level(&chunks, [16, 20, 8]), Some(13));
    assert_eq!(level(&chunks, [28, 20, 8]), Some(1));
    // The torch's section and its two neighbors are kept, not the next ones.
    let light = &chunks[&(0, 0)].1.block;
    let stored: Vec<usize> = (0..6)
        .filter(|&i| light[i] != SectionLight::Absent)
        .collect();
    assert_eq!(stored, [1, 2, 3]);
    // Light goes down into the one below; nothing is written out of range.
    assert!(matches!(light[1], SectionLight::Data(_)));
    assert!(changed.contains(&(ChunkPos { x: 1, z: 0 }, 2)));

    // A block elsewhere keeps the sections of the removed torch: the array remains.
    set(&mut engine, &mut chunks, &[([0, 20, 0], Block::STONE)]);
    set(&mut engine, &mut chunks, &[([15, 20, 8], Block::AIR)]);
    let zeros = SectionLight::Data(Arc::new([0; 2048]));
    assert_eq!(chunks[&(1, 0)].1.block[2], zeros);

    set(&mut engine, &mut chunks, &[([0, 20, 0], Block::AIR)]);
    assert!(chunks.values().all(|(_, light)| *light == absent));
}

/// An emitter that reopens a face without changing emission relights through it. Levels observed on
/// vanilla.
#[test]
fn an_emitter_that_opens_a_face_lights_through_it() {
    let mut engine = LightEngine::default();
    let mut chunks = Chunks::from([((0, 0), empty(0, 0))]);
    arrive(&mut engine, &mut chunks, &[ChunkPos { x: 0, z: 0 }]);
    let below = [[8, 20, 8], [8, 19, 8], [8, 18, 8]];

    set(
        &mut engine,
        &mut chunks,
        &[([8, 20, 8], Block::ENCHANTING_TABLE)],
    );
    assert_eq!(below.map(|p| level(&chunks, p)), [7, 4, 3].map(Some));
    set(
        &mut engine,
        &mut chunks,
        &[([8, 20, 8], Block::ENDER_CHEST)],
    );
    assert_eq!(below.map(|p| level(&chunks, p)), [7, 6, 5].map(Some));
}

#[test]
fn an_arriving_chunk_receives_its_neighbours_light_and_leaving_drops_sections() {
    let mut engine = LightEngine::default();
    let mut chunks = Chunks::from([((0, 0), empty(0, 0))]);
    arrive(&mut engine, &mut chunks, &[ChunkPos { x: 0, z: 0 }]);
    set(&mut engine, &mut chunks, &[([15, 20, 8], Block::GLOWSTONE)]);

    chunks.insert((1, 0), empty(1, 0));
    arrive(&mut engine, &mut chunks, &[ChunkPos { x: 1, z: 0 }]);
    assert_eq!(level(&chunks, [16, 20, 8]), Some(14));

    chunks.remove(&(0, 0));
    engine.remove(&mut area(&mut chunks), &[ChunkPos { x: 0, z: 0 }]);
    assert_eq!(chunks[&(1, 0)].1, ChunkLight::absent(4));
}

#[test]
#[cfg_attr(not(debug_assertions), ignore = "debug check")]
#[should_panic(expected = "light window too small")]
fn a_window_missing_a_loaded_chunk_panics_in_debug() {
    let (chunk, mut light) = empty(0, 0);
    let mut area = LightArea::new([(&chunk, &mut light)], |pos| pos.x <= 2 && pos.z == 0);
    LightEngine::default().light(&mut area, &[chunk.pos()]);
}

/// The engine gives for the flat world the directly computed light.
#[test]
fn flat_world_matches_the_direct_computation() {
    for top in [
        Block::GRASS_BLOCK,
        Block::GLOWSTONE,
        Block::LAVA,
        Block::TORCH,
    ] {
        let layers = [(17, Block::STONE), (1, top)];
        let settings = FlatSettings {
            layers: layers.map(|(height, block)| Layer { height, block }).into(),
            biome: 0,
        };
        let generator = settings.generator(0, 64, 1);
        let mut chunks = Chunks::new();
        let positions: Vec<ChunkPos> = (0..9).map(|i| ChunkPos { x: i % 3, z: i / 3 }).collect();
        for &pos in &positions {
            let light = ChunkLight::absent(4);
            chunks.insert((pos.x, pos.z), (generator.generate(pos), light));
        }
        arrive(&mut LightEngine::default(), &mut chunks, &positions);
        assert_eq!(
            chunks[&(1, 1)].1.block,
            generator.light(false).block,
            "{}",
            top.name()
        );
    }
}

/// The levels of a kept section, with or without an array.
fn levels(section: &SectionLight) -> Option<[u8; 2048]> {
    match section {
        SectionLight::Absent => None,
        SectionLight::Uniform(level) => Some([level * 0x11; 2048]),
        SectionLight::Data(data) | SectionLight::Waiting(data) => Some(**data),
    }
}

/// `xorshift64`.
fn random(seed: &mut u64, below: u64) -> i32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % below) as i32
}

/// Without a block that both emits and masks (sculk sensor, enchanting table), for which vanilla
/// can keep stale light, the levels do not depend on history.
#[test]
fn random_changes_match_a_fresh_lighting() {
    let blocks = [
        Block::AIR,
        Block::AIR,
        Block::STONE,
        Block::GLASS,
        Block::WATER,
        Block::OAK_LEAVES,
        Block::STONE_SLAB,
        Block::OAK_STAIRS,
        Block::TORCH,
        Block::GLOWSTONE,
        Block::LAVA,
    ];
    let positions: Vec<ChunkPos> = (0..9).map(|i| ChunkPos { x: i % 3, z: i / 3 }).collect();
    let mut engine = LightEngine::default();
    for start in 1..=8u64 {
        let mut seed = start.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut chunks: Chunks = positions
            .iter()
            .map(|p| ((p.x, p.z), empty(p.x, p.z)))
            .collect();
        arrive(&mut engine, &mut chunks, &positions);
        for _ in 0..10 {
            let writes: Vec<([i32; 3], Block)> = (0..1 + random(&mut seed, 300))
                .map(|_| {
                    // Positions outside the chunks and the world are ignored.
                    let x = random(&mut seed, 52) - 2;
                    let z = random(&mut seed, 52) - 2;
                    let y = random(&mut seed, 40) + 8;
                    (
                        [x, y, z],
                        blocks[random(&mut seed, blocks.len() as u64) as usize],
                    )
                })
                .collect();
            set(&mut engine, &mut chunks, &writes);

            let mut fresh: Chunks = chunks
                .iter()
                .map(|(&pos, (chunk, _))| (pos, (chunk.clone(), ChunkLight::absent(4))))
                .collect();
            arrive(&mut LightEngine::default(), &mut fresh, &positions);
            for (pos, (_, light)) in &chunks {
                let ours = light.block.iter().map(levels);
                assert!(
                    ours.eq(fresh[pos].1.block.iter().map(levels)),
                    "{start} {pos:?}"
                );
            }
        }
    }
}

#[test]
fn the_order_of_arrival_does_not_matter() {
    let blocks = [
        Block::AIR,
        Block::AIR,
        Block::STONE,
        Block::GLASS,
        Block::WATER,
        Block::OAK_LEAVES,
        Block::STONE_SLAB,
        Block::OAK_STAIRS,
        Block::TORCH,
        Block::GLOWSTONE,
        Block::LAVA,
    ];
    let positions: Vec<ChunkPos> = (0..9).map(|i| ChunkPos { x: i % 3, z: i / 3 }).collect();
    for start in 1..=8u64 {
        let mut seed = start.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut chunks: Chunks = positions
            .iter()
            .map(|p| ((p.x, p.z), empty(p.x, p.z)))
            .collect();
        for _ in 0..1500 {
            let [x, z] = [random(&mut seed, 48), random(&mut seed, 48)];
            let y = random(&mut seed, 40) + 8;
            let block = blocks[random(&mut seed, blocks.len() as u64) as usize];
            let chunk = &mut chunks.get_mut(&(x >> 4, z >> 4)).unwrap().0;
            chunk.set_block(x, y, z, block.default_state());
        }
        let mut together = chunks.clone();
        arrive(&mut LightEngine::default(), &mut together, &positions);

        let mut engine = LightEngine::default();
        let mut arrived = Chunks::new();
        for _ in 0..positions.len() {
            let waiting: Vec<_> = chunks.keys().copied().collect();
            let next = waiting[random(&mut seed, waiting.len() as u64) as usize];
            let pos = ChunkPos {
                x: next.0,
                z: next.1,
            };
            arrived.extend(chunks.remove_entry(&next));
            arrive(&mut engine, &mut arrived, &[pos]);
        }
        for (pos, (_, light)) in &together {
            assert_eq!(arrived[pos].1.block, light.block, "{start} {pos:?}");
        }
    }
}

/// Glowstone in `removed`, `light[level]` in `lamp`; removes the first and reads `probe`.
fn after_removal(
    removed: [i32; 3],
    lamp: [i32; 3],
    lamp_level: &str,
    probe: [i32; 3],
) -> Option<u8> {
    let mut engine = LightEngine::default();
    let mut chunks = Chunks::from([((0, 0), empty(0, 0))]);
    let block = Block::LIGHT
        .default_state()
        .with_property("level", lamp_level)
        .unwrap();
    let chunk = &mut chunks.get_mut(&(0, 0)).unwrap().0;
    chunk.set_block(
        removed[0],
        removed[1],
        removed[2],
        Block::GLOWSTONE.default_state(),
    );
    chunk.set_block(lamp[0], lamp[1], lamp[2], block);
    arrive(&mut engine, &mut chunks, &[ChunkPos { x: 0, z: 0 }]);
    set(&mut engine, &mut chunks, &[(removed, Block::AIR)]);
    level(&chunks, probe)
}

#[test]
fn an_emitter_kept_in_a_darkened_zone_relights_it() {
    assert_eq!(
        after_removal([2, 8, 8], [7, 8, 8], "10", [6, 8, 8]),
        Some(9)
    );
}

#[test]
fn a_darkened_emitter_lights_again() {
    assert_eq!(after_removal([7, 8, 8], [9, 8, 8], "5", [9, 8, 8]), Some(5));
}

#[test]
fn removing_a_shaped_block_is_reported() {
    let (slab, air) = (
        Block::STONE_SLAB.default_state(),
        Block::AIR.default_state(),
    );
    assert!(has_different_light_properties(slab, air));
}

/// Between its two steps a chunk emits nothing, even when one of its blocks changes.
#[test]
fn a_chunk_that_is_not_lit_yet_emits_nothing() {
    let mut engine = LightEngine::default();
    let mut chunks = Chunks::from([((0, 0), empty(0, 0))]);
    let pos = [ChunkPos { x: 0, z: 0 }];
    let chunk = &mut chunks.get_mut(&(0, 0)).unwrap().0;
    chunk.set_block(1, 20, 1, Block::STONE.default_state());
    engine.initialize(&mut area(&mut chunks), &pos);

    let lamp = [8, 20, 8];
    let chunk = &mut chunks.get_mut(&(0, 0)).unwrap().0;
    chunk.set_block(8, 20, 8, Block::GLOWSTONE.default_state());
    engine.update(&mut area(&mut chunks).lit(|_| false), &[lamp], &[]);
    assert_eq!(level(&chunks, lamp), Some(0));

    engine.light(&mut area(&mut chunks).lit(|_| false), &pos);
    assert_eq!(level(&chunks, lamp), Some(15));
}
