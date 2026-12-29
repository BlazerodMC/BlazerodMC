//! The pillars of eroded badlands and the icebergs of frozen oceans
//! (`SurfaceExtensions`), which the material rule cannot describe.

use super::Substance;
use crate::{
    density::LoadError,
    noise::{Noise, NoiseStack, PerlinNoise},
    random::RandomSource,
};

#[derive(Debug)]
pub(super) struct Extensions {
    badlands_pillar: NoiseStack<PerlinNoise>,
    badlands_roof: NoiseStack<PerlinNoise>,
    badlands_surface: NoiseStack<PerlinNoise>,
    iceberg_pillar: NoiseStack<PerlinNoise>,
    iceberg_roof: NoiseStack<PerlinNoise>,
    iceberg_surface: NoiseStack<PerlinNoise>,
}

/// An iceberg, of the column it floats in.
pub(super) struct Iceberg {
    /// The blocks above `bottom` and below `top` may be ice.
    pub bottom: i32,
    pub top: i32,
    pub max_snow_depth: u32,
    pub min_snow_height: i32,
}

/// The value of a noise at a column, its coordinates multiplied by `scale`.
fn at(noise: &NoiseStack<PerlinNoise>, [x, z]: [i32; 2], scale: f64) -> f32 {
    noise.sample(f64::from(x) * scale, 0.0, f64::from(z) * scale)
}

impl Extensions {
    pub fn new(
        noise: impl Fn(&str) -> Result<NoiseStack<PerlinNoise>, LoadError>,
    ) -> Result<Self, LoadError> {
        Ok(Self {
            badlands_pillar: noise("minecraft:badlands_pillar")?,
            badlands_roof: noise("minecraft:badlands_pillar_roof")?,
            badlands_surface: noise("minecraft:badlands_surface")?,
            iceberg_pillar: noise("minecraft:iceberg_pillar")?,
            iceberg_roof: noise("minecraft:iceberg_pillar_roof")?,
            iceberg_surface: noise("minecraft:iceberg_surface")?,
        })
    }

    /// `extendErodedBadlands`: the column with its pillar and the index of its highest
    /// block, if the pillar raises it. `column` starts at `min_y`, `top` is the index of
    /// its highest block, -1 without one.
    pub fn raise(
        &self,
        position: [i32; 2],
        column: &[Substance],
        min_y: i32,
        top: i32,
        fluid_is_water: bool,
    ) -> Option<(Vec<Substance>, i32)> {
        let surface = (f64::from(at(&self.badlands_surface, position, 1.0)) * 8.25).abs();
        let pillar = f64::from(at(&self.badlands_pillar, position, 0.2) * 15.0);
        let buffer = surface.min(pillar);
        if buffer <= 0.0 {
            return None;
        }
        let floor = (f64::from(at(&self.badlands_roof, position, 0.75)) * 1.5).abs();
        let extension = 64.0 + (buffer * buffer * 2.5).min((floor * 50.0).ceil() + 24.0);
        // The index of the block the pillar starts from, within the column.
        let start = (extension.floor() as i32)
            .saturating_sub(min_y)
            .min(column.len() as i32 - 1);
        if top + 1 > start {
            return None;
        }
        let start = usize::try_from(start).ok()?;
        // No pillar where water lies over the ground.
        for &substance in column[..=start].iter().rev() {
            match substance {
                Substance::Solid => break,
                Substance::DefaultFluid if fluid_is_water => return None,
                _ => {}
            }
        }
        let mut raised = column.to_vec();
        let air = raised[..=start].iter_mut().rev();
        air.take_while(|s| **s == Substance::Air)
            .for_each(|s| *s = Substance::Solid);
        (raised[start] == Substance::Solid).then_some((raised, start as i32))
    }

    /// The first half of `extendFrozenOcean`: whether the column has an iceberg, and its
    /// shape. `melts` is `shouldMeltFrozenOceanIcebergSlightly`.
    pub fn iceberg(
        &self,
        position: [i32; 2],
        sea_level: i32,
        melts: bool,
        random: &mut impl RandomSource,
    ) -> Option<Iceberg> {
        let surface = (f64::from(at(&self.iceberg_surface, position, 1.0)) * 8.25).abs();
        let pillar = f64::from(at(&self.iceberg_pillar, position, 1.28) * 15.0);
        let iceberg = surface.min(pillar);
        if iceberg <= 1.8 {
            return None;
        }
        let roof = (f64::from(at(&self.iceberg_roof, position, 1.17)) * 1.5).abs();
        let mut top = (iceberg * iceberg * 1.2).min((roof * 40.0).ceil() + 14.0);
        if melts {
            top -= 2.0;
        }
        if top <= 2.0 {
            return None;
        }
        let bottom = f64::from(sea_level) - top - 7.0;
        let max_snow_depth = 2 + random.next_int_bounded(4) as u32;
        let min_snow_height = sea_level + 18 + random.next_int_bounded(10);
        Some(Iceberg {
            bottom: bottom as i32,
            top: (top + f64::from(sea_level)) as i32,
            max_snow_depth,
            min_snow_height,
        })
    }
}
