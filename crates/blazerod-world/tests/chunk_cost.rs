//! Cost and memory of flat chunks (`docs/PERF.md`): `cargo test --release -p blazerod-world --test
//! chunk_cost -- --ignored --nocapture --test-threads=1`.

use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use blazerod_data::Block;
use blazerod_world::{
    ChunkPos,
    chunk::Chunk,
    flat::{FlatGenerator, FlatSettings},
};

/// The chunks loaded by 100 scattered players at distance 10.
const LOADED: usize = 47_300;
/// The modified chunks of the write measurements.
const WRITTEN: usize = 10_000;
const OPERATIONS: usize = 4_000_000;

fn generator() -> FlatGenerator {
    FlatSettings::default_with(0).generator(-64, 384, 64)
}

fn chunks(generator: &FlatGenerator, count: usize) -> Vec<Arc<Chunk>> {
    (0..count)
        .map(|i| Arc::new(generator.generate(ChunkPos { x: i as i32, z: 0 })))
        .collect()
}

fn write(chunk: &mut Arc<Chunk>, y: i32, block: Block) {
    let chunk = Arc::get_mut(chunk).expect("chunk unique");
    black_box(chunk.set_block(3, y, 5, block.default_state()));
}

/// Pseudo-random integers, the same on every run.
fn random(count: usize) -> Vec<u64> {
    let mut seed = 1u64;
    (0..count)
        .map(|_| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            seed >> 16
        })
        .collect()
}

/// Nanoseconds per element.
fn each(elapsed: Duration, count: usize) -> f64 {
    elapsed.as_nanos() as f64 / count as f64
}

/// The median of seven passes, after a warmup one.
fn median(mut pass: impl FnMut() -> f64) -> f64 {
    pass();
    let mut times: Vec<f64> = (0..7).map(|_| pass()).collect();
    times.sort_unstable_by(f64::total_cmp);
    times[3]
}

/// The fastest of fifteen passes.
fn fastest(mut pass: impl FnMut() -> f64) -> f64 {
    (0..15).map(|_| pass()).fold(f64::INFINITY, f64::min)
}

/// Reading a block of the floor section, in `chunks` at random. Each position depends on the
/// previous block: it is the latency that is measured.
fn read(chunks: &[Arc<Chunk>], random: &[u64]) -> f64 {
    fastest(|| {
        let (mut state, start) = (0, Instant::now());
        for &r in random {
            let r = r.wrapping_add(state);
            let chunk = &chunks[(r >> 16) as usize % chunks.len()];
            let (x, y, z) = (r as i32 & 15, -64 + (r >> 4 & 15) as i32, (r >> 8) as i32);
            state = u64::from(chunk.block(x, y, z).id());
        }
        black_box(state);
        each(start.elapsed(), random.len())
    })
}

#[test]
#[ignore = "measurement"]
fn cost_of_flat_chunks() {
    let generator = generator();
    println!("size_of Chunk: {}", size_of::<Chunk>());

    let mut dropped = Vec::new();
    let generate = median(|| {
        let start = Instant::now();
        let produced = chunks(&generator, LOADED);
        let elapsed = start.elapsed();
        let start = Instant::now();
        drop(black_box(produced));
        dropped.push(each(start.elapsed(), LOADED));
        each(elapsed, LOADED)
    });
    dropped.sort_unstable_by(f64::total_cmp);
    println!("generation: {generate:.1} ns");
    println!("drop: {:.1} ns", dropped[dropped.len() / 2]);

    // First write: below the surface, then above (the heightmaps change).
    for (name, y) in [("without changing the heights", -62), ("going up", -60)] {
        let first = median(|| {
            let mut written = chunks(&generator, WRITTEN);
            let start = Instant::now();
            written.iter_mut().for_each(|c| write(c, y, Block::STONE));
            let elapsed = start.elapsed();
            black_box(written);
            each(elapsed, WRITTEN)
        });
        println!("first set_block, {name}: {first:.1} ns");
    }

    // Subsequent writes, which no longer copy anything.
    for (name, y, blocks) in [
        (
            "without changing the heights",
            -62,
            [Block::STONE, Block::DIRT],
        ),
        ("heights changed", -50, [Block::STONE, Block::AIR]),
    ] {
        let mut chunk = chunks(&generator, 1).pop().expect("one chunk");
        write(&mut chunk, y, blocks[0]);
        let next = median(|| {
            let start = Instant::now();
            for i in 0..OPERATIONS {
                write(&mut chunk, y, blocks[(i + 1) % 2]);
            }
            each(start.elapsed(), OPERATIONS)
        });
        println!("next set_block, {name}: {next:.1} ns");
    }
}

#[test]
#[ignore = "measurement"]
fn cost_of_block_reads() {
    let generator = generator();
    let random = random(OPERATIONS);
    let intact = chunks(&generator, LOADED);
    let mut written = chunks(&generator, LOADED);
    written.iter_mut().for_each(|c| write(c, -60, Block::STONE));
    println!(
        "read, one intact chunk: {:.2} ns",
        read(&intact[..1], &random)
    );
    println!(
        "read, one modified chunk: {:.2} ns",
        read(&written[..1], &random)
    );
    println!("scattered read, intact: {:.2} ns", read(&intact, &random));
    println!(
        "scattered read, modified: {:.2} ns",
        read(&written, &random)
    );
}

/// Private memory of the process, in bytes, read by PowerShell.
#[cfg(windows)]
fn private_bytes() -> i64 {
    let command = format!(
        "(Get-Process -Id {}).PrivateMemorySize64",
        std::process::id()
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &command])
        .output()
        .expect("powershell");
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim().parse().expect("a number of bytes")
}

#[cfg(windows)]
#[test]
#[ignore = "measurement"]
fn memory_of_flat_chunks() {
    const COUNT: usize = 200_000;
    let generator = generator();
    let start = private_bytes();
    let mut produced = chunks(&generator, COUNT);
    let intact = private_bytes();
    produced
        .iter_mut()
        .for_each(|c| write(c, -60, Block::STONE));
    let written = private_bytes();
    black_box(&produced);
    println!(
        "memory per intact chunk: {} bytes",
        (intact - start) / COUNT as i64
    );
    println!(
        "memory per modified chunk: {} bytes",
        (written - start) / COUNT as i64
    );
}
