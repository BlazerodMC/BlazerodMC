//! The state of the light thread: on the worlds drawn here, chunks that are wanted, released and
//! come back give the light of the world lit all at once, and nothing is sendable before its
//! neighbors. The test disk goes through writing and reading back saved chunks.
//!
//! The large run, long, is launched separately: `cargo test --release -p blazerod-world --test
//! light_store -- --ignored`

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use blazerod_data::{Block, BlockState, synced};
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::flat::{FlatSettings, Layer};
use blazerod_world::light::{
    Arrival, ChunkLight, LightArea, LightEngine, LightStore, SectionLight, SkySources,
    has_different_light_properties,
};
use blazerod_world::saved_chunk::{Dimension, SavedChunk, read};
use blazerod_world::section::Section;

type Pos = (i32, i32);

fn at((x, z): Pos) -> ChunkPos {
    ChunkPos { x, z }
}

fn near((x, z): Pos) -> impl Iterator<Item = Pos> {
    (-1..=1).flat_map(move |dz| (-1..=1).map(move |dx| (x + dx, z + dz)))
}

/// `xorshift64`.
fn random(seed: &mut u64, below: usize) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % below as u64) as usize
}

/// A square world of `side` chunks surrounded by a ring, with platforms and scattered blocks.
struct World {
    side: i32,
    chunks: BTreeMap<Pos, Chunk>,
    /// The light of the world lit all at once.
    truth: BTreeMap<Pos, ChunkLight>,
}

/// The empty chunks of a square of `side` and of its ring.
fn empty_chunks(side: i32, sections: usize) -> BTreeMap<Pos, Chunk> {
    let empty = Arc::new(Section::new(0, 1));
    let ring = -1..=side;
    ring.clone()
        .flat_map(|x| ring.clone().map(move |z| (x, z)))
        .map(|pos| (pos, Chunk::new(at(pos), 0, vec![empty.clone(); sections])))
        .collect()
}

impl World {
    fn new(side: i32, chunks: BTreeMap<Pos, Chunk>) -> Self {
        let truth = all_at_once(&chunks);
        Self {
            side,
            chunks,
            truth,
        }
    }

    fn random(seed: &mut u64, side: i32) -> Self {
        let mut chunks = empty_chunks(side, 4);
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
        let width = (side as usize + 2) * 16;
        // Often few blocks: some sections are then only kept for a neighbor.
        let blocks_count = 1 + random(seed, (side as usize + 2) * (side as usize + 2));
        for _ in 0..blocks_count {
            let block = blocks[random(seed, blocks.len())].default_state();
            let [x0, z0] = [0; 2].map(|_| random(seed, width) as i32 - 16);
            let y = random(seed, 48) as i32;
            let size = if block == Block::GLOWSTONE.default_state() {
                1
            } else {
                1 + random(seed, 20) as i32
            };
            for x in x0..x0 + size {
                for z in z0..z0 + size {
                    if let Some(chunk) = chunks.get_mut(&(x >> 4, z >> 4)) {
                        chunk.set_block(x, y, z, block);
                    }
                }
            }
        }
        Self::new(side, chunks)
    }

    /// Another world shape: 3 to 8 chunks per side and 3 to 10 sections, large slabs at section
    /// boundaries, hollow shells and sources at the edges.
    fn shaped(seed: &mut u64) -> Self {
        let side = 3 + random(seed, 6) as i32;
        let sections = 3 + random(seed, 8);
        let mut chunks = empty_chunks(side, sections);
        let width = (side as usize + 2) * 16;
        let height = sections * 16;
        let solid = [Block::STONE, Block::GLASS, Block::OAK_LEAVES, Block::WATER];
        let mut set = |x: i32, y: i32, z: i32, block: Block| {
            if let Some(chunk) = chunks.get_mut(&(x >> 4, z >> 4))
                && (0..height as i32).contains(&y)
            {
                chunk.set_block(x, y, z, block.default_state());
            }
        };
        for _ in 0..1 + random(seed, 10) {
            let [x0, z0] = [0; 2].map(|_| random(seed, width) as i32 - 16);
            let kind = random(seed, 4);
            let block = solid[random(seed, solid.len())];
            match kind {
                // A slab, at the bottom or top of a section.
                0 => {
                    let y = (16 * random(seed, sections + 1)) as i32 - random(seed, 2) as i32;
                    let [w, d] = [0; 2].map(|_| 4 + random(seed, 44) as i32);
                    for x in x0..x0 + w {
                        (z0..z0 + d).for_each(|z| set(x, y, z, block));
                    }
                }
                // A hollow shell.
                1 => {
                    let y0 = random(seed, height) as i32;
                    let [w, h, d] = [0; 3].map(|_| 2 + random(seed, 20) as i32);
                    for x in 0..=w {
                        for y in 0..=h {
                            for z in 0..=d {
                                if x == 0 || x == w || y == 0 || y == h || z == 0 || z == d {
                                    set(x0 + x, y0 + y, z0 + z, block);
                                }
                            }
                        }
                    }
                }
                // A source at the edge of a chunk.
                2 => {
                    let source = [Block::TORCH, Block::GLOWSTONE][random(seed, 2)];
                    let x = (x0 & !15) + [0, 15][random(seed, 2)];
                    set(x, random(seed, height) as i32, z0, source);
                }
                // A few blocks.
                _ => {
                    for _ in 0..1 + random(seed, 6) {
                        let [dx, dz] = [0; 2].map(|_| random(seed, 8) as i32);
                        let y = random(seed, height) as i32;
                        set(x0 + dx, y, z0 + dz, Block::STONE);
                    }
                }
            }
        }
        Self::new(side, chunks)
    }

    /// The chunks the tick may want: without the ring.
    fn inner(&self) -> impl Iterator<Item = Pos> {
        let side = self.side;
        (0..side).flat_map(move |x| (0..side).map(move |z| (x, z)))
    }
}

