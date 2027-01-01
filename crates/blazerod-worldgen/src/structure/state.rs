//! `ChunkGeneratorStructureState`: the structure sets of one dimension of a world, with
//! the positions of its rings, and the question whether a set starts in a chunk.

use std::{
    f64::consts::TAU,
    num::NonZeroUsize,
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    },
};

use super::{Piece, Placement, Rings, StructureSet, Structures, layout::store::Layouts};
use crate::{
    biome::BiomeSource,
    density::Router,
    random::{LegacyRandom, Random, RandomSource},
    terrain::Terrain,
};

/// The blocks around a position of a ring where a preferred biome is looked for.
const SEARCH_RADIUS: i32 = 112;
/// How far in chunks a search can move a position from where it was drawn.
const SEARCH_CHUNKS: u32 = (SEARCH_RADIUS as u32 >> 4) + 1;
/// The most strongholds whose pieces are kept.
const STRONGHOLDS: usize = 8;

#[derive(Debug)]
pub struct StructureState {
    structures: Structures,
    seed: i64,
    /// The chunk of `dimension_origin`.
    origin: [i32; 2],
    /// The sets of which a structure has a biome the dimension can have.
    possible: Vec<usize>,
    /// For each set, its rings if it has any.
    rings: Vec<Option<RingSet>>,
    /// What the searches of the rings read, kept only for a dimension which has rings.
    finder: Option<(BiomeSource, Router)>,
    /// The threads which search all the rings at once.
    threads: NonZeroUsize,
    /// How many places of the rings have been searched.
    searched: AtomicU32,
    /// Those of the jigsaw structures, made once for all the chunks they reach.
    layouts: Layouts,
    /// Those of the strongholds, likewise.
    strongholds: Layouts<Vec<Piece>>,
}

/// The rings of one set. Each place is searched for when it is first asked about.
#[derive(Debug)]
struct RingSet {
    /// Sorted.
    preferred: Vec<u16>,
    places: Vec<Place>,
    /// The chunks of all of them, once something asked for all.
    all: OnceLock<Vec<[i32; 2]>>,
}

#[derive(Debug)]
struct Place {
    /// The chunk drawn, and the random its search draws from.
    drawn: [i32; 2],
    random: Random,
    found: OnceLock<[i32; 2]>,
}

impl Terrain {
    /// The structure sets of the dimension of this terrain, whose biomes `source` gives
    /// and whose origin is the chunk `origin` (`ChunkGenerator.getOrigin`).
    ///
    /// Draws the places of the rings, and searches none: each is searched for when a
    /// chunk near it, or [`StructureState::ring_positions`], first asks. Those ask from a
    /// generation thread or the one of `/locate`, not from a tick.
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
        let mut rings: Vec<Option<RingSet>> = structures.sets.iter().map(|_| None).collect();
        for &set in &possible {
            if let Placement::ConcentricRings(_, placement) = &structures.sets[set].placement {
                rings[set] = Some(RingSet::new(placement, self.seed()));
            }
        }
        let finder = rings.iter().any(Option::is_some);
        let finder = finder.then(|| (source.clone(), self.router().clone()));
        StructureState {
            seed: self.seed(),
            structures,
            origin,
            possible,
            rings,
            finder,
            threads,
            searched: AtomicU32::new(0),
            layouts: Layouts::default(),
            strongholds: Layouts::new(STRONGHOLDS),
        }
    }
}

impl StructureState {
    pub(super) fn layouts(&self) -> &Layouts {
        &self.layouts
    }

    pub(super) fn strongholds(&self) -> &Layouts<Vec<Piece>> {
        &self.strongholds
    }

    /// How many places of the rings have been searched for, and how many strongholds
    /// have been laid.
    #[cfg(any(test, feature = "test-support"))]
    pub fn work_done(&self) -> [u64; 2] {
        let searched = self.searched.load(Ordering::Relaxed);
        [searched.into(), self.strongholds.made()]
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
    /// All of them are searched for on the first call, which takes long.
    pub fn ring_positions(&self, set: usize) -> Option<&[[i32; 2]]> {
        let rings = self.rings.get(set)?.as_ref()?;
        let all = rings.all.get_or_init(|| {
            let per_thread = rings.places.len().div_ceil(self.threads.get());
            std::thread::scope(|scope| {
                let parts = rings.places.chunks(per_thread.max(1));
                let workers: Vec<_> = parts
                    .map(|part| {
                        scope.spawn(move || {
                            let places = part.iter().map(|place| self.found(rings, place));
                            places.collect::<Vec<_>>()
                        })
                    })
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
        });
        Some(all)
    }

    /// Whether `chunk` is one of the rings of a set, searching only for the places which
    /// can be it.
    fn is_ring_chunk(&self, set: usize, chunk: [i32; 2]) -> bool {
        let Some(Some(rings)) = self.rings.get(set) else {
            return false;
        };
        let near = |place: &&Place| {
            let away = [0, 1].map(|a| place.drawn[a].abs_diff(chunk[a]));
            away.into_iter().all(|away| away <= SEARCH_CHUNKS)
        };
        let mut places = rings.places.iter().filter(near);
        places.any(|place| self.found(rings, place) == chunk)
    }

    /// The chunk of a place: that of the preferred biome found around where it was drawn,
    /// if any (`generateRingPositions`).
    fn found(&self, rings: &RingSet, place: &Place) -> [i32; 2] {
        *place.found.get_or_init(|| {
            let Some((source, router)) = &self.finder else {
                return place.drawn;
            };
            self.searched.fetch_add(1, Ordering::Relaxed);
            // The middle of the chunk.
            let block = place.drawn.map(|c| c.wrapping_mul(16).wrapping_add(8));
            let preferred = |biome| rings.preferred.binary_search(&biome).is_ok();
            let mut random = place.random.clone();
            let found =
                source.find_horizontal(router, block, SEARCH_RADIUS, preferred, &mut random);
            found.map_or(place.drawn, |block| block.map(|b| b >> 4))
        })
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
            Placement::ConcentricRings(spreading, _) => (spreading, self.is_ring_chunk(set, chunk)),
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

impl RingSet {
    /// The places are drawn in order; only their searches can run in any order. Sine and
    /// cosine are `pxfm`'s, the same on every platform.
    fn new(rings: &Rings, seed: i64) -> Self {
        let places = spots(rings, seed).into_iter().map(|spot| {
            let direction = [pxfm::f_cos(spot.angle), pxfm::f_sin(spot.angle)];
            Place {
                drawn: direction.map(|c| round(c * spot.radius)),
                random: spot.search,
                found: OnceLock::new(),
            }
        });
        Self {
            preferred: rings.preferred_biomes.clone(),
            places: places.collect(),
            all: OnceLock::new(),
        }
    }
}
