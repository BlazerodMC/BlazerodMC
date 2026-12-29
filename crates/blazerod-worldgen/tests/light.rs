//! The light of generated chunks against vanilla 26.4.1: the digests come from a Java
//! program, outside the repository, which gives the same blocks to `LevelLightEngine`,
//! initializes every chunk, then lights those not on the edge of the square.
//!
//! What it does not cover: the terrain is air, stone, water and lava, so no partial block
//! and no block light in the Overworld; the Nether and the End are compared 128 high and
//! with a sky, which is not their real height, nor the Nether's lack of one.

use std::{path::Path, sync::Arc};

use blazerod_data::{Block, BlockState};
use blazerod_world::{
    ChunkPos,
    chunk::Chunk,
    light::{Arrival, LightStore, SectionLight},
    section::Section,
};
use blazerod_worldgen::{
    density::Registries,
    terrain::{Substance, Terrain},
};

mod common;
use common::{Digest, mix};

/// Chunks on a side: all arrive, those not on the edge are lit and compared.
const SIDE: i32 = 6;

/// Noise settings, height of the dimension, seed, first chunk, then vanilla's digest.
type Case = (&'static str, i32, u32, i64, [i32; 2], u64);

const CASES: [Case; 3] = [
    ("overworld", -64, 384, 1, [-900, 500], 0x941ad15c30b4c169),
    ("nether", 0, 128, 1, [-900, 500], 0x818dec9b5bfa919a),
    ("end", 0, 128, 1, [-900, 500], 0x884dbc3dac64bdc2),
];

fn generated(terrain: &Terrain, fluid: BlockState, at: [i32; 2], pos: ChunkPos) -> Chunk {
    let made = terrain.chunk(at[0] + pos.x, at[1] + pos.z);
    let empty = Arc::new(Section::new(0, 1));
    let sections = (0..made.height() / 16).map(|_| empty.clone()).collect();
    let mut chunk = Chunk::new(pos, made.min_y(), sections);
    for y in made.min_y()..made.min_y() + made.height() as i32 {
        for z in 0..16 {
            for x in 0..16 {
                let state = match made.block(x as usize, y, z as usize) {
                    Substance::Air => continue,
                    Substance::Solid => Block::STONE.default_state(),
                    Substance::DefaultFluid => fluid,
                    Substance::Lava => Block::LAVA.default_state(),
                };
                chunk.set_block(pos.x * 16 + x, y, pos.z * 16 + z, state);
            }
        }
    }
    chunk
}

/// Every section of the two layers, block by block: 16 for one the engine does not keep.
fn add(digest: &mut Digest, sections: &[SectionLight]) {
    for section in sections {
        match section {
            SectionLight::Uniform(level) => {
                (0..2048).for_each(|_| digest.add(u64::from(*level) * 0x11));
            }
            SectionLight::Data(data) => data.iter().for_each(|&byte| digest.add(byte.into())),
            SectionLight::Absent | SectionLight::Waiting(_) => digest.add(0x100),
        }
    }
}

#[test]
fn the_light_of_generated_chunks_matches_vanilla() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/generated");
    let text = std::fs::read_to_string(path.join("datapack_entries.json"))
        .expect("run `cargo xtask vanilla`");
    let registries = Registries::from_entries(&serde_json::from_str(&text).unwrap()).unwrap();
    let mut differences = Vec::new();
    for (number, &(settings, min_y, height, seed, at, expected)) in CASES.iter().enumerate() {
        let terrain = Terrain::new(&registries, settings, seed, min_y, height).unwrap();
        let fluid = match settings {
            "nether" => Block::LAVA,
            _ => Block::WATER,
        };
        let mut store = LightStore::default();
        for x in 1..SIDE - 1 {
            for z in 1..SIDE - 1 {
                store.want(ChunkPos { x, z }, true);
            }
        }
        store.take_requests();
        // In an order of its own, computing as they arrive.
        let mut waiting: Vec<ChunkPos> = (0..SIDE * SIDE)
            .map(|i| ChunkPos {
                x: i % SIDE,
                z: i / SIDE,
            })
            .collect();
        waiting.sort_by_key(|pos| mix((number as u64) << 32 | (pos.x * SIDE + pos.z) as u64));
        for pos in waiting {
            let chunk = generated(&terrain, fluid.default_state(), at, pos);
            store.arrive(pos, Arrival::New(chunk));
            store.step();
        }
        while store.step() {}
        let mut digest = Digest::new();
        for z in 1..SIDE - 1 {
            for x in 1..SIDE - 1 {
                let light = store.light(ChunkPos { x, z }).unwrap();
                add(&mut digest, &light.sky);
                add(&mut digest, &light.block);
            }
        }
        if digest.0 != expected {
            differences.push(format!("{settings} {seed}: {:#x}", digest.0));
        }
    }
    assert!(differences.is_empty(), "differ: {differences:#?}");
}