fn all_at_once(chunks: &BTreeMap<Pos, Chunk>) -> BTreeMap<Pos, ChunkLight> {
    let absent = |chunk: &Chunk| ChunkLight::absent(chunk.sections().len());
    let mut lights: Vec<ChunkLight> = chunks.values().map(absent).collect();
    let sources: Vec<SkySources> = chunks.values().map(SkySources::new).collect();
    let all: Vec<ChunkPos> = chunks.keys().map(|&pos| at(pos)).collect();
    let mut engine = LightEngine::default();
    let loaded = |pos: ChunkPos| chunks.contains_key(&(pos.x, pos.z));
    let columns = chunks.values().zip(&mut lights);
    let mut area = LightArea::new(columns, loaded).lit(|_| false);
    engine.initialize(&mut area, &all);
    engine.light(&mut area, &all);
    drop(area);
    let columns = chunks.values().zip(&mut lights).zip(&sources);
    let mut area = LightArea::sky(columns.map(|((c, l), s)| (c, l, s)), loaded).lit(|_| false);
    engine.initialize(&mut area, &all);
    engine.light(&mut area, &all);
    drop(area);
    chunks.keys().copied().zip(lights).collect()
}

/// The light as it comes back from disk: written then read back like a chunk.
fn saved(chunk: &Chunk, light: ChunkLight) -> ChunkLight {
    let dimension = Dimension {
        min_y: 0,
        height: chunk.sections().len() as u16 * 16,
        sky_light: true,
        biomes: &synced::WORLDGEN_BIOME.registry,
    };
    let root = SavedChunk::new(chunk.clone(), light).write(&dimension);
    read(&root, chunk.pos(), &dimension)
        .expect("read back")
        .light
}

fn levels(light: &ChunkLight) -> Vec<Option<Vec<u8>>> {
    let level = |section: &SectionLight| match section {
        SectionLight::Absent | SectionLight::Waiting(_) => None,
        SectionLight::Uniform(level) => Some(vec![level * 0x11; 2048]),
        SectionLight::Data(data) => Some(data.to_vec()),
    };
    light.block.iter().chain(&light.sky).map(level).collect()
}

/// The state, and what the disk and the tick do with it.
struct Run<'a> {
    world: &'a World,
    store: LightStore,
    /// The unanswered requests.
    requested: Vec<Pos>,
    /// The light of the chunks saved with it, as it will be read back.
    disk: BTreeMap<Pos, ChunkLight>,
    wanted: BTreeSet<Pos>,
    /// What the tick believes: chunk wanted and announced, sendable or not, with the light of the
    /// last news.
    told: BTreeMap<Pos, (bool, ChunkLight)>,
    unreadable: BTreeSet<Pos>,
    /// Those the state treats as walls: answered as unreadable, not yet read back.
    walls: BTreeSet<Pos>,
    /// Lights are not compared with the world lit all at once: only with another run.
    unchecked: bool,
}

impl<'a> Run<'a> {
    fn new(world: &'a World) -> Self {
        Self {
            world,
            store: LightStore::default(),
            requested: Vec::new(),
            disk: BTreeMap::new(),
            wanted: BTreeSet::new(),
            told: BTreeMap::new(),
            unreadable: BTreeSet::new(),
            walls: BTreeSet::new(),
            unchecked: false,
        }
    }

    /// The tick releases chunks: those it could send are saved with their light, the others
    /// without, and will be recomputed.
    fn drop_all(&mut self, gone: &[Pos]) {
        for &pos in gone {
            match self.told.get(&pos) {
                Some((true, light)) if !self.by_a_wall(pos) => {
                    let chunk = &self.world.chunks[&pos];
                    self.disk.insert(pos, saved(chunk, light.clone()));
                }
                _ => {
                    self.disk.remove(&pos);
                }
            }
        }
        for &pos in gone {
            self.want(pos, false);
        }
    }

    fn by_a_wall(&self, pos: Pos) -> bool {
        near(pos).any(|p| self.walls.contains(&p))
    }

    fn retry(&mut self, pos: Pos) {
        self.store.retry(at(pos));
        for (p, _) in self.store.take_requests() {
            self.requested.push((p.x, p.z));
        }
    }

    fn want(&mut self, pos: Pos, wanted: bool) {
        self.store.want(at(pos), wanted);
        if wanted {
            self.wanted.insert(pos);
        } else {
            self.wanted.remove(&pos);
            self.told.remove(&pos);
        }
        self.listen();
        for (p, asked) in self.store.take_requests() {
            let p = (p.x, p.z);
            self.requested.retain(|&other| other != p);
            if asked {
                self.requested.push(p);
            } else {
                self.walls.remove(&p);
            }
        }
    }

    /// A random answer from the disk, or a computation. `false` when there is nothing left.
    fn advance(&mut self, seed: &mut u64) -> bool {
        let calculate = self.requested.is_empty() || random(seed, 2) == 0;
        let worked = calculate && self.store.step();
        // Even without computation, `step` may have news.
        self.listen();
        if !worked {
            if self.requested.is_empty() {
                return false;
            }
            let pos = self
                .requested
                .swap_remove(random(seed, self.requested.len()));
            let chunk = self.world.chunks[&pos].clone();
            let arrival = if self.unreadable.contains(&pos) {
                self.walls.insert(pos);
                Arrival::Unreadable
            } else if let Some(light) = self.disk.get(&pos) {
                Arrival::Saved(chunk, light.clone())
            } else {
                Arrival::New(chunk)
            };
            if !matches!(arrival, Arrival::Unreadable) {
                self.walls.remove(&pos);
            }
            self.store.arrive(at(pos), arrival);
        }
        self.listen();
        true
    }

