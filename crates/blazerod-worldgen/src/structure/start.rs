//! `StructureStart`: the structures which start in a chunk, with their pieces
//! (`ChunkGenerator.createStructures`, `Structure.generate`).

use super::{
    Attempt, Chosen, Piece, StructureState, StructureType, TerrainAdjustment, jigsaw, layout,
    mineshaft,
    piece::{
        PYRAMID_SIZE, Placing, TEMPLE_SIZE, desert_pyramid, fortress::fortress, igloo::Igloo,
        ocean_ruin::Ruin, ruined_portal::Portal, shipwreck::Wreck,
    },
    pool::Pools,
    stronghold,
    template::Connect,
};
use crate::{
    biome::BiomeSource,
    feature::Features,
    random::{LegacyRandom, Random, RandomSource, WorldgenRandom},
    region::Region,
    terrain::{Substance, Terrain},
};

/// A structure which starts in a chunk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    /// Index in [`super::Structures::structures`].
    pub structure: usize,
    pub chunk: [i32; 2],
    /// How many chunks `/locate` gave it out to.
    pub references: i32,
    /// Never empty.
    pub pieces: Vec<Piece>,
}

impl Start {
    /// The box around its pieces.
    #[must_use]
    pub fn bounds(&self) -> Option<super::BoundingBox> {
        let bounds = self.pieces.iter().map(|piece| piece.bounds);
        bounds.reduce(|a, b| a.union(&b))
    }

    /// `Structure.adjustBoundingBox`: the box of the chunks which refer to the start, 12
    /// blocks larger for a structure which adapts the terrain.
    #[must_use]
    pub fn reach(&self, adaptation: TerrainAdjustment) -> Option<super::BoundingBox> {
        let room = if adaptation == TerrainAdjustment::None {
            0
        } else {
            12
        };
        self.bounds().map(|bounds| super::BoundingBox {
            min: bounds.min.map(|at| at.saturating_sub(room)),
            max: bounds.max.map(|at| at.saturating_add(room)),
        })
    }

    /// `placeInChunk`: writes what of its pieces is in the chunk decorated, the middle of
    /// `region`, with the `random` of the decoration seeded for its structure. The pieces
    /// remember what they found, so a start is to be kept from one chunk to the next.
    pub fn place(
        &mut self,
        terrain: &Terrain,
        region: &mut Region,
        random: &mut WorldgenRandom,
        connect: &Connect,
    ) {
        self.place_from(None, terrain, region, random, connect);
    }

    /// [`Self::place`] with the pools of the elements of jigsaw pieces, which are not
    /// written without them.
    pub fn place_from(
        &mut self,
        pools: Option<(&Pools, &Features)>,
        terrain: &Terrain,
        region: &mut Region,
        random: &mut WorldgenRandom,
        connect: &Connect,
    ) {
        let first = self.pieces.first().map(|piece| piece.bounds);
        let pivot = first.map_or([0; 3], |first| {
            let middle = |a: usize| first.min[a] + (first.max[a] - first.min[a] + 1) / 2;
            [middle(0), first.min[1], middle(2)]
        });
        let mut placing = Placing {
            pivot,
            chunk_box: region.writable_box(),
            region,
            random,
            terrain,
            seed: terrain.seed(),
            connect,
            pools,
        };
        let mut sands = None;
        for piece in &mut self.pieces {
            if piece.bounds.intersects(&placing.chunk_box) {
                sands = piece.place(&mut placing).or(sands);
            }
        }
        // `Structure.afterPlace`, which the desert pyramid alone overrides here.
        if let (Some(sands), Some(bounds)) = (sands, self.bounds()) {
            desert_pyramid::after_place(&mut placing, bounds, sands);
        }
    }
}

impl Terrain {
    /// The structures which start in `chunk`, in the order of their sets. A set whose
    /// choice depends on a structure which is not written gives none.
    #[must_use]
    pub fn structure_starts(
        &self,
        state: &StructureState,
        source: &BiomeSource,
        chunk: [i32; 2],
    ) -> Vec<Start> {
        self.structure_starts_of(state, source, chunk, |_| true)
    }

    /// Those of them whose set, by its index, is `wanted`.
    #[must_use]
    pub fn structure_starts_of(
        &self,
        state: &StructureState,
        source: &BiomeSource,
        chunk: [i32; 2],
        wanted: impl Fn(usize) -> bool,
    ) -> Vec<Start> {
        let mut starts = Vec::new();
        // Asked first: whether a chunk is one of a set's takes drawing its random.
        for set in state.starting_sets_of(chunk, &wanted) {
            let set = &state.structures().sets[set];
            let chosen = set.choose(state.seed(), chunk, |index| {
                let structure = &state.structures().structures[index];
                if !structure.written {
                    // One which no biome of this dimension can take fails as in vanilla,
                    // and leaves the draw to the others.
                    let mut here = source.possible_biomes().into_iter();
                    return if here.any(|b| structure.biomes.binary_search(&b).is_ok()) {
                        Attempt::Unwritten
                    } else {
                        Attempt::Cannot
                    };
                }
                if structure.jigsaw.is_some() {
                    return self.jigsaw_attempt(state, index, chunk, source);
                }
                self.attempt(state, index, chunk, source)
            });
            if let Chosen::Start(structure, pieces) = chosen {
                starts.push(Start {
                    structure,
                    chunk,
                    references: 0,
                    pieces,
                });
            }
        }
        starts
    }

