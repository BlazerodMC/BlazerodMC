//! Cost of the light engine, block and sky, and memory of the layers (`docs/PERF.md`): `cargo test
//! --release -p blazerod-world --test light_perf -- --ignored --nocapture`. The same world and the
//! same operations were measured on the vanilla classes.

use std::hint::black_box;
use std::sync::Arc;
use std::time::Instant;

use blazerod_data::{Block, BlockState};
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::flat::FlatSettings;
use blazerod_world::light::{
    Arrival, ChunkLight, LightArea, LightEngine, LightStore, SectionLight, SkySources,
};
use blazerod_world::section::{Blocks, Section};

/// Stone up to 63, caves of one fifth between 0 and 47, lava at the bottom and scattered glowstone.
fn terrain(x: i32, y: i32, z: i32) -> Block {
    let hash = |x: i32, y: i32, z: i32| {
        let mut h = (x.wrapping_mul(73_856_093)
            ^ y.wrapping_mul(19_349_663)
            ^ z.wrapping_mul(83_492_791)) as u32;
        h ^= h >> 13;
        h.wrapping_mul(0x5bd1_e995) >> 8
    };
    if y >= 64 {
        Block::AIR
    } else if !(0..48).contains(&y) || hash(x >> 2, y >> 2, z >> 2) % 5 != 0 {
        Block::STONE
    } else if y < 10 {
        Block::LAVA
    } else if hash(x, y, z) % 101 == 0 {
        Block::GLOWSTONE
    } else {
        Block::AIR
    }
}

fn chunk(cx: i32, cz: i32) -> Chunk {
    let empty = Arc::new(Section::new(0, 1));
    let mut chunk = Chunk::new(ChunkPos { x: cx, z: cz }, -64, vec![empty; 24]);
    for x in cx * 16..cx * 16 + 16 {
        for z in cz * 16..cz * 16 + 16 {
            for y in -64..64 {
                chunk.set_block(x, y, z, terrain(x, y, z).default_state());
            }
        }
    }
    chunk
}

/// The nine chunks, the only ones loaded.
fn window(chunks: &mut [(Chunk, ChunkLight)]) -> LightArea<'_> {
    let chunks = chunks.iter_mut().map(|(c, l)| (&*c, l));
    LightArea::new(chunks, |pos| {
        (0..3).contains(&pos.x) && (0..3).contains(&pos.z)
    })
}

struct World {
    chunks: Vec<(Chunk, ChunkLight)>,
    engine: LightEngine,
}

impl World {
    fn new() -> Self {
        let chunks = (0..9).map(|i| (chunk(i % 3, i / 3), ChunkLight::absent(24)));
        let mut world = Self {
            chunks: chunks.collect(),
            engine: LightEngine::default(),
        };
        let all: Vec<ChunkPos> = world.chunks.iter().map(|c| c.0.pos()).collect();
        let mut area = window(&mut world.chunks);
        world.engine.initialize(&mut area, &all);
        world.engine.light(&mut area, &all);
        drop(area);
        world
    }

    /// Writes the blocks, outside the measurement, then measures light.
    fn change(&mut self, blocks: &[[i32; 3]], block: Block) -> f64 {
        let mut sections = Vec::new();
        for &[x, y, z] in blocks {
            let chunk = &mut self.chunks[((z >> 4) * 3 + (x >> 4)) as usize].0;
            let section = ((y + 64) >> 4) as usize;
            let filled = |c: &Chunk| c.sections()[section].counts().non_empty != 0;
            let was = filled(chunk);
            chunk.set_block(x, y, z, block.default_state());
            if was != filled(chunk) {
                sections.push([x >> 4, y >> 4, z >> 4]);
            }
        }
        let start = Instant::now();
        let mut area = window(&mut self.chunks);
        black_box(self.engine.update(&mut area, blocks, &sections));
        drop(area);
        start.elapsed().as_secs_f64() * 1e6
    }
}