    /// Like the tick, after each call.
    fn listen(&mut self) {
        for update in self.store.take_updates() {
            let pos = (update.pos.x, update.pos.z);
            assert!(self.wanted.contains(&pos), "{pos:?} is not wanted");
            let light = self.store.light(update.pos).expect("announced").clone();
            // Sent to the player: correct from now on, except against a wall.
            if update.sendable && !self.by_a_wall(pos) && !self.unchecked {
                assert!(
                    levels(&light) == levels(&self.world.truth[&pos]),
                    "{pos:?} sent without the light of the world lit in one go"
                );
            }
            self.told.insert(pos, (update.sendable, light));
            if update.sendable {
                for p in near(pos).filter(|p| !self.walls.contains(p)) {
                    let known = self.told.contains_key(&p);
                    assert!(known, "{pos:?} sendable before {p:?}");
                }
            }
        }
    }

    fn finish(&mut self, seed: &mut u64) {
        while self.advance(seed) {}
    }

    /// All wanted chunks are announced, and the sendable ones have the right light.
    fn check(&self, what: &str) {
        for &pos in &self.wanted {
            if self.unreadable.contains(&pos) {
                continue;
            }
            let neighbours = |p: Pos| self.wanted.contains(&p) || self.unreadable.contains(&p);
            let sendable = near(pos).all(neighbours);
            let (told, light) = self.told.get(&pos).expect("announced");
            assert_eq!(*told, sendable, "{what}: {pos:?}");
            // An edge chunk does not yet have the light of what is not lit.
            if sendable {
                assert!(
                    levels(light) == levels(&self.world.truth[&pos]),
                    "{what}: {pos:?} differs from the world lit in one go"
                );
            }
        }
    }
}

/// Three times in a row: 1 to 5 chunks leave, with what must be released for that, and come back
/// read from disk.
fn leave_and_return(run: &mut Run, seed: &mut u64, rounds: usize, what: &str) {
    for round in 0..rounds {
        let mut gone = BTreeSet::new();
        for _ in 0..1 + random(seed, 5) {
            let width = run.world.side as usize + 2;
            let [x, z] = [0; 2].map(|_| random(seed, width) as i32 - 1);
            gone.extend(near((x, z)).filter(|p| run.wanted.contains(p)));
        }
        run.drop_all(&gone.iter().copied().collect::<Vec<_>>());
        for _ in 0..random(seed, 8) {
            run.advance(seed);
        }
        for &pos in &gone {
            run.want(pos, true);
        }
        run.finish(seed);
        run.check(&format!("{what}, return {round}"));
    }
}

fn want_all(run: &mut Run, seed: &mut u64, what: &str) {
    for pos in run.world.inner() {
        run.want(pos, true);
    }
    run.finish(seed);
    run.check(&format!("{what}, on arrival"));
}

fn departures_in(world: &World, seed: &mut u64, what: &str) {
    let mut run = Run::new(world);
    want_all(&mut run, seed, what);
    leave_and_return(&mut run, seed, 3, what);
}

/// Everything is wanted and lit, then chunks leave and come back.
fn departures(start: u64) {
    let mut seed = start.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let side = 4 + random(&mut seed, 3) as i32;
    let world = World::random(&mut seed, side);
    departures_in(&world, &mut seed, &format!("world {start}"));
}

/// The view moves and changes while everything arrives and is computed.
fn wandering_in(world: &World, seed: &mut u64, what: &str) {
    let side = world.side as usize;
    let mut run = Run::new(world);
    for _ in 0..30 {
        let [x, z] = [0; 2].map(|_| random(seed, side) as i32);
        let radius = random(seed, 3) as i32;
        let view = |p: Pos| (p.0 - x).abs() <= radius && (p.1 - z).abs() <= radius;
        let mut gone = Vec::new();
        for pos in world.inner() {
            let wanted = view(pos) || (run.wanted.contains(&pos) && random(seed, 4) > 0);
            if !wanted && run.wanted.contains(&pos) {
                gone.push(pos);
            } else if wanted && !run.wanted.contains(&pos) {
                run.want(pos, true);
            }
        }
        run.drop_all(&gone);
        run.store.set_centers(vec![at((x, z))]);
        for _ in 0..random(seed, 60) {
            run.advance(seed);
        }
    }
    run.finish(seed);
    run.check(&format!("{what}, at the end"));
}

fn wandering(start: u64) {
    let mut seed = start.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let world = World::random(&mut seed, 6);
    wandering_in(&world, &mut seed, &format!("world {start}"));
}

/// A partly saved world: arbitrary chunks are on disk with their light, the others are to be
/// computed. Then a round trip.
fn partly_saved_in(world: &World, seed: &mut u64, what: &str) {
    let mut run = Run::new(world);
    let share = 1 + random(seed, 9);
    for (&pos, chunk) in &world.chunks {
        if random(seed, 10) < share {
            run.disk
                .insert(pos, saved(chunk, world.truth[&pos].clone()));
        }
    }
    want_all(&mut run, seed, what);
    leave_and_return(&mut run, seed, 1, what);
}

/// Unreadable chunks, on a partly saved world, that become readable again.
fn walls_in(world: &World, seed: &mut u64, what: &str) {
    let mut run = Run::new(world);
    let width = world.side as usize + 2;
    let walls: Vec<Pos> = (0..1 + random(seed, 4))
        .map(|_| [0; 2].map(|_| random(seed, width) as i32 - 1))
        .map(|[x, z]| (x, z))
        .collect();
    run.unreadable.extend(&walls);
    let share = random(seed, 10);
    for (&pos, chunk) in &world.chunks {
        if random(seed, 10) < share && !near(pos).any(|p| walls.contains(&p)) {
            run.disk
                .insert(pos, saved(chunk, world.truth[&pos].clone()));
        }
    }
    for pos in world.inner() {
        run.want(pos, true);
    }
    // They come back in the middle of the work or at the end.
    for _ in 0..random(seed, 4 * width * width) {
        run.advance(seed);
    }
    run.unreadable.clear();
    for &pos in &walls {
        if random(seed, 2) == 0 {
            run.disk
                .insert(pos, saved(&world.chunks[&pos], world.truth[&pos].clone()));
        }
        run.retry(pos);
    }
    run.finish(seed);
    run.check(&format!("{what}, walls back"));
    leave_and_return(&mut run, seed, 1, what);
}

