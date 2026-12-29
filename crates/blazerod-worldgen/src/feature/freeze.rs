//! `freeze_top_layer` (`SnowAndFreezeFeature`): ice on the water and snow on the ground
//! of the cold places.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{Heightmap, Level, Loader, invalid, survival::Survival};
use crate::{
    climate::Climate, density::LoadError, random::RandomSource, region::Region, terrain::Biome,
};

/// What a biome says of what falls in it.
#[derive(Debug)]
struct Weather {
    temperature: f32,
    frozen: bool,
    precipitation: bool,
}

#[derive(Debug)]
pub struct Freeze {
    /// By biome index.
    biomes: Vec<Weather>,
    climate: Climate,
    sea_level: i32,
    /// Where a snow layer stays.
    snow: Survival,
}

impl Freeze {
    pub(super) fn from_loader(loader: &Loader) -> Result<Self, LoadError> {
        let weather = |biome: &Biome| {
            let entry = loader.registries.biome(&biome.name);
            let falls = entry.and_then(|json: &Value| json["has_precipitation"].as_bool());
            // `Biome.ClimateSettings`: required.
            let Some(precipitation) = falls else {
                let name = &biome.name;
                return invalid(format!("{name}: invalid has_precipitation"));
            };
            Ok(Weather {
                temperature: biome.temperature,
                frozen: biome.frozen,
                precipitation,
            })
        };
        let Some(snow) = Survival::of(Block::SNOW)? else {
            return invalid("freeze_top_layer: no rule for snow");
        };
        Ok(Self {
            biomes: loader
                .biomes
                .iter()
                .map(weather)
                .collect::<Result<_, _>>()?,
            climate: Climate::new(),
            sea_level: loader.sea_level,
            snow,
        })
    }

    /// Whether it is cold enough there for the snow of this biome.
    fn cold(&self, weather: &Weather, pos: [i32; 3]) -> bool {
        let Weather {
            temperature,
            frozen,
            ..
        } = *weather;
        let at = self
            .climate
            .temperature(temperature, frozen, pos, self.sea_level);
        at < 0.15
    }

    /// `shouldFreeze`, without the neighbours: a source of water. The light of blocks is
    /// not computed yet when features run.
    fn freezes(&self, region: &Region<'_>, weather: &Weather, pos: [i32; 3]) -> bool {
        if !self.cold(weather, pos) || !region.holds(pos[1]) {
            return false;
        }
        let state = region.block(pos);
        state.block() == Block::WATER && state.fluid_amount() == 8 && !state.fluid_falling()
    }

    /// `shouldFreeze` of the biome at `pos`, without the neighbours.
    pub(super) fn freezes_at(&self, region: &Region<'_>, pos: [i32; 3]) -> bool {
        let biome = usize::from(region.biome(pos));
        let weather = self.biomes.get(biome);
        weather.is_some_and(|weather| self.freezes(region, weather, pos))
    }

    /// `shouldSnow`.
    fn snows(&self, region: &Region<'_>, weather: &Weather, pos: [i32; 3]) -> bool {
        if !weather.precipitation || !self.cold(weather, pos) || !region.holds(pos[1]) {
            return false;
        }
        let state: BlockState = region.block(pos);
        (state.air() || state.block() == Block::SNOW)
            && self.snow.survives(region, Block::SNOW.default_state(), pos)
    }

    /// The 256 columns from `origin`, whatever its height.
    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        _: &mut impl RandomSource,
        [ox, _, oz]: [i32; 3],
    ) -> bool {
        for dx in 0..16 {
            for dz in 0..16 {
                let [x, z] = [ox.wrapping_add(dx), oz.wrapping_add(dz)];
                let y = region.height(Heightmap::MotionBlocking, x, z);
                let (top, below) = ([x, y, z], [x, y.wrapping_sub(1), z]);
                let biome = usize::from(region.biome(top));
                let Some(weather) = self.biomes.get(biome) else {
                    continue;
                };
                if self.freezes(region, weather, below) {
                    region.set_block(below, Block::ICE.default_state(), 2);
                }
                if self.snows(region, weather, top) {
                    region.set_block(top, Block::SNOW.default_state(), 2);
                    let ground = region.block(below);
                    if let Some(snowy) = ground.with_property("snowy", "true") {
                        region.set_block(below, snowy, 2);
                    }
                }
            }
        }
        true
    }

    /// The columns, a few blocks each.
    pub(super) fn cost() -> u64 {
        256 * 16
    }
}
