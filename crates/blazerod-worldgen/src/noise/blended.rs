//! `BlendedNoise`, the `old_blended_noise` density function: the base terrain.

use super::{Noise, NoiseStack, SmearedPerlinNoise};
use crate::random::RandomSource;

const BASE_SCALE: f64 = 684.412;

/// The fields of `old_blended_noise`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlendedSettings {
    pub xz_scale: f64,
    pub y_scale: f64,
    pub xz_factor: f64,
    pub y_factor: f64,
    pub smear_scale_multiplier: f64,
}

/// Two limit noises, and a third one that chooses between them.
#[derive(Clone, Debug)]
pub struct BlendedNoise {
    min: NoiseStack<SmearedPerlinNoise>,
    max: NoiseStack<SmearedPerlinNoise>,
    main: NoiseStack<SmearedPerlinNoise>,
    /// The coordinate multipliers: horizontal then vertical.
    limit_scale: [f64; 2],
    main_scale: [f64; 2],
}

/// The bound of `|value|` of an [`fbm`] (`computeFbmRange`): the octave bounds, summed
/// as `f32`.
fn fbm_bound(octaves: i32, step: f64, amplitude: f64) -> f32 {
    let mut frequency = 1.0;
    let mut amplitude = amplitude / (2.0_f64.powi(octaves) - 1.0);
    let mut bound = 0.0;
    for _ in 0..octaves {
        bound += ((step * frequency).abs() + 2.0) as f32 * amplitude as f32;
        frequency /= 2.0;
        amplitude *= 2.0;
    }
    bound
}

impl BlendedSettings {
    /// The bound of `|value|` that vanilla gives this noise.
    pub(crate) fn bound(&self) -> f32 {
        let step = BASE_SCALE * self.y_scale * self.smear_scale_multiplier;
        fbm_bound(16, step, f64::from(0.999_984_74_f32))
    }
}

/// `octaves` noises, from the finest to the broadest, of total amplitude `amplitude`.
fn fbm(
    random: &mut impl RandomSource,
    octaves: i32,
    step: f64,
    amplitude: f64,
) -> NoiseStack<SmearedPerlinNoise> {
    let mut frequency = 1.0;
    let mut amplitude = amplitude / (2.0_f64.powi(octaves) - 1.0);
    NoiseStack::new((0..octaves).map(|_| {
        let noise = SmearedPerlinNoise::new(random, step * frequency);
        let layer = (noise, frequency, amplitude as f32);
        frequency /= 2.0;
        amplitude *= 2.0;
        layer
    }))
}

impl BlendedNoise {
    /// `random` is that of `minecraft:terrain`, or the legacy generator of the world seed
    /// for the dimensions that ask for it.
    pub fn new(settings: BlendedSettings, random: &mut impl RandomSource) -> Self {
        let xz = BASE_SCALE * settings.xz_scale;
        let y = BASE_SCALE * settings.y_scale;
        let limit_step = y * settings.smear_scale_multiplier;
        let limit_amplitude = f64::from(0.999_984_74_f32);
        Self {
            min: fbm(random, 16, limit_step, limit_amplitude),
            max: fbm(random, 16, limit_step, limit_amplitude),
            main: fbm(random, 8, limit_step / settings.y_factor, 12.75),
            limit_scale: [xz, y],
            main_scale: [xz / settings.xz_factor, y / settings.y_factor],
        }
    }

    /// How many Perlin noises one sample reads, at most.
    pub(crate) fn octaves(&self) -> usize {
        self.min.octaves() + self.max.octaves() + self.main.octaves()
    }

    /// The values over a box of blocks, given their coordinates along each axis, as
    /// [`BlendedNoise::sample_block`] gives them block by block. As there, a limit noise
    /// that the choice discards is not computed.
    pub(crate) fn fill(&self, blocks: &[Vec<f64>; 3]) -> Vec<f32> {
        let [xz, vertical] = self.main_scale;
        let mut choice = self.main.fill(blocks, xz, vertical);
        for value in &mut choice {
            *value = (*value + 0.5).clamp(0.0, 1.0);
        }
        let [xz, vertical] = self.limit_scale;
        let min = self
            .min
            .fill_where(blocks, xz, vertical, |i| choice[i] != 1.0);
        let max = self
            .max
            .fill_where(blocks, xz, vertical, |i| choice[i] != 0.0);
        (choice.iter())
            .zip(min.iter().zip(&max))
            .map(|(&choice, (&min, &max))| {
                if choice == 0.0 {
                    min
                } else if choice == 1.0 {
                    max
                } else {
                    min + choice * (max - min)
                }
            })
            .collect()
    }

    /// The value at the given block. As in vanilla, a limit noise that the choice discards
    /// is not computed.
    pub fn sample_block(&self, x: i32, y: i32, z: i32) -> f32 {
        let at = |noise: &NoiseStack<SmearedPerlinNoise>, [xz, vertical]: [f64; 2]| {
            noise.sample(
                f64::from(x) * xz,
                f64::from(y) * vertical,
                f64::from(z) * xz,
            )
        };
        let choice = (at(&self.main, self.main_scale) + 0.5).clamp(0.0, 1.0);
        if choice == 0.0 {
            at(&self.min, self.limit_scale)
        } else if choice == 1.0 {
            at(&self.max, self.limit_scale)
        } else {
            let min = at(&self.min, self.limit_scale);
            min + choice * (at(&self.max, self.limit_scale) - min)
        }
    }
}
