//! The temperature of a biome at a position (`Biome.getHeightAdjustedTemperature`), from noises
//! which are the same in every world.

use crate::{
    noise::{NoiseStack, SimplexNoise},
    random::LegacyRandom,
};

/// What `Biome` draws once: `TEMPERATURE_NOISE`, `FROZEN_TEMPERATURE_NOISE` and
/// `BIOME_INFO_NOISE`.
#[derive(Debug)]
pub struct Climate {
    temperature: SimplexNoise,
    frozen: NoiseStack<SimplexNoise>,
    biome_info: SimplexNoise,
}

impl Default for Climate {
    fn default() -> Self {
        Self::new()
    }
}

impl Climate {
    #[must_use]
    pub fn new() -> Self {
        let mut frozen = LegacyRandom::new(3456);
        let octaves = [(1.0, 0.142_857_15), (0.5, 0.285_714_3), (0.25, 0.571_428_6)].map(
            |(frequency, amplitude)| {
                let noise = SimplexNoise::without_offset(&mut frozen);
                (noise, frequency, amplitude)
            },
        );
        Self {
            temperature: SimplexNoise::without_offset(&mut LegacyRandom::new(1234)),
            frozen: NoiseStack::new(octaves),
            biome_info: SimplexNoise::without_offset(&mut LegacyRandom::new(2345)),
        }
    }

    /// The temperature at a position of a biome of the temperature `base`, with the `frozen`
    /// temperature modifier or not.
    #[must_use]
    pub fn temperature(&self, base: f32, frozen: bool, [x, y, z]: [i32; 3], sea_level: i32) -> f32 {
        let mut adjusted = base;
        if frozen {
            let (fx, fz) = (f64::from(x), f64::from(z));
            let large = f64::from(self.frozen.sample_2d(fx * 0.05, fz * 0.05) * 7.0);
            let edge = f64::from(self.biome_info.sample_2d(fx * 0.2, fz * 0.2));
            if large + edge < 0.3
                && f64::from(self.biome_info.sample_2d(fx * 0.09, fz * 0.09)) < 0.8
            {
                adjusted = 0.2;
            }
        }
        let snow_level = sea_level.wrapping_add(17);
        if y > snow_level {
            let v = self
                .temperature
                .sample_2d(f64::from(x as f32 / 8.0), f64::from(z as f32 / 8.0))
                * 8.0;
            adjusted -= (v + y as f32 - snow_level as f32) * 0.05 / 40.0;
        }
        adjusted
    }
}
