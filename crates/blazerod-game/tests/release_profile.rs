//! The chunk paths which the release profile is chosen on (`docs/PERF.md`): `cargo test --release
//! -p blazerod-game --test release_profile -- --ignored --nocapture`.

use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use blazerod_data::{Block, synced};
use blazerod_game::chunk_packet::encode_level_chunk;
use blazerod_nbt::{read_named, write_named};
use blazerod_protocol::FrameEncoder;
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::light::{ChunkLight, LightArea, LightEngine};
use blazerod_world::region::{Compression, RegionStorage};
use blazerod_world::saved_chunk::{Dimension, SavedChunk, read};
use blazerod_world::section::Section;

const CHUNKS: i32 = 16;

/// Hills of several kinds of stone and ore with caves, so that palettes and compression have
/// something to do.
fn terrain(pos: ChunkPos) -> Chunk {
    let kinds = [
        Block::STONE,
        Block::STONE,
        Block::STONE,
        Block::GRANITE,
        Block::DIORITE,
        Block::ANDESITE,
        Block::DIRT,
        Block::GRAVEL,
        Block::COAL_ORE,
        Block::IRON_ORE,
    ];
    let hash = |x: i32, y: i32, z: i32| {
        let mut h = (x.wrapping_mul(73_856_093)
            ^ y.wrapping_mul(19_349_663)
            ^ z.wrapping_mul(83_492_791)) as u32;
        h ^= h >> 13;
        (h.wrapping_mul(0x5bd1_e995) >> 8) as usize
    };
    let empty = Arc::new(Section::new(0, 1));
    let mut chunk = Chunk::new(pos, -64, vec![empty; 24]);
    for x in pos.x * 16..pos.x * 16 + 16 {
        for z in pos.z * 16..pos.z * 16 + 16 {
            let top = 64 + (hash(x >> 2, 0, z >> 2) % 12) as i32;
            for y in -64..top {
                let block = if hash(x >> 2, y >> 2, z >> 2) % 9 == 0 {
                    continue;
                } else if y + 1 == top {
                    Block::GRASS_BLOCK
                } else {
                    kinds[hash(x >> 1, y >> 1, z >> 1) % kinds.len()]
                };
                chunk.set_block(x, y, z, block.default_state());
            }
        }
    }
    chunk
}

fn lit(chunk: &Chunk) -> ChunkLight {
    let mut light = ChunkLight::absent(24);
    let pos = chunk.pos();
    let mut engine = LightEngine::default();
    let mut area = LightArea::new([(chunk, &mut light)], |p| p == pos);
    engine.initialize(&mut area, &[pos]);
    engine.light(&mut area, &[pos]);
    drop(area);
    light
}

/// Runs `pass` over every chunk many times and prints the fastest and the median time per chunk.
/// The fastest is the one a shared machine disturbs the least.
fn report(name: &str, mut pass: impl FnMut()) {
    let mut times: Vec<f64> = (0..41)
        .map(|_| {
            let start = Instant::now();
            pass();
            start.elapsed().as_secs_f64() * 1e6 / f64::from(CHUNKS)
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!(
        "{name}: min {:.1} us/chunk, median {:.1}",
        times[0], times[20]
    );
}

#[test]
#[ignore = "measurement, in release"]
fn chunk_paths() {
    let dimension = Dimension {
        min_y: -64,
        height: 384,
        sky_light: true,
        biomes: &synced::WORLDGEN_BIOME.registry,
    };
    let chunks: Vec<(Chunk, ChunkLight)> = (0..CHUNKS)
        .map(|i| {
            let chunk = terrain(ChunkPos { x: i, z: 0 });
            let light = lit(&chunk);
            (chunk, light)
        })
        .collect();

    let mut bodies: Vec<Vec<u8>> = vec![Vec::new(); chunks.len()];
    report("packet encoding", || {
        for ((chunk, light), body) in chunks.iter().zip(&mut bodies) {
            body.clear();
            encode_level_chunk(black_box(chunk), light, None, body).unwrap();
        }
    });
    let mut encoder = FrameEncoder::default();
    let mut frame = Vec::new();
    report("packet compression", || {
        for body in &bodies {
            frame.clear();
            encoder
                .encode(black_box(body), Some(256), &mut frame)
                .unwrap();
        }
    });

    let saved: Vec<SavedChunk> = chunks
        .iter()
        .map(|(chunk, light)| SavedChunk::new(chunk.clone(), light.clone()))
        .collect();
    let mut nbt: Vec<Vec<u8>> = vec![Vec::new(); saved.len()];
    report("NBT writing", || {
        for (saved, nbt) in saved.iter().zip(&mut nbt) {
            nbt.clear();
            write_named(&black_box(saved).write(&dimension), nbt);
        }
    });
    report("NBT reading", || {
        for (i, nbt) in nbt.iter().enumerate() {
            let pos = ChunkPos { x: i as i32, z: 0 };
            let (root, _) = read_named(black_box(nbt), u64::MAX).unwrap();
            black_box(read(&root, pos, &dimension).unwrap());
        }
    });

    let folder = std::env::temp_dir().join(format!("release-profile-{}", std::process::id()));
    let mut storage = RegionStorage::new(&folder, Compression::Deflate, false);
    report("region writing", || {
        for (i, nbt) in nbt.iter().enumerate() {
            let pos = ChunkPos { x: i as i32, z: 0 };
            storage.write(pos, black_box(nbt)).unwrap();
        }
    });
    report("region reading", || {
        for i in 0..CHUNKS {
            black_box(storage.read(ChunkPos { x: i, z: 0 }).unwrap());
        }
    });
    storage.close().unwrap();
    std::fs::remove_dir_all(folder).unwrap();
    let size = |all: &[Vec<u8>]| all.iter().map(Vec::len).sum::<usize>() / all.len();
    println!("packet {} B, NBT {} B", size(&bodies), size(&nbt));
}