#[test]
fn chunks_which_left_and_returned_give_the_same_light() {
    // Random draws that found a missing rule.
    [1, 2, 3, 63, 161, 192].into_iter().for_each(departures);
    [1, 2, 3, 141, 498, 8000].into_iter().for_each(wandering);
}

/// Each scenario on 12,500 seeds, half on the worlds of `random`, half on those of `shaped`: 50,000
/// worlds. The only known deviations are those of seed 209450: three due to order, as in vanilla,
/// and the one with walls, ours (issue #408).
#[test]
#[ignore = "long: see the command at the top of the file"]
fn many_worlds_give_the_same_light() {
    type Scenario = fn(&World, &mut u64, &str);
    const SCENARIOS: [(&str, Scenario); 4] = [
        ("departures", departures_in),
        ("wandering", wandering_in),
        ("partly_saved", partly_saved_in),
        ("walls", walls_in),
    ];
    let failed = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(1, usize::from) * 2 / 3;
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let failed = &failed;
            scope.spawn(move || {
                for seed in (200_001..=212_500).skip(thread).step_by(threads) {
                    for (name, scenario) in SCENARIOS {
                        let run = || {
                            let mut state = (seed as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                            let world = if seed % 2 == 0 {
                                World::shaped(&mut state)
                            } else {
                                World::random(&mut state, 6)
                            };
                            scenario(&world, &mut state, name);
                        };
                        if std::panic::catch_unwind(run).is_err() {
                            failed.lock().expect("without panic").push((name, seed));
                        }
                    }
                }
            });
        }
    });
    let mut failed = failed.into_inner().expect("without panic");
    failed.sort_unstable();
    let known = ["departures", "partly_saved", "walls", "wandering"].map(|name| (name, 209_450));
    assert_eq!(failed, known, "{} differences", failed.len());
}

#[test]
fn a_saved_layer_of_zeros_holds_no_array() {
    let mut chunk = empty_chunks(1, 4).remove(&(0, 0)).expect("one chunk");
    // The section must be kept: otherwise its data waits, as an array.
    chunk.set_block(0, 0, 0, Block::STONE.default_state());
    let mut light = ChunkLight::absent(4);
    light.sky[1] = SectionLight::Data(Arc::new([0; 2048]));
    let mut store = LightStore::default();
    store.want(at((0, 0)), true);
    store.arrive(at((0, 0)), Arrival::Saved(chunk, light));
    let light = store.light(at((0, 0))).expect("arrived");
    assert_eq!(light.sky[1], SectionLight::Uniform(0));
}

#[test]
fn an_unreadable_chunk_is_a_wall_until_it_returns() {
    let mut seed = 7;
    let world = World::random(&mut seed, 5);
    let mut run = Run::new(&world);
    // One in the middle, one in the ring.
    run.unreadable.insert((2, 2));
    run.unreadable.insert((5, 2));
    for pos in world.inner() {
        run.want(pos, true);
    }
    run.finish(&mut seed);
    // The wall holds no one back: the nine chunks away from the edge are sendable.
    assert_eq!(run.told.len(), 24);
    assert_eq!(run.told.values().filter(|told| told.0).count(), 8);
    // New attempt on a connection: they are read.
    run.unreadable.clear();
    run.store.retry(at((2, 2)));
    run.store.retry(at((4, 2)));
    for (pos, _) in run.store.take_requests() {
        run.requested.push((pos.x, pos.z));
    }
    run.finish(&mut seed);
    run.check("after the retry");
    assert_eq!(run.told.len(), 25);
}

#[test]
fn nothing_is_sendable_before_its_neighbours_are_lit() {
    let mut seed = 3;
    let world = World::random(&mut seed, 5);
    let mut run = Run::new(&world);
    run.store.set_centers(vec![at((2, 2))]);
    for pos in world.inner() {
        run.store.want(at(pos), true);
        run.wanted.insert(pos);
    }
    // The 25 wanted chunks and their ring, the closest to the center first.
    let requests: Vec<Pos> = run
        .store
        .take_requests()
        .iter()
        .map(|r| (r.0.x, r.0.z))
        .collect();
    assert_eq!(requests.len(), 49);
    let distance = |p: &Pos| (p.0 - 2).abs().max((p.1 - 2).abs());
    assert!(requests.is_sorted_by_key(|p| (distance(p), *p)));
    // In this order, the middle is sendable before the edge has arrived.
    let mut first = None;
    for (arrived, &pos) in requests.iter().enumerate() {
        let chunk = world.chunks[&pos].clone();
        run.store.arrive(at(pos), Arrival::New(chunk));
        while run.store.step() {}
        let sendable = |u: blazerod_world::light::Update| u.sendable && u.pos == at((2, 2));
        if run.store.take_updates().into_iter().any(sendable) {
            first.get_or_insert(arrived + 1);
        }
    }
    // Its neighbors at 1 are lit when the 25 chunks at most 2 away are there.
    assert_eq!(first, Some(25));
}

