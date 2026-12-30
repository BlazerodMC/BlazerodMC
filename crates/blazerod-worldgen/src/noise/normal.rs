//! `NormalNoise`: the parameters of the `worldgen/noise` registry and the two ways of
//! drawing a noise from them.

use std::fmt;

use serde_json::Value;

use super::{NoiseStack, PerlinNoise};
use crate::random::RandomSource;

/// The ratio between the frequencies of the two stacks.
const SECOND_FREQUENCY: f64 = 1.018_126_888_217_522_7;

/// The parameters of a noise (`NormalNoise.Parameters`), as found in the data.
#[derive(Clone, Debug, PartialEq)]
pub struct NoiseParameters {
    base_amplitude: f64,
    base_octave: i32,
    octave_count: u32,
    /// Empty, or one factor per octave.
    modifiers: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParameterError(&'static str);

impl fmt::Display for ParameterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "noise parameters refused: {}", self.0)
    }
}

impl std::error::Error for ParameterError {}

impl NoiseParameters {
    /// Reads a `worldgen/noise/*.json` file, with the bounds of vanilla's codec.
    ///
    /// `normalize` is only supported as `true`, the sole value found in vanilla data.
    pub fn from_json(json: &str) -> Result<Self, ParameterError> {
        let value: Value = serde_json::from_str(json).map_err(|_| ParameterError("JSON"))?;
        let number = |key| value.get(key).map(|v: &Value| v.as_f64());
        let integer = |key| value.get(key).map(|v: &Value| v.as_i64());
        let base_amplitude = number("base_amplitude")
            .unwrap_or(Some(1.0))
            .filter(|a| (f64::from(1.0e-5_f32)..=1.0e6).contains(a))
            .ok_or(ParameterError("base_amplitude"))?;
        let base_octave = integer("base_octave")
            .flatten()
            .filter(|o| (-32..=32).contains(o))
            .ok_or(ParameterError("base_octave"))?;
        let octave_count = integer("octave_count")
            .unwrap_or(Some(1))
            .filter(|c| (1..=32).contains(c))
            .ok_or(ParameterError("octave_count"))?;
        if value
            .get("normalize")
            .is_some_and(|v| v != &Value::Bool(true))
        {
            return Err(ParameterError("normalize other than true, not supported"));
        }
        let modifiers = match value.get("amplitude_modifiers") {
            None => Vec::new(),
            Some(list) => list
                .as_array()
                .and_then(|list| {
                    let valid = |m: &Value| m.as_f64().filter(|m| (0.0..=1.0e6).contains(m));
                    list.iter().map(valid).collect::<Option<Vec<_>>>()
                })
                .filter(|list| list.is_empty() || list.len() == octave_count as usize)
                .ok_or(ParameterError("amplitude_modifiers"))?,
        };
        Ok(Self {
            base_amplitude,
            base_octave: base_octave as i32,
            octave_count: octave_count as u32,
            modifiers,
        })
    }

    /// One octave with the deviation noises had before 1.18 (`createParity` of one
    /// amplitude), as the geodes still ask for.
    pub(crate) fn parity_of_one(base_octave: i32) -> Self {
        let unit = Self {
            base_amplitude: 1.0,
            base_octave,
            octave_count: 1,
            modifiers: Vec::new(),
        };
        // A sixth over the deviation expected of one octave.
        let former = 0.5 * 0.333_333_333_333_333_3 / (0.1 * 2.0);
        Self {
            base_amplitude: former / Self::normalization(&unit.octaves()),
            ..unit
        }
    }

    fn modifier(&self, index: u32) -> f64 {
        self.modifiers.get(index as usize).copied().unwrap_or(1.0)
    }

    /// The non-zero octaves: their number, frequency and amplitude.
    fn octaves(&self) -> Vec<(i32, f64, f64)> {
        let count = self.octave_count as i32;
        let mut frequency = 2.0_f64.powi(self.base_octave);
        let mut amplitude =
            self.base_amplitude * (0.5_f64.powi(-(count - 1)) / (0.5_f64.powi(-count) - 1.0));
        let mut octaves = Vec::new();
        for i in 0..self.octave_count {
            let modifier = self.modifier(i);
            if modifier != 0.0 {
                octaves.push((self.base_octave + i as i32, frequency, amplitude * modifier));
            }
            frequency *= 2.0;
            amplitude *= 0.5;
        }
        octaves
    }

    /// What brings the standard deviation of the sum of both stacks to a third of its
    fn normalization(octaves: &[(i32, f64, f64)]) -> f64 {
        let variance = octaves.iter().fold(0.0, |sum, &(_, _, amplitude)| {
            let deviation = 0.270_224_783_124_521_1 * amplitude.abs();
            sum + deviation * deviation
        });
        let deviation = variance.sqrt();
        if deviation == 0.0 {
            return 0.0;
        }
        let target = compensated_sum(octaves.iter().map(|o| o.2.abs()));
        target * (1.0 / 3.0) / (deviation * 2.0_f64.sqrt())
    }

    /// The bound of `|value|` that vanilla gives this noise (`range`). Compiling `min`,
    /// `max` and `clamp` relies on it.
    pub(crate) fn bound(&self) -> f32 {
        let amplitude = compensated_sum(self.octaves().iter().map(|o| o.2.abs()));
        (amplitude * (1.0 / 3.0) * 6.0) as f32
    }

