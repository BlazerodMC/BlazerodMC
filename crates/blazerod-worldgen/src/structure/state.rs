//! `ChunkGeneratorStructureState`: the structure sets of one dimension of a world, with
//! the positions of its rings, and the question whether a set starts in a chunk.

use std::{f64::consts::TAU, num::NonZeroUsize};

use super::{Placement, Rings, StructureSet, Structures, layout::store::Layouts};
use crate::{
    biome::BiomeSource,
    density::Router,
    random::{LegacyRandom, Random, RandomSource},
    terrain::Terrain,
};

/// The blocks around a position of a ring where a preferred biome is looked for.
const SEARCH_RADIUS: i32 = 112;

#[derive(Debug)]
pub struct StructureState {
    structures: Structures,
    seed: i64,
    /// The chunk of `dimension_origin`.
    origin: [i32; 2],
    /// The sets of which a structure has a biome the dimension can have.
    possible: Vec<usize>,
    /// For each set, the chunks of its rings if it has any.
    rings: Vec<Option<Vec<[i32; 2]>>>,
    /// Those of the jigsaw structures, made once for all the chunks they reach.
    layouts: Layouts,
}

impl Terrain {
    /// The structure sets of the dimension of this terrain, whose biomes `source` gives
    /// and whose origin is the chunk `origin` (`ChunkGenerator.getOrigin`).
    ///
    /// Computes the positions of the rings on `threads` threads, which takes long: not to
    /// be called on a tick thread.
    pub fn structures(
        &self,
        structures: Structures,
        source: &BiomeSource,
        origin: [i32; 2],
        threads: NonZeroUsize,
    ) -> StructureState {
        let possible_biomes = source.possible_biomes();
        let can_start = |set: &StructureSet| {
            set.entries.iter().any(|entry| {
                let biomes = &structures.structures[entry.structure].biomes;
                possible_biomes.iter().any(|b| biomes.contains(b))
            })
        };
        let possible: Vec<usize> = (0..structures.sets.len())
            .filter(|&set| can_start(&structures.sets[set]))
            .collect();
        let mut rings = vec![None; structures.sets.len()];
        for &set in &possible {
            if let Placement::ConcentricRings(_, placement) = &structures.sets[set].placement {
                let router = self.router();
                rings[set] = Some(positions(placement, self.seed(), source, router, threads));
            }
        }
        StructureState {
            seed: self.seed(),
            structures,
            origin,
            possible,
            rings,
            layouts: Layouts::default(),
        }
    }
}

impl StructureState {
    pub(super) fn layouts(&self) -> &Layouts {
        &self.layouts
    }

    pub fn structures(&self) -> &Structures {
        &self.structures
    }

    pub fn seed(&self) -> i64 {
        self.seed
    }

    /// The sets which may start in this dimension, as indices in [`Structures::sets`].
    pub fn possible_sets(&self) -> &[usize] {
        &self.possible
    }

    /// The chunks of the rings of a set, `None` if it has no rings in this dimension.
    pub fn ring_positions(&self, set: usize) -> Option<&[[i32; 2]]> {
        self.rings.get(set)?.as_deref()
    }

    /// The sets which try to start in `chunk`, in the order of the registry. A set whose
    /// structures the chunk already holds is for the caller to leave out.
    pub fn starting_sets(&self, chunk: [i32; 2]) -> impl Iterator<Item = usize> {
        self.starting_sets_of(chunk, |_| true)
    }

    /// Those of them which are `wanted`, by their index.
    pub(super) fn starting_sets_of(
        &self,
        chunk: [i32; 2],
        wanted: impl Fn(usize) -> bool,
    ) -> impl Iterator<Item = usize> {
        let possible = self.possible.iter().copied();
        possible.filter(move |&set| wanted(set) && self.is_structure_chunk(set, chunk))
    }

