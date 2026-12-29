//! Gradient noises and their sums (`world/level/levelgen/synth`). Values are `f32` and
//! coordinates `f64`, as in vanilla 26.4.1: the order of operations and the conversions
//! are dictated by bit-exact compatibility. The "improved" Perlin noise is Ken Perlin's
//! (2002), as is simplex noise, here in the form Stefan Gustavson gives it
//! ("Simplex noise demystified").

mod blended;
mod normal;
mod perlin;
mod simplex;

pub use blended::{BlendedNoise, BlendedSettings};
pub use normal::{NoiseParameters, ParameterError};
use perlin::{ColumnNoise, Row};
pub use perlin::{PerlinNoise, SmearedPerlinNoise};
pub use simplex::SimplexNoise;

use crate::random::RandomSource;

/// A three-dimensional noise.
pub trait Noise {
    fn sample(&self, x: f64, y: f64, z: f64) -> f32;
}

/// A sum of octaves (`NoiseStack`), each with its frequency and amplitude.
#[derive(Clone, Debug)]
pub struct NoiseStack<N> {
    layers: Vec<Layer<N>>,
}

#[derive(Clone, Debug)]
struct Layer<N> {
    noise: N,
    frequency: f64,
    amplitude: f32,
}

impl<N> NoiseStack<N> {
    pub fn new(layers: impl IntoIterator<Item = (N, f64, f32)>) -> Self {
        let layers = layers
            .into_iter()
            .map(|(noise, frequency, amplitude)| Layer {
                noise,
                frequency,
                amplitude,
            });
        Self {
            layers: layers.collect(),
        }
    }

    /// How many noises one sample reads.
    pub(crate) fn octaves(&self) -> usize {
        self.layers.len()
    }

    /// Appends the octaves of `other`, scaled.
    fn append(&mut self, other: Self, frequency: f64, amplitude: f32) {
        self.layers
            .extend(other.layers.into_iter().map(|layer| Layer {
                noise: layer.noise,
                frequency: layer.frequency * frequency,
                amplitude: layer.amplitude * amplitude,
            }));
    }
}

impl<N: Noise> Noise for NoiseStack<N> {
    fn sample(&self, x: f64, y: f64, z: f64) -> f32 {
        // Not `sum()`, which starts from -0.0.
        self.layers.iter().fold(0.0, |value, layer| {
            let f = layer.frequency;
            value + layer.amplitude * layer.noise.sample(x * f, y * f, z * f)
        })
    }
}

impl<N: ColumnNoise> NoiseStack<N> {
    /// The values over a box of blocks, given their coordinates along each axis, as
    /// [`NoiseStack::sample_scaled`] gives them block by block. Ordered `y`, `z`, `x`.
    pub(crate) fn fill(&self, blocks: &[Vec<f64>; 3], xz: f64, y: f64) -> Vec<f32> {
        self.fill_where(blocks, xz, y, |_| true)
    }

    /// [`NoiseStack::fill`], only for the blocks that `wanted` accepts, the others being 0.
    pub(crate) fn fill_where(
        &self,
        [xs, ys, zs]: &[Vec<f64>; 3],
        xz: f64,
        y: f64,
        wanted: impl Fn(usize) -> bool,
    ) -> Vec<f32> {
        let mut values = vec![0.0; xs.len() * ys.len() * zs.len()];
        let mut rows: Vec<Row> = Vec::with_capacity(ys.len());
        for layer in &self.layers {
            let (xz, y) = (xz * layer.frequency, y * layer.frequency);
            rows.clear();
            rows.extend(ys.iter().map(|&block| layer.noise.row(block * y)));
            let lattice = layer.noise.lattice();
            lattice.add_columns([xs, zs], &rows, xz, layer.amplitude, &mut values, &wanted);
        }
        values
    }
}