/// A computed flat world gives the generator's constant light, which can be substituted for it.
#[test]
fn a_flat_world_gets_the_light_of_the_generator() {
    let default = FlatSettings::default_with(0);
    let mut roofed = FlatSettings::default_with(0);
    let layer = |block, height| Layer { block, height };
    roofed.layers = vec![
        layer(Block::BEDROCK, 1),
        layer(Block::WATER, 3),
        layer(Block::AIR, 20),
        layer(Block::GLASS, 1),
        layer(Block::OAK_LEAVES, 2),
    ];
    for settings in [default, roofed] {
        let generator = settings.generator(-64, 384, 1);
        let mut store = LightStore::default();
        store.want(at((0, 0)), true);
        for (pos, _) in store.take_requests() {
            store.arrive(pos, Arrival::New(generator.generate(pos)));
        }
        assert!(store.step() && !store.step());
        // The levels: a layer at 15 everywhere is an array for the engine.
        let light = store.light(at((0, 0))).expect("lit");
        assert!(levels(light) == levels(&generator.light(true)));
    }
}

/// An unreadable chunk that becomes readable again with its light pushes nothing to its neighbors:
/// those that were lit against the wall are lit again.
#[test]
fn a_wall_read_back_with_its_light_reaches_its_neighbours() {
    for start in 1..=8 {
        let mut seed = start;
        let world = World::random(&mut seed, 5);
        let mut run = Run::new(&world);
        run.unreadable.insert((2, 2));
        for pos in world.inner() {
            run.want(pos, true);
        }
        run.finish(&mut seed);
        run.unreadable.clear();
        run.disk.insert((2, 2), world.truth[&(2, 2)].clone());
        run.store.retry(at((2, 2)));
        for (pos, _) in run.store.take_requests() {
            run.requested.push((pos.x, pos.z));
        }
        run.finish(&mut seed);
        run.check(&format!("world {start}"));
    }
}

#[test]
fn requests_and_lighting_follow_the_centres_and_abandons_are_said() {
    let (west, east) = ((0, 0), (10, 0));
    let flat = FlatSettings::default_with(0).generator(-64, 384, 1);
    let mut store = LightStore::default();
    store.set_centers(vec![at(west)]);
    store.want(at(east), true);
    store.want(at(west), true);
    let requests = store.take_requests();
    assert_eq!(requests.len(), 18);
    assert!(requests[..9].iter().all(|(pos, _)| pos.x <= 1));
    for (pos, _) in requests {
        store.arrive(pos, Arrival::New(flat.generate(pos)));
    }
    // Both are ready: the one closest to the center, which has changed, first.
    store.set_centers(vec![at(east)]);
    assert!(store.step());
    let lit: Vec<ChunkPos> = store.take_updates().iter().map(|u| u.pos).collect();
    assert_eq!(lit, [at(east)]);
    assert!(store.step() && !store.step());

    // News not yet taken about a released chunk is forgotten.
    store.want(at(west), false);
    assert!(store.take_updates().is_empty());
    let dropped = store.take_requests();
    assert!(dropped.len() == 9 && dropped.iter().all(|&(_, wanted)| !wanted));

    // Released before the request goes out: nothing to say.
    store.want(at(west), true);
    store.want(at(west), false);
    assert!(store.take_requests().is_empty());

    // Released then taken back: abandoned then requested again, in that order.
    store.want(at(east), false);
    store.want(at(east), true);
    let requests = store.take_requests();
    assert_eq!(requests.len(), 18);
    for pair in requests.chunks(2) {
        assert!(pair[0].0 == pair[1].0 && !pair[0].1 && pair[1].1);
    }
}

/// How many arrays the light of `chunks` has, and how many different ones the memory holds.
fn arrays(store: &LightStore, chunks: &[ChunkPos]) -> (usize, usize) {
    let mut all = Vec::new();
    for &pos in chunks {
        let light = store.light(pos).expect("lit");
        for section in light.sky.iter().chain(&light.block) {
            if let SectionLight::Data(data) | SectionLight::Waiting(data) = section {
                all.push(Arc::as_ptr(data));
            }
        }
    }
    let held: BTreeSet<_> = all.iter().collect();
    (all.len(), held.len())
}

/// The chunks of a flat world hold the same few arrays, lit here or read back.
#[test]
fn a_flat_world_holds_each_array_once() {
    let flat = FlatSettings::default_with(0).generator(0, 384, 1);
    let inner: Vec<ChunkPos> = (0..9).map(|i| at((i % 3, i / 3))).collect();
    let mut lit = LightStore::default();
    let mut back = LightStore::default();
    for &pos in &inner {
        lit.want(pos, true);
        back.want(pos, true);
    }
    for (pos, _) in lit.take_requests() {
        lit.arrive(pos, Arrival::New(flat.generate(pos)));
    }
    while lit.step() {}
    // Two in each chunk: the light at the ground, and the full light above it.
    assert_eq!(arrays(&lit, &inner), (18, 2));
    // A change copies the arrays it writes into: back to equal, they are shared again.
    for block in [Block::STONE, Block::AIR] {
        lit.change(&[([20, 4, 20], block.default_state())]);
    }
    assert_eq!(arrays(&lit, &inner), (18, 2));

    for (pos, _) in back.take_requests() {
        let chunk = flat.generate(pos);
        // Each has arrays of its own when it arrives.
        let light = saved(&chunk, lit.light(inner[4]).expect("lit").clone());
        back.arrive(pos, Arrival::Saved(chunk, light));
    }
    assert!(!back.step());
    assert_eq!(arrays(&back, &inner), (18, 2));
}

/// Read back, a chunk has its light, but waits for its neighbors like the others, and is only
/// reported once.
#[test]
fn a_saved_chunk_waits_for_its_neighbours() {
    let flat = FlatSettings::default_with(0).generator(-64, 384, 1);
    let mut store = LightStore::default();
    store.want(at((0, 0)), true);
    let requests: Vec<ChunkPos> = store.take_requests().into_iter().map(|r| r.0).collect();
    let center = at((0, 0));
    store.arrive(
        center,
        Arrival::Saved(flat.generate(center), flat.light(true)),
    );
    assert!(!store.step() && store.take_updates().is_empty());
    for &pos in requests.iter().filter(|&&pos| pos != center) {
        store.arrive(pos, Arrival::New(flat.generate(pos)));
    }
    assert!(!store.step());
    let updates = store.take_updates();
    assert!(updates.len() == 1 && updates[0].pos == center);
}

