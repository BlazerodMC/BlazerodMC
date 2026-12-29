//! The features of one chunk, and the place of the structures among them
//! (`ChunkGenerator.applyBiomeDecoration`).

use std::{collections::BTreeSet, fmt};

use super::Features;
use crate::{
    random::{Random, WorldgenRandom, XoroshiroRandom},
    region::Region,
};

/// `GenerationStep.Decoration` has this many steps, whether or not a biome has features
/// in each.
const STEPS: usize = 11;

/// The most all the features run in one chunk may cost, every draw taken at its largest
/// ([`Features`] bounds each of them when loading them). A chunk may run those of nine
/// chunks' biomes, which only a bound on the chunk itself covers.
const MAX_CHUNK_WORK: u64 = 1 << 33;

/// A chunk whose features were not all run: they could have held a worker too long.
#[derive(Debug)]
pub struct TooMuchWork {
    /// The chunk, in chunk coordinates.
    pub chunk: [i32; 2],
    /// The first placed feature left out, empty for one written in a biome.
    pub from: String,
    /// The step it is in; neither it nor the later features were run.
    pub step: usize,
}

impl fmt::Display for TooMuchWork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [x, z] = self.chunk;
        write!(
            f,
            "chunk {x} {z}: the features of its biomes may look at more than {MAX_CHUNK_WORK} \
             blocks; those from {:?} of step {} on were not run",
            self.from, self.step
        )
    }
}

impl std::error::Error for TooMuchWork {}

impl Features {
    /// Runs the features of the middle chunk of `region`, in a world of this seed: those
    /// of the biomes listed by the nine chunks, step by step in the order of their global
    /// indices. Every chunk of the region must have its terrain.
    ///
    /// The result depends on what the region holds, and so on which of the neighbours
    /// were decorated before.
    pub fn decorate(&self, region: &mut Region<'_>, seed: i64) -> Result<(), TooMuchWork> {
        self.decorate_around(region, seed, |_, _, _, _| {})
    }

    /// The same, with `structures` run at the start of each step, before its features.
    /// It is given the step, the region, and the generator of the chunk with the seed
    /// of its decoration.
    pub fn decorate_around(
        &self,
        region: &mut Region<'_>,
        seed: i64,
        mut structures: impl FnMut(usize, &mut Region<'_>, &mut WorldgenRandom, i64),
    ) -> Result<(), TooMuchWork> {
        let chunk = region.center();
        let [x, z] = chunk.map(|c| c.wrapping_mul(16));
        let origin = [x, crate::feature::Level::min_y(region), z];
        let biomes = region.biomes();
        // One stream for the chunk: its spare gaussian passes from feature to feature.
        let mut random = WorldgenRandom::new(Random::Xoroshiro(XoroshiroRandom::new(0)));
        let decoration = random.set_decoration_seed(seed, x, z);
        let mut work = 0_u64;
        let steps = self.steps();
        for step in 0..steps.len().max(STEPS) {
            structures(step, region, &mut random, decoration);
            let Some(features) = steps.get(step) else {
                continue;
            };
            let listed = biomes.iter().flat_map(|&biome| self.of_biome(biome, step));
            let indices: BTreeSet<usize> = listed.copied().collect();
            for index in indices {
                let placed = features[index];
                work = work.saturating_add(self.work(placed));
                if work > MAX_CHUNK_WORK {
                    return Err(TooMuchWork {
                        chunk,
                        from: self.name(placed).to_owned(),
                        step,
                    });
                }
                random.set_feature_seed(decoration, index as i32, step as i32);
                self.place(
                    placed,
                    region,
                    &mut random,
                    origin,
                    |region, random, kind, pos| kind.place(region, random, pos),
                );
            }
        }
        Ok(())
    }
}
