//! The light engine, block and sky, against vanilla's light classes.
//!
//! The vectors come from a Java program of ours that runs `LevelLightEngine` on random worlds,
//! without a server. `BLAZEROD_LIGHT_CASES` designates another file. One line per item:
//!
//! - `W seed min_y sections`: a new world;
//! - `S x y z state` and `F x0 y0 z0 x1 y1 z1 state`: a block or a box written, as by
//!   `LevelChunk.setBlockState` (only loaded chunks, once the world is loaded);
//! - `L x,z...`: chunks loaded at creation; `A x z` and `D x z`: arrival and departure; `E`: end of
//!   a batch of changes;
//! - `I x,z...` and `P x,z...`: the two steps of an arrival, separately (`initializeLight` then
//!   `lightChunk`); `L` and `A` do both in a row;
//! - `R x z`: a chunk is saved, unloaded and read back with its light;
//! - `H x z layer...` (blocks) and `K x z layer...` (sky): expected for a loaded chunk after each
//!   operation (`-` absent, `u` and level without an array, otherwise FNV-1a of the array); `T
//!   x,i,z...` and `U x,i,z...`: sections to send after a batch.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use blazerod_data::BlockState;
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::light::{
    ChunkLight, LightArea, LightEngine, SectionLight, SkySources, has_different_light_properties,
};
use blazerod_world::section::Section;

type Changed = BTreeSet<(i32, usize, i32)>;

#[derive(Clone, Copy)]
enum Step {
    Initialize,
    Light,
    Load,
}

#[derive(Default)]
struct World {
    seed: String,
    min_y: i32,
    sections: usize,
    chunks: HashMap<(i32, i32), (Chunk, ChunkLight, SkySources)>,
    loaded: BTreeSet<(i32, i32)>,
    /// Arrived, not yet lit.
    unlit: BTreeSet<(i32, i32)>,
    /// Those whose light is to be pulled.
    pulled: BTreeSet<(i32, i32)>,
    engine: LightEngine,
    started: bool,
    blocks: Vec<[i32; 3]>,
    emptiness: Vec<[i32; 3]>,
    /// Sections to send from the last batch: blocks then sky.
    changed: [Changed; 2],
    line: usize,
    /// A section was filled or emptied then put back as before in the last batch.
    flickered: bool,
}

impl World {
    fn chunk(&mut self, x: i32, z: i32) -> &mut (Chunk, ChunkLight, SkySources) {
        let (min_y, count) = (self.min_y, self.sections);
        self.chunks.entry((x, z)).or_insert_with(|| {
            let empty = Arc::new(Section::new(0, 1));
            let chunk = Chunk::new(ChunkPos { x, z }, min_y, vec![empty; count]);
            let sources = SkySources::new(&chunk);
            (chunk, ChunkLight::absent(count), sources)
        })
    }

    /// The minimal window promised by [`LightArea`]: the loaded chunks at most 2 away, for blocks
    /// (`sky` false) or sky.
    fn run<T>(
        &mut self,
        sky: bool,
        centers: &[(i32, i32)],
        run: impl FnOnce(&mut LightEngine, &mut LightArea) -> T,
    ) -> T {
        let (loaded, unlit, pulled) = (&self.loaded, &self.unlit, &self.pulled);
        let near = |&(x, z): &(i32, i32)| {
            let close = |&(cx, cz): &(i32, i32)| (x - cx).abs() <= 2 && (z - cz).abs() <= 2;
            loaded.contains(&(x, z)) && centers.iter().any(close)
        };
        let chunks = self.chunks.iter_mut().filter(|(pos, _)| near(pos));
        let is_loaded = |pos: ChunkPos| loaded.contains(&(pos.x, pos.z));
        let area = if sky {
            let chunks = chunks.map(|(_, (chunk, light, sources))| (&*chunk, light, &*sources));
            LightArea::sky(chunks, is_loaded)
        } else {
            let chunks = chunks.map(|(_, (chunk, light, _))| (&*chunk, light));
            LightArea::new(chunks, is_loaded)
        };
        let area = area.lit(|pos| !unlit.contains(&(pos.x, pos.z)));
        let mut area = area.pull_from(|pos| pulled.contains(&(pos.x, pos.z)));
        run(&mut self.engine, &mut area)
    }

    /// Writes a block and keeps what `LevelChunk` reports to light.
    fn set(&mut self, [x, y, z]: [i32; 3], state: BlockState) {
        let (cx, cz) = (x >> 4, z >> 4);
        if self.started && !self.loaded.contains(&(cx, cz)) {
            return;
        }
        let started = self.started;
        let (chunk, _, sources) = self.chunk(cx, cz);
        let section = ((y - chunk.min_y()) >> 4) as usize;
        let filled = |c: &Chunk| c.sections()[section].counts().non_empty != 0;
        let was = filled(chunk);
        let Some(old) = chunk.set_block(x, y, z, state) else {
            return;
        };
        let toggled = was != filled(chunk);
        let lit = has_different_light_properties(old, state);
        if lit && started {
            sources.update(chunk, x, y, z);
        }
        if toggled {
            self.emptiness.push([cx, y >> 4, cz]);
        }
        if lit {
            self.blocks.push([x, y, z]);
        }
    }