    /// The noise of a current world (`create`). `random` is the generator of the noise name.
    pub fn create(&self, random: &mut impl RandomSource) -> NoiseStack<PerlinNoise> {
        let factories = [random.fork_positional(), random.fork_positional()];
        let octaves = self.octaves();
        let normalization = Self::normalization(&octaves);
        NoiseStack::new(octaves.iter().flat_map(|&(octave, frequency, amplitude)| {
            let name = format!("octave_{octave}");
            let value = (normalization * amplitude) as f32;
            [(0, frequency), (1, frequency * SECOND_FREQUENCY)].map(|(pile, frequency)| {
                let noise = PerlinNoise::new(&mut factories[pile].from_hash_of(&name));
                (noise, frequency, value)
            })
        }))
    }

    /// The old initialisation, kept for the two Nether biome noises
    /// (`createForLegacyNetherBiome`, `LegacyFbmInitializer`).
    pub fn create_legacy_nether(
        &self,
        random: &mut impl RandomSource,
    ) -> Result<NoiseStack<PerlinNoise>, ParameterError> {
        let value = (Self::normalization(&self.octaves()) * self.base_amplitude) as f32;
        let mut stack = NoiseStack::new([]);
        for frequency in [1.0, SECOND_FREQUENCY] {
            stack.append(self.legacy_stack(random)?, frequency, value);
        }
        Ok(stack)
    }

    /// Octaves are drawn one after the other from the same generator: octave 0 first,
    /// then going down.
    fn legacy_stack(
        &self,
        random: &mut impl RandomSource,
    ) -> Result<NoiseStack<PerlinNoise>, ParameterError> {
        let count = self.octave_count as i32;
        let zero = -self.base_octave;
        if zero < count - 1 {
            return Err(ParameterError("positive octaves, legacy initialisation"));
        }
        let mut noises: Vec<Option<PerlinNoise>> = vec![None; count as usize];
        let first = PerlinNoise::new(random);
        if zero < count && self.modifier(zero as u32) != 0.0 {
            noises[zero as usize] = Some(first);
        }
        for i in (0..zero).rev() {
            if i < count && self.modifier(i as u32) != 0.0 {
                noises[i as usize] = Some(PerlinNoise::new(random));
            } else {
                // What the octave would have drawn: 3 offsets and 256 permutations.
                random.consume(262);
            }
        }
        let wanted = (0..self.octave_count).filter(|&i| self.modifier(i) != 0.0);
        if noises.iter().flatten().count() != wanted.count() {
            return Err(ParameterError("missing octaves, legacy initialisation"));
        }
        let mut frequency = 2.0_f64.powi(-zero);
        let mut factor = 2.0_f64.powi(count - 1) / (2.0_f64.powi(count) - 1.0);
        let mut layers = Vec::new();
        for (i, noise) in (0..).zip(noises) {
            if let Some(noise) = noise {
                layers.push((noise, frequency, (factor * self.modifier(i)) as f32));
            }
            frequency *= 2.0;
            factor /= 2.0;
        }
        Ok(NoiseStack::new(layers))
    }
}

/// The compensated (Kahan) sum of Java's `DoubleStream.sum`.
fn compensated_sum(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, compensation) = values.fold((0.0, 0.0), |(sum, compensation), value| {
        let corrected: f64 = value - compensation;
        let next = sum + corrected;
        (next, (next - sum) - corrected)
    });
    sum - compensation
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `jagged` amplitude: without `float_roundtrip` it is read one bit off.
    #[test]
    fn numbers_are_read_like_java() {
        let json = r#"{"base_amplitude": 1.0383104856073737, "base_octave": -3}"#;
        let parameters = NoiseParameters::from_json(json).unwrap();
        assert_eq!(
            parameters.base_amplitude.to_bits(),
            1.038_310_485_607_373_7_f64.to_bits()
        );
        let above = r#"{"base_amplitude": 1000000.0000000001, "base_octave": -3}"#;
        assert!(NoiseParameters::from_json(above).is_err());
    }

    /// `DoubleStream.sum` results (JDK 25) where a naive sum, a Kahan sum that adds the
    /// compensation instead of subtracting it, or one that drops it, differ.
    #[test]
    fn compensated_sum_matches_java() {
        let tiny = f64::EPSILON / 2.0;
        let cases: [(&[f64], f64); 5] = [
            (&[0.1, 0.2, 0.025, 0.1125, 0.05625, 0.003125, 0.003125], 0.5),
            (&[0.1, 0.05, 0.2, 0.1, 0.05], 0.5),
            (&[0.1, 0.05, 0.2, 0.1, 0.025, 0.025], 0.5),
            (&[1.0, tiny, tiny, tiny, tiny], 1.000_000_000_000_000_4),
            (&[2.75 * f64::EPSILON, 2.0], 2.0 + 4.0 * f64::EPSILON),
        ];
        for (values, expected) in cases {
            let sum = compensated_sum(values.iter().copied());
            assert_eq!(sum.to_bits(), expected.to_bits(), "{values:?}");
        }
    }
}