/// Median of the measurements, after as much warmup.
fn median(count: usize, mut measure: impl FnMut() -> f64) -> f64 {
    for _ in 0..count {
        measure();
    }
    let mut times: Vec<f64> = (0..count).map(|_| measure()).collect();
    times.sort_by(f64::total_cmp);
    times[count / 2]
}

#[test]
#[ignore = "measurement, to run in release"]
fn light_timings() {
    let mut engine = LightEngine::default();
    let center = chunk(1, 1);
    let alone = median(300, || {
        let mut light = ChunkLight::absent(24);
        let start = Instant::now();
        let mut area = LightArea::new([(&center, &mut light)], |pos| pos == center.pos());
        engine.initialize(&mut area, &[center.pos()]);
        engine.light(&mut area, &[center.pos()]);
        drop(area);
        let elapsed = start.elapsed().as_secs_f64() * 1e6;
        black_box(light);
        elapsed
    });
    let mut world = World::new();
    let surrounded = median(300, || {
        let start = Instant::now();
        let mut area = window(&mut world.chunks).pull_from(|pos| pos != center.pos());
        world.engine.initialize(&mut area, &[center.pos()]);
        black_box(world.engine.light(&mut area, &[center.pos()]));
        start.elapsed().as_secs_f64() * 1e6
    });
    let torch = [[24, 64, 24]];
    let torch = median(2000, || {
        world.change(&torch, Block::TORCH) + world.change(&torch, Block::AIR)
    });
    let lake: Vec<[i32; 3]> = (4..44)
        .flat_map(|x| (4..44).flat_map(move |z| (64..67).map(move |y| [x, y, z])))
        .collect();
    let lava = median(100, || {
        world.change(&lake, Block::LAVA);
        world.change(&lake, Block::AIR)
    });
    println!("chunk_alone_us={alone:.1}");
    println!("chunk_surrounded_us={surrounded:.1}");
    println!("torch_pair_us={torch:.2}");
    println!("lava_removal_us={lava:.0}");
}

/// The nine chunks, their sky and their sources.
struct Sky {
    chunks: Vec<(Chunk, ChunkLight, SkySources)>,
    engine: LightEngine,
}

fn sky_window(chunks: &mut [(Chunk, ChunkLight, SkySources)]) -> LightArea<'_> {
    let chunks = chunks.iter_mut().map(|(c, l, s)| (&*c, l, &*s));
    LightArea::sky(chunks, |pos| {
        (0..3).contains(&pos.x) && (0..3).contains(&pos.z)
    })
}

impl Sky {
    fn new() -> Self {
        let chunks = (0..9).map(|i| {
            let chunk = chunk(i % 3, i / 3);
            let sources = SkySources::new(&chunk);
            (chunk, ChunkLight::absent(24), sources)
        });
        let mut world = Self {
            chunks: chunks.collect(),
            engine: LightEngine::default(),
        };
        let all: Vec<ChunkPos> = world.chunks.iter().map(|c| c.0.pos()).collect();
        let mut area = sky_window(&mut world.chunks);
        world.engine.initialize(&mut area, &all);
        world.engine.light(&mut area, &all);
        drop(area);
        world
    }

    /// Like [`World::change`]; the source update is measured with the light.
    fn change(&mut self, blocks: &[[i32; 3]], block: Block) -> f64 {
        let mut sections = Vec::new();
        let mut time = 0.0;
        for &[x, y, z] in blocks {
            let (chunk, _, sources) = &mut self.chunks[((z >> 4) * 3 + (x >> 4)) as usize];
            let section = ((y + 64) >> 4) as usize;
            let filled = |c: &Chunk| c.sections()[section].counts().non_empty != 0;
            let was = filled(chunk);
            chunk.set_block(x, y, z, block.default_state());
            if was != filled(chunk) {
                sections.push([x >> 4, y >> 4, z >> 4]);
            }
            let start = Instant::now();
            sources.update(chunk, x, y, z);
            time += start.elapsed().as_secs_f64() * 1e6;
        }
        let start = Instant::now();
        let mut area = sky_window(&mut self.chunks);
        black_box(self.engine.update(&mut area, blocks, &sections));
        drop(area);
        time + start.elapsed().as_secs_f64() * 1e6
    }
}