#[test]
fn news_of_a_dropped_chunk_and_a_second_answer_are_ignored() {
    let flat = FlatSettings::default_with(0).generator(-64, 384, 1);
    let center = at((0, 0));
    let mut store = LightStore::default();
    store.want(center, true);
    for (pos, _) in store.take_requests() {
        store.arrive(pos, Arrival::New(flat.generate(pos)));
    }
    // Already there: another answer does not replace it.
    store.arrive(center, Arrival::Unreadable);
    assert!(store.light(center).is_some());
    // Released before the tick takes the news of its lighting.
    assert!(store.step());
    store.want(center, false);
    assert!(store.take_updates().is_empty());
}

/// Replays events on a world of a few blocks, `(x0, x1, y, z)` boxes: `w` wanted, `a` arrived, `s`
/// one computation, `d` released together. Then everything finishes arriving.
fn replay(side: i32, block: Block, rows: &[(i32, i32, i32, i32)], events: &str) {
    let mut chunks = empty_chunks(side, 4);
    for &(x0, x1, y, z) in rows {
        for x in x0..=x1 {
            let chunk = chunks.get_mut(&(x >> 4, z >> 4)).expect("in the world");
            chunk.set_block(x, y, z, block.default_state());
        }
    }
    let world = World::new(side, chunks);
    let mut run = Run::new(&world);
    for event in events.split(' ') {
        let (kind, rest) = event.split_at(1);
        let at_of = |text: &str| -> Pos {
            let (x, z) = text.split_once(',').expect("a position");
            (x.parse().expect("x"), z.parse().expect("z"))
        };
        match kind {
            "w" => run.want(at_of(rest), true),
            "d" => run.drop_all(&rest.split(';').map(at_of).collect::<Vec<_>>()),
            "s" => {
                run.store.step();
                run.listen();
            }
            _ => {
                let pos = at_of(rest);
                run.requested.retain(|&other| other != pos);
                let chunk = world.chunks[&pos].clone();
                let arrival = match run.disk.get(&pos) {
                    Some(light) => Arrival::Saved(chunk, light.clone()),
                    None => Arrival::New(chunk),
                };
                run.store.arrive(at(pos), arrival);
                run.listen();
            }
        }
    }
    run.finish(&mut 1);
    run.check("replayed");
}

/// From seeds 3336, 12515 and 12247, reduced. A chunk leaves, sections of its neighbors with it;
/// when it comes back, they are recreated by copying the one above, brighter than what really
/// reaches them: a chunk not yet lit must keep none of that.
#[test]
fn a_section_copied_from_above_does_not_stay() {
    replay(
        3,
        Block::STONE,
        &[
            (32, 32, 12, 22),
            (31, 31, 38, 21),
            (30, 31, 38, 22),
            (31, 31, 38, 23),
        ],
        "w0,0 w0,1 w0,2 w2,1 a2,1 a3,2 a1,1 a3,0 a1,0 a2,2 a1,2 a2,0 a3,1 s d2,1 \
         w1,0 w1,1 w1,2 w2,0 w2,1 w2,2",
    );
    replay(
        6,
        Block::STONE,
        &[
            (74, 74, 0, 46),
            (73, 75, 47, 47),
            (72, 76, 47, 48),
            (73, 75, 47, 49),
            (74, 74, 47, 50),
        ],
        "w5,3 a5,2 a4,2 a5,3 a4,3 w2,2 a3,3 a3,1 a3,2 w4,2 d5,3 a4,1 a5,1 s w4,4 d4,2 w3,2 \
         w3,3 w3,4 w4,2 w4,3 w5,2 w5,3 w5,4",
    );
    replay(
        6,
        Block::OAK_LEAVES,
        &[
            (13, 13, 0, 62),
            (12, 13, 0, 63),
            (11, 14, 0, 64),
            (12, 13, 0, 65),
            (13, 13, 0, 66),
            (16, 16, 19, 59),
            (15, 17, 19, 60),
            (14, 18, 19, 61),
            (14, 19, 19, 62),
            (14, 20, 19, 63),
            (15, 21, 19, 64),
            (14, 20, 19, 65),
            (14, 19, 19, 66),
            (14, 18, 19, 67),
            (15, 17, 19, 68),
            (16, 16, 19, 69),
        ],
        "w1,5 a0,4 a1,4 w2,1 a1,2 w1,3 a0,2 a0,3 a1,3 w0,3 a-1,3 a-1,4 a-1,2 s d0,3;1,5 w2,4 \
         d1,3 w0,3 w0,4 w0,5 w1,3 w1,4 w1,5 w2,3 w2,5",
    );
}

