//! The features of a chunk, run over the nine chunks around it (the status `features`).

use std::sync::Arc;

use blazerod_nbt::Compound;
use blazerod_world::ChunkPos;
use blazerod_world::chunk::Chunk;
use blazerod_world::light::ChunkLight;
use blazerod_world::saved_chunk::{SavedChunk, Unfinished};
use blazerod_world::section::Section;
use blazerod_worldgen::feature::TooMuchWork;
use blazerod_worldgen::region::{ProtoChunk, Region};

use super::{Generator, NoiseGenerator, templates::connect, unfinished};

/// An unfinished chunk between two jobs of generation.
#[derive(Debug, Clone)]
pub struct Held {
    pub saved: SavedChunk,
    /// The biomes which its palettes list and its blocks may not have: they choose
    /// features too. A chunk read back from a world has lost them, as in vanilla.
    corners: Vec<u16>,
    /// What decorations write in it is not kept: it is not to be written.
    pub sealed: bool,
    /// Read from the world: a player may have had it since it was.
    pub stored: bool,
}

impl Held {
    /// A chunk read from a world.
    #[must_use]
    pub fn read(saved: SavedChunk) -> Self {
        Self {
            saved,
            corners: Vec::new(),
            sealed: false,
            stored: true,
        }
    }

    /// A chunk whose terrain was just made.
    #[must_use]
    pub fn generated(chunk: Chunk, unfinished: &Unfinished) -> Self {
        let light = ChunkLight::absent(chunk.sections().len());
        let corners = unfinished.noise_biomes.iter().map(|biomes| biomes.get(0));
        let mut saved = SavedChunk::unfinished(chunk, light, unfinished);
        saved.keep_generation_heightmaps();
        Self {
            corners: corners.collect(),
            saved,
            sealed: false,
            stored: false,
        }
    }
}

impl Held {
    /// The chunk as features see it, with the biomes only its corners have.
    fn proto(&self) -> ProtoChunk {
        let mut proto = unfinished::proto(&self.saved);
        proto.list_biomes(self.corners.iter().copied());
        proto
    }
}

impl NoiseGenerator {
    /// The chunk as its terrain leaves it.
    #[must_use]
    pub fn held(&self, pos: ChunkPos) -> Held {
        let (chunk, unfinished) = self.generate(pos);
        let unfinished = unfinished.unwrap_or_else(|| {
            Arc::new(Unfinished {
                noise_biomes: Vec::new(),
                post_processing: vec![Vec::new(); chunk.sections().len()],
                structures: Compound::new(),
            })
        });
        Held::generated(chunk, &unfinished)
    }

    /// A chunk of air, for one whose terrain cannot be made.
    #[must_use]
    pub fn blank(&self, pos: ChunkPos) -> Held {
        let sections = (0..self.height / 16).map(|_| Arc::new(Section::new(0, 1)));
        let chunk = Chunk::new(pos, self.min_y, sections.collect());
        let light = ChunkLight::absent(chunk.sections().len());
        Held::read(SavedChunk::new(chunk, light))
    }

    /// Runs the structures and the features of the middle chunk over `chunks`, the 3 x 3 around it from
    /// west to east then north to south, which all have their terrain. Only the middle
    /// one is then decorated. After an error too: the features before the one refused
    /// have run.
    ///
    /// The chunks are changed once, at the end: a panic leaves them as they were.
    ///
    /// # Errors
    ///
    /// The features of the chunk were cut short.
    ///
    /// # Panics
    ///
    /// If `chunks` are not nine neighbours in that order.
    pub fn decorate(&self, chunks: &mut [Held; 9]) -> Result<(), TooMuchWork> {
        let mut protos = chunks.each_ref().map(Held::proto);
        let mut starts = self.referenced(chunks);
        let mut region = joined(&mut protos);
        let done = self.features.decorate_around(
            &mut region,
            self.seed,
            |step, region, random, decoration| {
                if let Some(state) = &self.structures {
                    self.place_structures(state, &mut starts, step, region, random, decoration);
                }
            },
        );
        for (i, (held, proto)) in chunks.iter_mut().zip(protos).enumerate() {
            if !held.sealed {
                unfinished::keep(&mut held.saved, proto, i == 4);
            }
        }
        self.keep_starts(chunks, starts);
        done
    }
}

/// The region of a decoration: a tree beside a fence of a village joins it.
fn joined(protos: &mut [ProtoChunk; 9]) -> Region<'_> {
    let mut region = Region::new(protos);
    region.join_with(connect);
    region
}

#[cfg(test)]
mod tests;