/// Sections of a layer: absent, without an array, then distinct arrays.
fn memory(layer: &[SectionLight]) -> (usize, usize, usize) {
    let (mut absent, mut uniform, mut arrays) = (0, 0, Vec::new());
    for section in layer {
        match section {
            SectionLight::Absent => absent += 1,
            SectionLight::Uniform(_) => uniform += 1,
            // Arrays shared between all chunks cost this one nothing.
            SectionLight::Data(data) | SectionLight::Waiting(data) => {
                if !data.iter().all(|&b| b == 0) && !data.iter().all(|&b| b == 0xff) {
                    arrays.push(Arc::as_ptr(data));
                }
            }
        }
    }
    (absent, uniform, arrays.len())
}

#[test]
#[ignore = "measurement, to run in release"]
fn sky_timings() {
    let mut engine = LightEngine::default();
    let center = chunk(1, 1);
    let sources = SkySources::new(&center);
    let alone = median(300, || {
        let mut light = ChunkLight::absent(24);
        let start = Instant::now();
        let chunks = [(&center, &mut light, &sources)];
        let mut area = LightArea::sky(chunks, |pos| pos == center.pos());
        engine.initialize(&mut area, &[center.pos()]);
        engine.light(&mut area, &[center.pos()]);
        drop(area);
        let elapsed = start.elapsed().as_secs_f64() * 1e6;
        black_box(light);
        elapsed
    });
    let columns = median(2000, || {
        let start = Instant::now();
        black_box(SkySources::new(black_box(&center)));
        start.elapsed().as_secs_f64() * 1e6
    });
    let mut world = Sky::new();
    let surrounded = median(300, || {
        let start = Instant::now();
        let mut area = sky_window(&mut world.chunks).pull_from(|pos| pos != center.pos());
        world.engine.initialize(&mut area, &[center.pos()]);
        black_box(world.engine.light(&mut area, &[center.pos()]));
        start.elapsed().as_secs_f64() * 1e6
    });
    println!("sky_chunk_surrounded_us={surrounded:.1}");
    let block = [[24, 100, 24]];
    let shade = median(1000, || {
        world.change(&block, Block::STONE) + world.change(&block, Block::AIR)
    });
    let roof: Vec<[i32; 3]> = (4..44)
        .flat_map(|x| (4..44).map(move |z| [x, 100, z]))
        .collect();
    let roof = median(50, || {
        world.change(&roof, Block::STONE) + world.change(&roof, Block::AIR)
    });
    println!("sky_chunk_alone_us={alone:.1}");
    println!("sky_sources_us={columns:.2}");
    println!("sky_block_pair_us={shade:.1}");
    println!("sky_roof_pair_us={roof:.0}");

    let flat = FlatSettings::default_with(0).generator(-64, 384, 1);
    let flat = flat.generate(ChunkPos { x: 0, z: 0 });
    for (name, chunk) in [("flat", &flat), ("rugged", &center)] {
        let sources = SkySources::new(chunk);
        let mut light = ChunkLight::absent(24);
        let mut area = LightArea::sky([(chunk, &mut light, &sources)], |_| false);
        engine.initialize(&mut area, &[chunk.pos()]);
        engine.light(&mut area, &[chunk.pos()]);
        drop(area);
        let mut area = LightArea::new([(chunk, &mut light)], |_| false);
        engine.initialize(&mut area, &[chunk.pos()]);
        engine.light(&mut area, &[chunk.pos()]);
        drop(area);
        println!(
            "{name} (absent, uniform, own arrays) sky={:?} blocks={:?}",
            memory(&light.sky),
            memory(&light.block)
        );
    }
}

