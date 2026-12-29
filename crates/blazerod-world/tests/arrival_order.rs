//! Chunks read back from disk and new chunks, arriving in randomly drawn orders: the light does not
//! depend on the order and, without a block change, it is that of the world lit in one go.
//!
//! The large run, long, is launched separately: `cargo test --release -p blazerod-world --test
//! arrival_order -- --ignored`

use std::collections::HashSet;
use std::sync::Arc;

use blazerod_data::Block;
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::light::{
    ChunkLight, LightArea, LightEngine, SectionLight, SkySources, has_different_light_properties,
};
use blazerod_world::section::Section;

const GRID: i32 = 4;

/// Worlds of the large run that gave different results depending on the order.
const CHOSEN: [u64; 6] = [369, 1956, 2130, 3498, 4216, 5110];

#[derive(Clone, Copy)]
enum Step {
    Initialize,
    Light,
    Load,
}

#[derive(Clone)]
struct World {
    chunks: Vec<(Chunk, ChunkLight, SkySources)>,
    arrived: HashSet<ChunkPos>,
    lit: HashSet<ChunkPos>,
    /// Read back: their light is to be pulled.
    saved: HashSet<ChunkPos>,
}

fn positions() -> impl Iterator<Item = ChunkPos> {
    (0..GRID * GRID).map(|i| ChunkPos {
        x: i % GRID,
        z: i / GRID,
    })
}

/// `xorshift64`.
fn random(seed: &mut u64, below: usize) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % below as u64) as usize
}

impl World {
    /// A floor, platforms and scattered blocks, including emitters; nothing has arrived.
    fn random(seed: &mut u64) -> Self {
        let empty = Arc::new(Section::new(0, 1));
        let mut chunks: Vec<Chunk> = positions()
            .map(|pos| Chunk::new(pos, 0, vec![empty.clone(); 4]))
            .collect();
        let blocks = [
            Block::STONE,
            Block::STONE,
            Block::GLASS,
            Block::WATER,
            Block::OAK_LEAVES,
            Block::STONE_SLAB,
            Block::TORCH,
            Block::GLOWSTONE,
        ];
        let side = GRID as usize * 16;
        for _ in 0..40 {
            let block = blocks[random(seed, blocks.len())].default_state();
            let [x0, z0] = [random(seed, side), random(seed, side)];
            let y = random(seed, 48) as i32;
            let size = if block == Block::GLOWSTONE.default_state() {
                1
            } else {
                1 + random(seed, 20)
            };
            for x in x0..(x0 + size).min(side) {
                for z in z0..(z0 + size).min(side) {
                    let chunk = z / 16 * GRID as usize + x / 16;
                    chunks[chunk].set_block(x as i32, y, z as i32, block);
                }
            }
        }
        let chunks = chunks.into_iter().map(|chunk| {
            let sources = SkySources::new(&chunk);
            (chunk, ChunkLight::absent(4), sources)
        });
        Self {
            chunks: chunks.collect(),
            arrived: HashSet::new(),
            lit: HashSet::new(),
            saved: HashSet::new(),
        }
    }

    fn step(&mut self, engine: &mut LightEngine, chunks: &[ChunkPos], step: Step) {
        if !matches!(step, Step::Light) {
            self.arrived.extend(chunks);
        }
        if matches!(step, Step::Load) {
            self.saved.extend(chunks);
        }
        let (arrived, lit, saved) = (&self.arrived, &self.lit, &self.saved);
        for sky in [false, true] {
            let columns = self.chunks.iter_mut();
            let columns = columns.filter(|c| arrived.contains(&c.0.pos()));
            let loaded = |pos| arrived.contains(&pos);
            let area = if sky {
                LightArea::sky(columns.map(|(c, l, s)| (&*c, l, &*s)), loaded)
            } else {
                LightArea::new(columns.map(|(c, l, _)| (&*c, l)), loaded)
            };
            let area = area.lit(|pos| lit.contains(&pos));
            let mut area = area.pull_from(|pos| saved.contains(&pos));
            match step {
                Step::Initialize => engine.initialize(&mut area, chunks),
                Step::Light => engine.light(&mut area, chunks),
                Step::Load => engine.load(&mut area, chunks),
            };
        }
        if !matches!(step, Step::Initialize) {
            self.lit.extend(chunks);
        }
    }

    /// A batch of changes in arrived chunks, lit or not.
    fn change(&mut self, engine: &mut LightEngine, seed: &mut u64) {
        let (mut blocks, mut sections) = (Vec::new(), Vec::new());
        for _ in 0..1 + random(seed, 60) {
            let [x, z] = [0; 2].map(|_| random(seed, GRID as usize * 16) as i32);
            let y = random(seed, 48) as i32;
            let block = [
                Block::AIR,
                Block::AIR,
                Block::STONE,
                Block::TORCH,
                Block::GLASS,
            ][random(seed, 5)];
            let (chunk, _, sources) = &mut self.chunks[(z / 16 * GRID + x / 16) as usize];
            if !self.arrived.contains(&chunk.pos()) {
                continue;
            }
            let filled = |c: &Chunk| c.sections()[(y >> 4) as usize].counts().non_empty != 0;
            let was = filled(chunk);
            let Some(old) = chunk.set_block(x, y, z, block.default_state()) else {
                continue;
            };
            if was != filled(chunk) {
                sections.push([x >> 4, y >> 4, z >> 4]);
            }
            if has_different_light_properties(old, block.default_state()) {
                sources.update(chunk, x, y, z);
                blocks.push([x, y, z]);
            }
        }
        let (arrived, lit) = (&self.arrived, &self.lit);
        for sky in [false, true] {
            let columns = self.chunks.iter_mut();
            let columns = columns.filter(|c| arrived.contains(&c.0.pos()));
            let loaded = |pos| arrived.contains(&pos);
            let area = if sky {
                LightArea::sky(columns.map(|(c, l, s)| (&*c, l, &*s)), loaded)
            } else {
                LightArea::new(columns.map(|(c, l, _)| (&*c, l)), loaded)
            };
            engine.update(&mut area.lit(|pos| lit.contains(&pos)), &blocks, &sections);
        }
    }