    /// Chunks become loaded: without light, or with the light they already have.
    fn arrive(&mut self, chunks: &[(i32, i32)]) {
        for &(x, z) in chunks {
            let (chunk, _, sources) = self.chunk(x, z);
            *sources = SkySources::new(chunk);
            self.loaded.insert((x, z));
        }
    }

    /// One light step of `chunks`, in both layers.
    fn step(&mut self, chunks: &[(i32, i32)], step: Step) {
        let positions: Vec<ChunkPos> = chunks.iter().map(|&(x, z)| ChunkPos { x, z }).collect();
        for sky in [false, true] {
            self.run(sky, chunks, |engine, area| {
                match step {
                    Step::Initialize => engine.initialize(area, &positions),
                    Step::Light => engine.light(area, &positions),
                    Step::Load => engine.load(area, &positions),
                };
            });
        }
        for &pos in chunks {
            match step {
                Step::Initialize => self.unlit.insert(pos),
                Step::Light | Step::Load => self.unlit.remove(&pos),
            };
        }
    }

    fn unload(&mut self, x: i32, z: i32) {
        self.loaded.remove(&(x, z));
        self.unlit.remove(&(x, z));
        for sky in [false, true] {
            self.run(sky, &[(x, z)], |engine, area| {
                engine.remove(area, &[ChunkPos { x, z }]);
            });
        }
    }

    /// Like vanilla's saving: a uniform layer at 0 is not written, the others are written as
    /// arrays.
    fn reload(&mut self, x: i32, z: i32) {
        let saved = |section: &mut SectionLight| match section {
            SectionLight::Uniform(0) => *section = SectionLight::Absent,
            SectionLight::Uniform(level) => {
                *section = SectionLight::Data(Arc::new([*level * 0x11; 2048]));
            }
            _ => {}
        };
        let light = &mut self.chunk(x, z).1;
        light.block.iter_mut().for_each(saved);
        light.sky.iter_mut().for_each(saved);
        let saved = light.clone();
        self.unload(x, z);
        self.chunk(x, z).1 = saved;
        self.arrive(&[(x, z)]);
        self.step(&[(x, z)], Step::Load);
    }

    fn update(&mut self) {
        let blocks = std::mem::take(&mut self.blocks);
        let emptiness = std::mem::take(&mut self.emptiness);
        let centers: Vec<(i32, i32)> = blocks
            .iter()
            .map(|b| (b[0] >> 4, b[2] >> 4))
            .chain(emptiness.iter().map(|s| (s[0], s[2])))
            .collect();
        let mut toggles = emptiness.clone();
        toggles.sort_unstable();
        self.flickered = toggles.windows(2).any(|pair| pair[0] == pair[1]);
        let before: Vec<((i32, i32), ChunkLight)> = self
            .loaded
            .iter()
            .map(|pos| (*pos, self.chunks[pos].1.clone()))
            .collect();
        for sky in [false, true] {
            let changed = self.run(sky, &centers, |engine, area| {
                let changed = engine.update(area, &blocks, &emptiness);
                changed.iter().map(|&(p, i)| (p.x, i, p.z)).collect()
            });
            self.changed[usize::from(sky)] = changed;
        }
        for ((x, z), before) in before {
            let after = &self.chunks[&(x, z)].1;
            let close = |&(cx, cz): &(i32, i32)| (x - cx).abs() <= 1 && (z - cz).abs() <= 1;
            let layers = [(&before.block, &after.block), (&before.sky, &after.sky)];
            for (changed, (before, after)) in self.changed.iter().zip(layers) {
                for (i, (old, new)) in before.iter().zip(after).enumerate() {
                    if old == new {
                        continue;
                    }
                    let at = (&self.seed, self.line, x, i, z);
                    assert!(
                        centers.iter().any(close),
                        "written more than one chunk away: {at:?}"
                    );
                    // As in vanilla, a removed section is not reported.
                    let listed = changed.contains(&(x, i, z));
                    assert!(listed || *new == SectionLight::Absent, "forgotten: {at:?}");
                }
            }
        }
    }