impl NoiseStack<PerlinNoise> {
    /// The value at the given block as vanilla computes it over a volume
    /// (`addToVolume`): each octave receives `block × (scale × frequency)`, not
    /// `(block × scale) × frequency` as at a point; the last bit may differ.
    pub(crate) fn sample_scaled(&self, block: [i32; 3], xz: f64, y: f64) -> f32 {
        let [bx, by, bz] = block.map(f64::from);
        self.layers.iter().fold(0.0, |value, layer| {
            let (xz, y) = (xz * layer.frequency, y * layer.frequency);
            value + layer.amplitude * layer.noise.sample(bx * xz, by * y, bz * xz)
        })
    }
}

impl NoiseStack<SimplexNoise> {
    pub fn sample_2d(&self, x: f64, y: f64) -> f32 {
        self.layers.iter().fold(0.0, |value, layer| {
            let f = layer.frequency;
            value + layer.amplitude * layer.noise.sample_2d(x * f, y * f)
        })
    }
}

/// The twelve edges of a cube, plus four repeated to make sixteen.
const GRADIENTS: [[i8; 3]; 16] = [
    [1, 1, 0],
    [-1, 1, 0],
    [1, -1, 0],
    [-1, -1, 0],
    [1, 0, 1],
    [-1, 0, 1],
    [1, 0, -1],
    [-1, 0, -1],
    [0, 1, 1],
    [0, -1, 1],
    [0, 1, -1],
    [0, -1, -1],
    [1, 1, 0],
    [0, -1, 1],
    [-1, 1, 0],
    [0, -1, -1],
];

/// What a noise draws when created: an offset and a permutation of the 256 bytes.
#[derive(Clone, Debug)]
struct Lattice {
    permutation: [u8; 256],
    offset: [f64; 3],
}

impl Lattice {
    fn new(random: &mut impl RandomSource, offset_scale: f64) -> Self {
        let offset = [(); 3].map(|()| random.next_double() * offset_scale);
        let mut permutation: [u8; 256] = std::array::from_fn(|i| i as u8);
        for i in 0..256 {
            let other = i + random.next_int_bounded(256 - i as i32) as usize;
            permutation.swap(i, other);
        }
        Self {
            permutation,
            offset,
        }
    }

    fn permute(&self, index: i32) -> i32 {
        i32::from(self.permutation[(index & 0xff) as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::LegacyRandom;

    /// A box filled column by column holds the bits of its blocks taken one by one.
    #[test]
    fn columns_give_the_values_of_their_blocks() {
        let mut random = LegacyRandom::new(193);
        let parameters = r#"{"base_amplitude":1.0,"base_octave":-6,"octave_count":8}"#;
        let stack = NoiseParameters::from_json(parameters)
            .unwrap()
            .create(&mut random);
        let settings = BlendedSettings {
            xz_scale: 0.25,
            y_scale: 0.125,
            xz_factor: 80.0,
            y_factor: 160.0,
            smear_scale_multiplier: 8.0,
        };
        let blended = BlendedNoise::new(settings, &mut random);
        // Around the origin, by steps of cells, and beyond the wrap of coordinates.
        for (min, step) in [(-21, 1), (-640, 8), (29_999_000, 17), (16_777_200, 3)] {
            let blocks = [3, 40, 2].map(|n| (0..n).map(|i| min + i * step).collect::<Vec<i32>>());
            let coordinates = blocks
                .clone()
                .map(|axis| axis.into_iter().map(f64::from).collect());
            let [xs, ys, zs] = &blocks;
            let each = |value: &dyn Fn([i32; 3]) -> f32| {
                let mut values = Vec::new();
                for &x in xs {
                    for &z in zs {
                        values.extend(ys.iter().map(|&y| value([x, y, z]).to_bits()));
                    }
                }
                values
            };
            let bits = |values: Vec<f32>| values.into_iter().map(f32::to_bits).collect::<Vec<_>>();
            for (xz, y) in [(1.0, 1.0), (0.25, 0.0), (1234.5678, 2.0)] {
                let filled = bits(stack.fill(&coordinates, xz, y));
                assert_eq!(filled, each(&|block| stack.sample_scaled(block, xz, y)));
            }
            let filled = bits(blended.fill(&coordinates));
            assert_eq!(filled, each(&|[x, y, z]| blended.sample_block(x, y, z)));
        }
    }
}