    /// The light of the whole world lit in one go.
    fn all_at_once(&self) -> Self {
        let mut world = self.clone();
        world.arrived.clear();
        world.lit.clear();
        for chunk in &mut world.chunks {
            chunk.1 = ChunkLight::absent(4);
        }
        let all: Vec<ChunkPos> = positions().collect();
        let mut engine = LightEngine::default();
        world.step(&mut engine, &all, Step::Initialize);
        world.step(&mut engine, &all, Step::Light);
        world
    }

    fn levels(&self) -> Vec<Option<Vec<u8>>> {
        let layers = self.chunks.iter().flat_map(|c| [&c.1.block, &c.1.sky]);
        let level = |section: &SectionLight| match section {
            SectionLight::Absent | SectionLight::Waiting(_) => None,
            SectionLight::Uniform(level) => Some(vec![level * 0x11; 2048]),
            SectionLight::Data(data) => Some(data.to_vec()),
        };
        layers.flatten().map(level).collect()
    }
}

/// The chunks of `saved` arrive read back, the others go through both steps.
fn arrive(world: &mut World, saved: &[Option<ChunkLight>], i: usize, engine: &mut LightEngine) {
    let pos = positions().nth(i).expect("in the grid");
    let step = match &saved[i] {
        Some(light) => {
            world.chunks[i].1 = light.clone();
            Step::Load
        }
        None => Step::Initialize,
    };
    world.step(engine, &[pos], step);
}

/// Each chunk arrives, and the new ones are lit, in a randomly drawn order.
fn interleaved(world: &World, saved: &[Option<ChunkLight>], seed: &mut u64) -> World {
    let mut world = world.clone();
    let mut engine = LightEngine::default();
    loop {
        let mut ready = Vec::new();
        for (i, pos) in positions().enumerate() {
            if !world.arrived.contains(&pos) {
                ready.push((i, pos, false));
            } else if !world.lit.contains(&pos)
                && positions()
                    .filter(|p| (p.x - pos.x).abs() <= 1 && (p.z - pos.z).abs() <= 1)
                    .all(|p| world.arrived.contains(&p))
            {
                ready.push((i, pos, true));
            }
        }
        if ready.is_empty() {
            return world;
        }
        match ready[random(seed, ready.len())] {
            (_, pos, true) => world.step(&mut engine, &[pos], Step::Light),
            (i, ..) => arrive(&mut world, saved, i, &mut engine),
        }
    }
}

/// All chunks arrive in a randomly drawn order, blocks change, then the new ones are lit, still in
/// the same order.
fn changed(world: &World, saved: &[Option<ChunkLight>], mut changes: u64, seed: &mut u64) -> World {
    let mut world = world.clone();
    let mut engine = LightEngine::default();
    let mut order: Vec<usize> = (0..saved.len()).collect();
    for i in (1..order.len()).rev() {
        order.swap(i, random(seed, i + 1));
    }
    for i in order {
        arrive(&mut world, saved, i, &mut engine);
    }
    for _ in 0..3 {
        world.change(&mut engine, &mut changes);
    }
    for (i, pos) in positions().enumerate() {
        if saved[i].is_none() {
            world.step(&mut engine, &[pos], Step::Light);
        }
    }
    world
}

/// A world, in which each chunk is read back or new, in four arrival orders.
fn check(start: u64) {
    let mut seed = start.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let fresh = World::random(&mut seed).all_at_once();
    // What the disk keeps: a uniform layer at 0 is not written.
    let saved: Vec<Option<ChunkLight>> = fresh
        .chunks
        .iter()
        .map(|(_, light, _)| {
            let mut light = light.clone();
            for section in light.block.iter_mut().chain(&mut light.sky) {
                match section {
                    SectionLight::Uniform(0) => *section = SectionLight::Absent,
                    SectionLight::Uniform(level) => {
                        *section = SectionLight::Data(Arc::new([*level * 0x11; 2048]));
                    }
                    _ => {}
                }
            }
            (random(&mut seed, 2) == 0).then_some(light)
        })
        .collect();
    let mut nothing = fresh.clone();
    nothing.arrived.clear();
    nothing.lit.clear();
    for chunk in &mut nothing.chunks {
        chunk.1 = ChunkLight::absent(4);
    }
    let changes = seed | 1;
    let first = changed(&nothing, &saved, changes, &mut seed.clone()).levels();
    for order in 0..4u64 {
        // Each order has its own draw: a world can be replayed on its own.
        let mut seed = seed ^ (order + 1).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let levels = interleaved(&nothing, &saved, &mut seed).levels();
        assert!(levels == fresh.levels(), "world {start}, order {order}");
        let levels = changed(&nothing, &saved, changes, &mut seed).levels();
        assert!(
            levels == first,
            "with changes: world {start}, order {order}"
        );
    }
}

#[test]
fn saved_and_new_chunks_give_the_same_light_in_any_order() {
    CHOSEN.into_iter().for_each(check);
}

#[test]
#[ignore = "long: see the command at the top of the file"]
fn many_worlds_give_the_same_light_in_any_order() {
    std::thread::scope(|scope| {
        for thread in 0..6 {
            scope.spawn(move || (1..=6000).filter(|w| w % 6 == thread).for_each(check));
        }
    });
}