    /// The same for the structure `index`, of the type `jigsaw`: laid out once, the
    /// biome asked for at the middle of its first piece before the others are joined.
    fn jigsaw_attempt(
        &self,
        state: &StructureState,
        index: usize,
        chunk: [i32; 2],
        source: &BiomeSource,
    ) -> Attempt<Vec<Piece>> {
        let structure = &state.structures().structures[index];
        let pools = &state.structures().pools;
        let layout = state
            .layouts()
            .get_or_make((index, chunk[0], chunk[1]), || {
                let config = structure.jigsaw.as_ref()?;
                let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
                random.set_large_feature_seed(state.seed(), chunk[0], chunk[1]);
                let [x, z] = chunk.map(|c| c.wrapping_mul(16));
                let (min_y, height) = self.height_range();
                let top = min_y.saturating_add_unsigned(height) - 1;
                let valid = |[x, y, z]: [i32; 3]| {
                    let column = self.biome_column(source, [x >> 2, z >> 2]);
                    let biome = biome_at(&column, y, min_y);
                    biome.is_some_and(|biome| structure.biomes.binary_search(&biome).is_ok())
                };
                let position = [x, config.start_height.sample(&mut random), z];
                layout::assemble(
                    pools,
                    &config.layout(pools, state.seed(), position)?,
                    position,
                    [min_y, top],
                    &mut random,
                    |x, z| self.base_height(x, z),
                    valid,
                )
            });
        let water = structure.jigsaw.as_ref().is_none_or(|c| c.waterlogging);
        let pieces = layout.map(|layout| jigsaw::pieces(pools, &layout, water));
        // A start without a piece is none (`StructureStart.isValid`).
        match pieces.filter(|pieces| !pieces.is_empty()) {
            Some(pieces) => Attempt::Start(pieces),
            None => Attempt::Cannot,
        }
    }