/// Traversing a paletted section, entry by entry or all at once (#21).
#[test]
#[ignore = "measurement, to run in release"]
fn unpack_timings() {
    let mut blocks = Blocks::new(0, BlockState::COUNT);
    for index in 0..4096 {
        blocks.set(index, (index * 7 % 29) as u16);
    }
    let mut out = [0; 4096];
    let gets = median(2000, || {
        let start = Instant::now();
        let blocks = black_box(&blocks);
        for (index, value) in out.iter_mut().enumerate() {
            *value = blocks.get(index);
        }
        black_box(&out);
        start.elapsed().as_secs_f64() * 1e6
    });
    let unpack = median(2000, || {
        let start = Instant::now();
        black_box(&blocks).unpack(&mut out);
        black_box(&out);
        start.elapsed().as_secs_f64() * 1e6
    });
    println!("get_4096_us={gets:.2}\nunpack_us={unpack:.2}");
}

/// The throughput of [`LightStore`], on a single thread, for a player at view distance 10: 25 × 25
/// wanted chunks, so 27 × 27 read.
#[test]
#[ignore = "measurement, to run in release"]
fn store_timings() {
    let flat = FlatSettings::default_with(0).generator(-64, 384, 1);
    let ring: Vec<ChunkPos> = (-1..26)
        .flat_map(|x| (-1..26).map(move |z| ChunkPos { x, z }))
        .collect();
    let inner = |pos: &&ChunkPos| (0..25).contains(&pos.x) && (0..25).contains(&pos.z);
    let smooth: Vec<Chunk> = ring.iter().map(|&pos| flat.generate(pos)).collect();
    let rough: Vec<Chunk> = ring.iter().map(|pos| chunk(pos.x, pos.z)).collect();
    for (name, chunks) in [("flat", smooth), ("rugged", rough)] {
        let mut saved: Vec<ChunkLight> = Vec::new();
        for (round, label) in ["computed", "read back"].into_iter().enumerate() {
            let mut store = LightStore::default();
            let start = Instant::now();
            for &pos in ring.iter().filter(inner) {
                store.want(pos, true);
            }
            store.take_requests();
            for (i, chunk) in chunks.iter().enumerate() {
                let arrival = match saved.get(i) {
                    Some(light) => Arrival::Saved(chunk.clone(), light.clone()),
                    None => Arrival::New(chunk.clone()),
                };
                store.arrive(ring[i], arrival);
                while store.step() {}
                black_box(store.take_updates());
            }
            let spent = start.elapsed().as_secs_f64();
            println!(
                "store_{name}_{label}_chunks_per_s={:.0}",
                ring.len() as f64 / spent
            );
            if round == 0 {
                saved = ring
                    .iter()
                    .map(|&pos| store.light(pos).expect("arrived").clone())
                    .collect();
            }
        }
    }
}

/// A hundred players at view distance 10, each with their own area, all leaving together: the time
/// to release everything.
#[test]
#[ignore = "measurement, to run in release"]
fn departure_timings() {
    let flat = FlatSettings::default_with(0).generator(-64, 384, 1);
    let wanted: Vec<ChunkPos> = (0..100)
        .flat_map(|player| {
            (0..25).flat_map(move |x| {
                (0..25).map(move |z| ChunkPos {
                    x: player * 40 + x,
                    z,
                })
            })
        })
        .collect();
    let mut store = LightStore::default();
    wanted.iter().for_each(|&pos| store.want(pos, true));
    for (pos, _) in store.take_requests() {
        store.arrive(pos, Arrival::New(flat.generate(pos)));
    }
    let centers = (0..100)
        .map(|player| ChunkPos {
            x: player * 40,
            z: 0,
        })
        .collect();
    let start = Instant::now();
    store.set_centers(centers);
    println!("set_centers_ms={:.0}", start.elapsed().as_secs_f64() * 1e3);
    while store.step() {}
    black_box(store.take_updates());
    let start = Instant::now();
    wanted.iter().for_each(|&pos| store.want(pos, false));
    black_box(store.take_updates());
    let dropped = store.take_requests().len();
    println!(
        "departure_wanted={} dropped={dropped} ms={:.0}",
        wanted.len(),
        start.elapsed().as_secs_f64() * 1e3
    );
}