/// The lighting order alone can leave excess light, in vanilla too: the section that the arrival of
/// (2,1) copies into a neighbor. Vanilla's levels, 13 instead of 12 on 16 cells in three sections
/// of (3,2), are those its light classes give in the same order. Faithful, not exact.
#[test]
fn the_order_of_lighting_can_leave_what_vanilla_leaves() {
    let mut chunks = empty_chunks(5, 10);
    let stone = [(76, 48, 63), (20, 97, 17)];
    let leaves = [
        (48, 125, 31),
        (49, 125, 31),
        (48, 125, 32),
        (48, 125, 33),
        (48, 125, 34),
        (49, 125, 32),
        (49, 120, 33),
        (50, 125, 32),
    ];
    let stone = stone.map(|p| (p, Block::STONE));
    let leaves = leaves.map(|p| (p, Block::OAK_LEAVES));
    for ((x, y, z), block) in stone.into_iter().chain(leaves) {
        let chunk = chunks.get_mut(&(x >> 4, z >> 4)).expect("in the world");
        chunk.set_block(x, y, z, block.default_state());
    }
    let world = World::new(5, chunks);
    let mut store = LightStore::default();
    for pos in near((3, 2)) {
        store.want(at(pos), true);
    }
    let mut requests: Vec<Pos> = store
        .take_requests()
        .iter()
        .map(|r| (r.0.x, r.0.z))
        .collect();
    requests.sort_by_key(|&pos| (pos == (2, 1), pos));
    for pos in requests {
        store.arrive(at(pos), Arrival::New(world.chunks[&pos].clone()));
    }
    while store.step() {}
    assert!(
        store
            .take_updates()
            .iter()
            .any(|u| u.pos == at((3, 2)) && u.sendable)
    );
    let got = levels(store.light(at((3, 2))).expect("lit"));
    let want = levels(&world.truth[&(3, 2)]);
    let mut over = Vec::new();
    for (layer, (got, want)) in got.iter().zip(&want).enumerate() {
        let cell = |d: &Option<Vec<u8>>, c: usize| d.as_ref().map(|d| d[c / 2] >> (c % 2 * 4) & 15);
        let cells: Vec<_> = (0..4096)
            .filter(|&c| cell(got, c) != cell(want, c))
            .collect();
        if !cells.is_empty() {
            assert!(
                cells
                    .iter()
                    .all(|&c| (cell(got, c), cell(want, c)) == (Some(13), Some(12)))
            );
            over.push((layer, cells.len()));
        }
    }
    // Sky layers 2 to 4, after the twelve block layers.
    assert_eq!(over, [(15, 16), (16, 16), (17, 16)]);
}

/// What the engine leaves when told of `writes` with the whole world in one window: proven against
/// vanilla, but for where the window stops.
fn told_at_once(
    chunks: &BTreeMap<Pos, Chunk>,
    sources: &mut BTreeMap<Pos, SkySources>,
    before: &BTreeMap<Pos, ChunkLight>,
    writes: &[([i32; 3], BlockState)],
) -> BTreeMap<Pos, ChunkLight> {
    let mut after = chunks.clone();
    let mut blocks = Vec::new();
    let mut sections = Vec::new();
    for &([x, y, z], state) in writes {
        let Some(chunk) = after.get_mut(&(x >> 4, z >> 4)) else {
            continue;
        };
        let empty = |c: &Chunk| c.sections()[(y >> 4) as usize].counts().non_empty == 0;
        let was = empty(chunk);
        let Some(old) = chunk.set_block(x, y, z, state) else {
            continue;
        };
        if was != empty(chunk) {
            sections.push([x >> 4, y >> 4, z >> 4]);
        }
        if has_different_light_properties(old, state) {
            // Corrected block after block, which is not the same as computed anew.
            let column = sources.get_mut(&(x >> 4, z >> 4)).unwrap();
            column.update(chunk, x & 15, y, z & 15);
            blocks.push([x, y, z]);
        }
    }
    let mut lights = before.clone();
    let loaded = |pos: ChunkPos| after.contains_key(&(pos.x, pos.z));
    let mut engine = LightEngine::default();
    let columns = after.values().zip(lights.values_mut());
    engine.update(&mut LightArea::new(columns, loaded), &blocks, &sections);
    let columns = after
        .values()
        .zip(lights.values_mut())
        .zip(sources.values());
    let columns = columns.map(|((c, l), s)| (c, l, s));
    engine.update(&mut LightArea::sky(columns, loaded), &blocks, &sections);
    lights
}

/// Block changes, mostly at chunk borders, leave the light the engine gives with the whole world
/// in one window, and each section whose levels changed is named.
#[test]
fn block_changes_give_the_light_of_the_new_world() {
    let blocks = [
        Block::AIR,
        Block::STONE,
        Block::GLASS,
        Block::TORCH,
        Block::GLOWSTONE,
    ];
    for start in 1..=20 {
        let mut seed = start;
        let mut world = World::random(&mut seed, 3);
        let mut store = LightStore::default();
        // The whole drawn world, walls around it as for `all_at_once`.
        for &pos in world.chunks.keys() {
            store.want(at(pos), true);
        }
        for (pos, _) in store.take_requests() {
            let chunk = world.chunks.get(&(pos.x, pos.z));
            let arrival = chunk.map_or(Arrival::Unreadable, |c| Arrival::New(c.clone()));
            store.arrive(pos, arrival);
        }
        while store.step() {}
        let sky = |(&pos, chunk): (&Pos, &Chunk)| (pos, SkySources::new(chunk));
        let mut sources: BTreeMap<Pos, SkySources> = world.chunks.iter().map(sky).collect();
        for round in 0..6 {
            let mut writes = Vec::new();
            for _ in 0..1 + random(&mut seed, 30) {
                let block = blocks[random(&mut seed, blocks.len())].default_state();
                // Against a border of the wanted chunks.
                let across = |seed: &mut u64| 16 * random(seed, 4) as i32 - random(seed, 2) as i32;
                let x = across(&mut seed);
                let z = random(&mut seed, 48) as i32;
                let [x, z] = if random(&mut seed, 2) == 0 {
                    [x, z]
                } else {
                    [z, x]
                };
                let y = random(&mut seed, 64) as i32;
                writes.push(([x, y, z], block));
            }
            let held = |&pos: &Pos| (pos, store.light(at(pos)).unwrap().clone());
            let before: BTreeMap<Pos, ChunkLight> = world.chunks.keys().map(held).collect();
            let truth = told_at_once(&world.chunks, &mut sources, &before, &writes);
            for &([x, y, z], block) in &writes {
                if let Some(chunk) = world.chunks.get_mut(&(x >> 4, z >> 4)) {
                    chunk.set_block(x, y, z, block);
                }
            }
            let changed = store.change(&writes);
            for (&pos, before) in &before {
                let before = levels(before);
                let after = levels(store.light(at(pos)).unwrap());
                assert_eq!(after, levels(&truth[&pos]), "{start} {round} {pos:?}");
                let masks = changed.get(&at(pos)).copied().unwrap_or_default();
                for (i, (old, new)) in before.iter().zip(&after).enumerate() {
                    // The block layers come first; a section removed is not named.
                    let count = after.len() / 2;
                    let mask = if i < count { masks.block } else { masks.sky };
                    let i = i % count;
                    let named = mask[i / 8] & 1 << (i % 8) != 0;
                    assert!(
                        old == new || new.is_none() || named,
                        "{start} {round} {pos:?} {i}"
                    );
                }
            }
        }
    }
}

