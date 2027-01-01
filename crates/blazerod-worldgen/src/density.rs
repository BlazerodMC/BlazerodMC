//! Density functions (`world/level/levelgen/densityfunction`): the graph of a
//! `noise_router`, and its value at a block.
//!
//! Nodes are stored in an array where every child precedes its parent, and a name is
//! built only once; caches are designated by their index.
//!
//! Vanilla has two computations that do not always give the same last bit, or the same
//! sign of zero: at a point (`sampleValue`) and over a volume (`sampleVolume`). The value
//! at a point of an interpolated function (`upscale`) goes through the latter for the
//! corners of its cell, hence the mode carried by the computation.

mod eval;
mod interval;
mod load;
mod spline;
mod volume;

pub use load::{LoadError, Registries};
pub use volume::Volume;

use eval::{Graph, signum};

/// The eight outputs of a `noise_router`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Temperature,
    Vegetation,
    Continents,
    Erosion,
    Depth,
    Ridges,
    ChunkSurfaceLevel,
    FinalDensity,
}

impl Output {
    pub const ALL: [Self; 8] = [
        Self::Temperature,
        Self::Vegetation,
        Self::Continents,
        Self::Erosion,
        Self::Depth,
        Self::Ridges,
        Self::ChunkSurfaceLevel,
        Self::FinalDensity,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Temperature => "temperature",
            Self::Vegetation => "vegetation",
            Self::Continents => "continents",
            Self::Erosion => "erosion",
            Self::Depth => "depth",
            Self::Ridges => "ridges",
            Self::ChunkSurfaceLevel => "chunk_surface_level",
            Self::FinalDensity => "final_density",
        }
    }
}

/// The router of a world: its noise settings and its seed (`RandomState`). With no
/// neighbouring terrain to blend with and no structure: `blend_*` and `beardifier` are neutral.
#[derive(Clone, Debug)]
pub struct Router {
    graph: Graph,
    outputs: [usize; 8],
}

impl Router {
    /// The value of an output at the given block.
    pub fn sample(&self, output: Output, x: i32, y: i32, z: i32) -> f32 {
        self.graph.point(self.outputs[output as usize], [x, y, z])
    }

    /// The values of an output with the blocks of `volume` `step` apart along each axis,
    /// as vanilla samples the climate of a chunk. Panics if `step` is 0 or more than
    /// an `i32` holds.
    pub fn fill_apart(&self, output: Output, volume: Volume, step: u32) -> Vec<f32> {
        let step = i32::try_from(step).ok().filter(|&step| step > 0);
        let step = step.expect("a step from 1 to i32::MAX");
        self.graph
            .fill_apart(self.outputs[output as usize], volume, step)
    }

    /// The values of an output over a volume, as terrain generation computes them:
    /// inside an `upscale`, not always to the last bit those of [`Self::sample`].
    pub fn fill(&self, output: Output, volume: Volume) -> Vec<f32> {
        self.graph.fill(self.outputs[output as usize], volume)
    }

    /// [`Self::fill`] where `beardifier` is what `ground` adds at each block.
    pub(crate) fn fill_shaped(
        &self,
        output: Output,
        volume: Volume,
        ground: &dyn Fn([i32; 3]) -> f32,
    ) -> Vec<f32> {
        let node = self.outputs[output as usize];
        self.graph.fill_shaped(node, volume, 1, Some(ground))
    }
}

/// A single function, outside a router: for datapacks and tests.
#[derive(Debug)]
pub struct Function {
    graph: Graph,
    root: usize,
}

impl Function {
    pub fn sample(&self, x: i32, y: i32, z: i32) -> f32 {
        self.graph.point(self.root, [x, y, z])
    }

    /// See [`Router::fill`].
    pub fn fill(&self, volume: Volume) -> Vec<f32> {
        self.graph.fill(self.root, volume)
    }

    /// [`Self::fill`] with the blocks of `volume` `step` apart along each axis.
    pub(crate) fn fill_apart(&self, volume: Volume, step: i32) -> Vec<f32> {
        self.graph.fill_apart(self.root, volume, step)
    }

    /// Whether the value is the same at every height.
    pub(crate) fn flat(&self) -> bool {
        self.graph.entries[self.root].axes & eval::Y == 0
    }

    /// Whether an `upscale` is part of its computation over a volume.
    pub(crate) fn upscales(&self) -> bool {
        self.graph.entries[self.root].upscales
    }
}