    fn line(&mut self, line: &str) {
        self.line += 1;
        let mut words = line.split(' ');
        let kind = words.next().unwrap();
        let mut number = || -> i32 { words.next().unwrap().parse().unwrap() };
        match kind {
            "W" => {
                let seed = number().to_string();
                *self = World {
                    seed,
                    min_y: number(),
                    sections: number() as usize,
                    line: self.line,
                    ..World::default()
                };
            }
            "S" => {
                let pos = [number(), number(), number()];
                self.set(pos, BlockState::from_id(number() as u16).unwrap());
            }
            "F" => {
                let [x0, y0, z0, x1, y1, z1] = std::array::from_fn(|_| number());
                let state = BlockState::from_id(number() as u16).unwrap();
                for x in x0..=x1 {
                    for y in y0..=y1 {
                        for z in z0..=z1 {
                            self.set([x, y, z], state);
                        }
                    }
                }
            }
            "L" | "I" | "P" => {
                // The changes from before the first load are already in the blocks.
                if !self.started {
                    self.started = true;
                    self.blocks.clear();
                    self.emptiness.clear();
                }
                let chunks: Vec<(i32, i32)> = words
                    .map(|pair| {
                        let (x, z) = pair.split_once(',').unwrap();
                        (x.parse().unwrap(), z.parse().unwrap())
                    })
                    .collect();
                if kind != "P" {
                    self.arrive(&chunks);
                    self.step(&chunks, Step::Initialize);
                }
                if kind != "I" {
                    self.step(&chunks, Step::Light);
                }
            }
            "A" => {
                let (x, z) = (number(), number());
                // The neighbors were lit without it: their light is to be pulled.
                self.pulled = self.loaded.iter().copied().collect();
                self.arrive(&[(x, z)]);
                self.step(&[(x, z)], Step::Initialize);
                self.step(&[(x, z)], Step::Light);
                self.pulled.clear();
            }
            "D" => {
                let (x, z) = (number(), number());
                self.unload(x, z);
            }
            "R" => {
                let (x, z) = (number(), number());
                self.reload(x, z);
            }
            "E" => self.update(),
            "H" | "K" => {
                let (x, z) = (number(), number());
                let light = &self.chunks[&(x, z)].1;
                let layer = if kind == "H" {
                    &light.block
                } else {
                    &light.sky
                };
                let ours: Vec<String> = layer.iter().map(digest).collect();
                let expected: Vec<&str> = words.collect();
                let at = (&self.seed, self.line, kind);
                assert_eq!(ours, expected, "seed, line, layer: {at:?}");
            }
            "T" => self.check_changed(0, words),
            "U" => self.check_changed(1, words),
            _ => panic!("unknown line: {line}"),
        }
    }

    /// Vanilla also creates sections in unloaded columns, which mark their neighbors: equality is
    /// only required far from them. It also reports the neighbors of a section that existed only
    /// for an instant within the batch, which the engine does not see.
    fn check_changed<'a>(&self, layer: usize, words: impl Iterator<Item = &'a str>) {
        let changed = &self.changed[layer];
        let expected: BTreeSet<(i32, usize, i32)> = words
            .map(|word| {
                let mut parts = word.split(',').map(|p| p.parse::<i32>().unwrap());
                let mut next = || parts.next().unwrap();
                (next(), next() as usize, next())
            })
            .collect();
        let extra: Vec<_> = changed.difference(&expected).collect();
        let surrounded = |&&(x, _, z): &&(i32, usize, i32)| {
            (x - 1..=x + 1).all(|x| (z - 1..=z + 1).all(|z| self.loaded.contains(&(x, z))))
        };
        let missing: Vec<_> = expected
            .difference(changed)
            .filter(|at| !self.flickered && surrounded(at))
            .collect();
        assert!(
            extra.is_empty() && missing.is_empty(),
            "seed {} line {}: extra {extra:?}, missing {missing:?}",
            self.seed,
            self.line
        );
    }
}

fn digest(section: &SectionLight) -> String {
    match section {
        SectionLight::Absent => "-".to_owned(),
        SectionLight::Uniform(level) => format!("u{level}"),
        SectionLight::Data(data) | SectionLight::Waiting(data) => {
            let hash = data.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
            });
            format!("{hash:x}")
        }
    }
}

#[test]
fn light_matches_vanilla() {
    use std::io::BufRead;

    // The worlds of `light_vectors.txt` are for blocks, those of `sky_vectors.txt` for sky, those
    // of `step_vectors.txt` for the two arrival steps interleaved with changes: chosen for the
    // rules they discriminate.
    let paths = std::env::var("BLAZEROD_LIGHT_CASES").map_or_else(
        |_| {
            let data = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");
            vec![
                format!("{data}light_vectors.txt"),
                format!("{data}sky_vectors.txt"),
                format!("{data}step_vectors.txt"),
            ]
        },
        |path| vec![path],
    );
    for path in paths {
        let file = std::io::BufReader::new(std::fs::File::open(path).unwrap());
        let mut world = World::default();
        for line in file.lines() {
            world.line(&line.unwrap());
        }
        assert!(world.line > 0);
    }
}