    /// `StructurePlacement.isStructureChunk` of the set `set`, possible here or not.
    /// Panics if there is no such set.
    pub fn is_structure_chunk(&self, set: usize, chunk: [i32; 2]) -> bool {
        let (spreading, placed) = match &self.structures.sets[set].placement {
            Placement::DimensionOrigin => return chunk == self.origin,
            Placement::RandomSpread(spreading, spread) => {
                let found = spread.potential_chunk(self.seed, spreading.salt, chunk);
                (spreading, found == chunk)
            }
            Placement::ConcentricRings(spreading, _) => {
                let rings = self.ring_positions(set);
                (spreading, rings.is_some_and(|rings| rings.contains(&chunk)))
            }
        };
        placed
            && spreading.keeps(self.seed, chunk)
            && spreading.exclusion.is_none_or(|zone| {
                let range = -zone.chunk_count..=zone.chunk_count;
                !range.clone().any(|x| {
                    range.clone().any(|z| {
                        let near = [chunk[0].wrapping_add(x), chunk[1].wrapping_add(z)];
                        self.is_structure_chunk(zone.set, near)
                    })
                })
            })
    }
}

/// `Math.round`, cast to `int`.
fn round(value: f64) -> i32 {
    let floor = value.floor();
    let up = if value - floor >= 0.5 { 1.0 } else { 0.0 };
    (floor + up) as i32
}

/// A place of a ring: `radius` chunks from the origin of the world at `angle`, and the
/// generator which its search for a biome takes.
struct Spot {
    radius: f64,
    angle: f64,
    search: Random,
}

/// The places of the rings, inner ring first. The places of a ring are evenly spread
/// around it, each at most 1.25 `distance` inside or outside it; each ring is turned by
/// an angle of its own and holds more places than the one before.
fn spots(rings: &Rings, seed: i64) -> Vec<Spot> {
    let &Rings {
        distance,
        count,
        spread,
        ..
    } = rings;
    let mut random = LegacyRandom::new(seed);
    let mut angle = random.next_double() * TAU;
    let mut spots = Vec::new();
    let (mut ring, mut held, mut left) = (0, spread, count);
    while left > 0 {
        // A ring which holds none is never full: it takes all that is left.
        let here = if held > 0 { held.min(left) } else { left };
        let middle = f64::from(4 * distance + distance * ring * 6);
        for _ in 0..here {
            let radius = middle + (random.next_double() - 0.5) * (f64::from(distance) * 2.5);
            spots.push(Spot {
                radius,
                angle,
                search: random.fork(),
            });
            angle += TAU / f64::from(held);
        }
        left -= here;
        if here == held {
            ring += 1;
            // The next holds more, but no more than the places left and the one just taken.
            held = (held + 2 * held / (ring + 1)).min(left + 1);
            angle += random.next_double() * TAU;
        }
    }
    spots
}

/// The chunk of each place of the rings (`generateRingPositions`): that of the preferred
/// biome found around it, if any. Sine and cosine are `pxfm`'s, the same on every
/// platform.
fn positions(
    rings: &Rings,
    seed: i64,
    source: &BiomeSource,
    router: &Router,
    threads: NonZeroUsize,
) -> Vec<[i32; 2]> {
    let preferred_biomes = &rings.preferred_biomes;
    // Drawn in order first: only the searches can run side by side.
    let drawn: Vec<([i32; 2], Random)> = spots(rings, seed)
        .into_iter()
        .map(|spot| {
            let direction = [pxfm::f_cos(spot.angle), pxfm::f_sin(spot.angle)];
            (direction.map(|c| round(c * spot.radius)), spot.search)
        })
        .collect();
    let search = |(initial, mut random): ([i32; 2], Random)| {
        // The middle of the chunk.
        let block = initial.map(|chunk| chunk.wrapping_mul(16).wrapping_add(8));
        let preferred = |biome| preferred_biomes.binary_search(&biome).is_ok();
        let found = source.find_horizontal(router, block, SEARCH_RADIUS, preferred, &mut random);
        found.map_or(initial, |block| block.map(|b| b >> 4))
    };
    let per_thread = drawn.len().div_ceil(threads.get());
    std::thread::scope(|scope| {
        let workers: Vec<_> = drawn
            .chunks(per_thread.max(1))
            .map(|part| scope.spawn(|| part.iter().cloned().map(search).collect::<Vec<_>>()))
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|e| std::panic::resume_unwind(e))
            })
            .collect()
    })
}