/// Up to three chunks by three, each section of stone or of air, with shafts of air and sources,
/// the ring included: dark air under and between stone, below lit air.
fn stacked(seed: &mut u64) -> World {
    let side = 2 + random(seed, 2) as i32;
    let sections = 4 + random(seed, 5);
    let mut chunks = empty_chunks(side, sections);
    for chunk in chunks.values_mut() {
        let (x0, z0) = (chunk.pos().x * 16, chunk.pos().z * 16);
        for i in 0..sections as i32 {
            if random(seed, 2) == 0 {
                continue;
            }
            for y in i * 16..i * 16 + 16 {
                for x in x0..x0 + 16 {
                    (z0..z0 + 16).for_each(|z| {
                        chunk.set_block(x, y, z, Block::STONE.default_state());
                    });
                }
            }
        }
        for _ in 0..random(seed, 4) {
            let [x, z] = [x0, z0].map(|from| from + random(seed, 16) as i32);
            let y = random(seed, sections * 16) as i32;
            let block = [Block::AIR, Block::TORCH, Block::GLOWSTONE][random(seed, 3)];
            for y in y..(y + 1 + random(seed, 24) as i32).min(sections as i32 * 16) {
                chunk.set_block(x, y, z, block.default_state());
            }
        }
    }
    World::new(side, chunks)
}

/// A store which wants the inner chunks, then reads them in an order drawn from `seed`.
fn read_back<'a>(world: &'a World, disk: BTreeMap<Pos, ChunkLight>, mut seed: u64) -> Run<'a> {
    let mut run = Run::new(world);
    // These worlds do not have the light of the world lit all at once on a plain first load.
    run.unchecked = true;
    run.disk = disk;
    for pos in world.inner() {
        run.want(pos, true);
    }
    run.finish(&mut seed);
    run
}

/// The light as a file with every layer gives it back.
fn with_every_layer(mut light: ChunkLight) -> ChunkLight {
    for layer in light.block.iter_mut().chain(&mut light.sky) {
        let (SectionLight::Data(data) | SectionLight::Waiting(data)) = layer else {
            continue;
        };
        let level = data[0] & 15;
        *layer = if data.iter().all(|&byte| byte == level * 0x11) {
            SectionLight::Uniform(level)
        } else {
            SectionLight::Data(data.clone())
        };
    }
    light
}

/// What is sent: a layer which is not there and one of zeros look the same.
fn sent(light: &ChunkLight) -> Vec<Vec<u8>> {
    let layers = levels(light).into_iter();
    layers
        .map(|layer| layer.filter(|l| l.iter().any(|&byte| byte != 0)))
        .map(Option::unwrap_or_default)
        .collect()
}

/// A layer the file leaves out must be created again with the levels it had: a sky one can be
/// created before the layer above it, and would take those of a lit one higher up.
#[test]
fn light_saved_and_read_back_is_that_of_every_layer_read_back() {
    // 114 is the first of these draws where a sky layer left out came back lit.
    for start in 100..=150u64 {
        let mut seed = start.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let world = stacked(&mut seed);
        let first = read_back(&world, BTreeMap::new(), seed);
        let (mut old, mut new) = (BTreeMap::new(), BTreeMap::new());
        for pos in world.inner() {
            if let Some((true, _)) = first.told.get(&pos) {
                let light = first.store.light(at(pos)).expect("told").clone();
                old.insert(pos, with_every_layer(light.clone()));
                new.insert(pos, saved(&world.chunks[&pos], light));
            }
        }
        let (every, ours) = (read_back(&world, old, seed), read_back(&world, new, seed));
        for pos in world.inner() {
            let light = |run: &Run| sent(run.store.light(at(pos)).expect("arrived"));
            assert!(light(&ours) == light(&every), "start {start}, {pos:?}");
        }
    }
}

/// A dimension without a sky has block light alone: a light lights its neighbors, and no
/// section gets sky light, as the chunk arrives or as a block changes.
#[test]
fn a_store_without_a_sky_computes_block_light_alone() {
    for sky in [false, true] {
        let mut store = if sky {
            LightStore::default()
        } else {
            LightStore::without_sky()
        };
        let mut chunks = empty_chunks(1, 2);
        let middle = chunks.get_mut(&(0, 0)).unwrap();
        middle.set_block(8, 8, 8, Block::GLOWSTONE.default_state());
        store.want(at((0, 0)), true);
        for (pos, _) in store.take_requests() {
            let chunk = chunks[&(pos.x, pos.z)].clone();
            store.arrive(pos, Arrival::New(chunk));
        }
        while store.step() {}
        let layers = |store: &LightStore| {
            let light = store.light(at((0, 0))).unwrap();
            let some = |layer: &[SectionLight]| {
                let stored = layer.iter();
                stored
                    .filter(|s| !matches!(s, SectionLight::Absent))
                    .count()
            };
            (some(&light.sky) > 0, some(&light.block) > 0)
        };
        assert_eq!(layers(&store), (sky, true));
        let changed = store.change(&[([1, 20, 1], Block::STONE.default_state())]);
        let touched = changed.values().any(|c| c.sky.iter().any(|&s| s != 0));
        assert_eq!(touched, sky);
        assert_eq!(layers(&store), (sky, true));
        store.want(at((0, 0)), false);
    }
}