    /// `Structure.findValidGenerationPoint` of a structure in the middle of `chunk`.
    fn attempt(
        &self,
        state: &StructureState,
        index: usize,
        chunk: [i32; 2],
        source: &BiomeSource,
    ) -> Attempt<Vec<Piece>> {
        let (seed, structure) = (state.seed(), &state.structures().structures[index]);
        let valid = |biome| structure.biomes.binary_search(&biome).is_ok();
        let (min_y, _) = self.height_range();
        // The one column of biomes a structure reads: the third quart of the chunk
        // along x, and along z the first one for a mineshaft, the third for the others.
        let z = if structure.kind == StructureType::Mineshaft {
            0
        } else {
            2
        };
        let column = [chunk[0], chunk[1]].map(|c| c.wrapping_mul(4));
        let column = || {
            let quart = [column[0].wrapping_add(2), column[1].wrapping_add(z)];
            self.biome_column(source, quart)
        };
        let at = |column: &[u16], y: i32| {
            let top = column.len().saturating_sub(1) as i32;
            column[y.saturating_sub(min_y >> 2).clamp(0, top) as usize]
        };
        // The pieces give the height at which the biome is asked for, under the first
        // column of the chunk.
        if structure.kind == StructureType::Mineshaft {
            let surface = |x, z| self.base_height(x, z);
            let dark: Option<&dyn Fn(i32, i32) -> i32> = structure.mesa.then_some(&surface);
            let pieces = mineshaft(seed, chunk, self.sea_level(), min_y, dark);
            let y = pieces.first().map_or(0, |room| room.bounds.min[1]);
            return if valid(at(&column(), y >> 2)) {
                Attempt::Start(pieces)
            } else {
                Attempt::Cannot
            };
        }
        // A stronghold asks for the biome at the corner of its chunk, at height 0, and
        // is laid afterwards.
        if structure.kind == StructureType::Stronghold {
            let corner = self.biome_column(source, chunk.map(|c| c.wrapping_mul(4)));
            if !valid(at(&corner, 0)) {
                return Attempt::Cannot;
            }
            let key = (index, chunk[0], chunk[1]);
            let pieces = state.strongholds().get_or_make(key, || {
                let laid = stronghold(seed, chunk, self.sea_level(), min_y);
                Some(laid.into_iter().map(super::Laid::piece).collect())
            });
            return pieces.map_or(Attempt::Cannot, |pieces| Attempt::Start((*pieces).clone()));
        }
        // A fortress asks for the biome at the corner of its chunk, at height 64, and is
        // laid afterwards.
        if structure.kind == StructureType::Fortress {
            let corner = self.biome_column(source, chunk.map(|c| c.wrapping_mul(4)));
            return if valid(at(&corner, 64 >> 2)) {
                Attempt::Start(fortress(seed, chunk))
            } else {
                Attempt::Cannot
            };
        }
        // A portal is turned before its height is known, and asks for the biome at its
        // corner.
        if let Some(config) = &structure.portal {
            let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
            random.set_large_feature_seed(seed, chunk[0], chunk[1]);
            return match Portal::start(config, self, source, chunk, &mut random) {
                Some((piece, biome)) if valid(biome) => Attempt::Start(vec![piece]),
                _ => Attempt::Cannot,
            };
        }
        // A fossil draws its column and a height, goes down to the first floor over the
        // sea, and asks for the biome there.
        if let Some(height) = structure.fossil_height {
            let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
            random.set_large_feature_seed(seed, chunk[0], chunk[1]);
            let [x, z] = chunk.map(|c| c.wrapping_mul(16) + random.next_int_bounded(16));
            let (min_y, generated) = self.generated_range();
            let mut y = height.sample(&mut random, min_y, generated as i32);
            let column = self.base_column(x, z);
            // Air out of the blocks generated.
            let at_y = |y: i32| {
                let index = usize::try_from(y - min_y).ok();
                index
                    .and_then(|i| column.get(i))
                    .copied()
                    .unwrap_or(Substance::Air)
            };
            while y > self.sea_level() {
                y -= 1;
                if at_y(y + 1) == Substance::Air && at_y(y) == Substance::Solid {
                    break;
                }
            }
            if y <= self.sea_level() {
                return Attempt::Cannot;
            }
            let biomes = self.biome_column(source, [x >> 2, z >> 2]);
            if !valid(at(&biomes, y >> 2)) {
                return Attempt::Cannot;
            }
            let piece = super::Fossil::start([x, y, z], &mut random);
            return piece.map_or(Attempt::Cannot, |piece| Attempt::Start(vec![piece]));
        }
        // Cheaper than the height: whether any biome of the column of the middle will do.
        let column = column();
        if !column.iter().any(|&biome| valid(biome)) {
            return Attempt::Cannot;
        }
        let [x, z] = chunk.map(|c| c.wrapping_mul(16));
        // `SinglePieceStructure`: no corner of the two temples is under the sea.
        let temple = match structure.kind {
            StructureType::DesertPyramid => Some(PYRAMID_SIZE),
            StructureType::JungleTemple => Some(TEMPLE_SIZE),
            _ => None,
        };
        if let Some([width, _, depth]) = temple {
            let corners = [[0, 0], [0, depth], [width, 0], [width, depth]];
            let under =
                |[dx, dz]: [i32; 2]| self.base_height(x + dx, z + dz) - 1 < self.sea_level();
            if corners.into_iter().any(under) {
                return Attempt::Cannot;
            }
        }
        // `onTopOfChunkCenter`: the treasure and a wreck under the sea look under it.
        let wreck = structure.kind == StructureType::Shipwreck;
        let sunken = wreck && !structure.beached;
        let under = matches!(
            structure.kind,
            StructureType::BuriedTreasure | StructureType::OceanRuin
        );
        let height = if under || sunken {
            self.ocean_floor_height(x + 8, z + 8)
        } else {
            self.base_height(x + 8, z + 8)
        };
        let y = height - 1;
        if !valid(at(&column, y >> 2)) {
            return Attempt::Cannot;
        }
        if structure.kind == StructureType::BuriedTreasure {
            return Attempt::Start(vec![Piece::buried_treasure(chunk)]);
        }
        let mut random = WorldgenRandom::new(Random::Legacy(LegacyRandom::new(0)));
        random.set_large_feature_seed(seed, chunk[0], chunk[1]);
        if structure.kind == StructureType::Igloo {
            return Attempt::Start(Igloo::start(chunk, &mut random));
        }
        if let Some(config) = structure.ruin {
            return Attempt::Start(Ruin::start(chunk, config, &mut random));
        }
        if wreck {
            let piece = Wreck::start(chunk, structure.beached, &mut random);
            return piece.map_or(Attempt::Cannot, |piece| Attempt::Start(vec![piece]));
        }
        Attempt::Start(vec![match structure.kind {
            StructureType::DesertPyramid => Piece::desert_pyramid(chunk, &mut random),
            StructureType::JungleTemple => Piece::jungle_temple(chunk, &mut random),
            _ => Piece::swamp_hut(chunk, &mut random),
        }])
    }
}

/// The biome of a column, from the bottom of a world at `min_y`, at the height `y`; the
/// nearest one for a height out of it.
fn biome_at(column: &[u16], y: i32, min_y: i32) -> Option<u16> {
    let top = column.len().saturating_sub(1) as i32;
    let at = (y >> 2).saturating_sub(min_y >> 2).clamp(0, top);
    column.get(at as usize).copied()
}

#[cfg(test)]
mod tests {
    use super::biome_at;

    #[test]
    fn the_biome_is_that_of_the_quart_of_the_height() {
        let column: Vec<u16> = (100..196).collect();
        let at = |y| biome_at(&column, y, -64);
        assert_eq!(
            [at(-64), at(-61), at(-60)],
            [Some(100), Some(100), Some(101)]
        );
        assert_eq!([at(70), at(319)], [Some(133), Some(195)]);
        assert_eq!([at(-100), at(1000)], [Some(100), Some(195)]);
        assert_eq!(biome_at(&[], 0, -64), None);
    }
}
