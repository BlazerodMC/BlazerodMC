//! `bamboo` (`BambooFeature`): one stalk, sometimes on a round patch of podzol.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{Heightmap, Level, Loader, invalid, offset_by, predicate};
use crate::{density::LoadError, random::RandomSource, region::Region};

#[derive(Debug)]
pub struct Bamboo {
    probability: f32,
    /// `#supports_bamboo`: where a stalk stays.
    supports: &'static [u16],
    /// `#beneath_bamboo_podzol_replaceable`.
    soil: &'static [u16],
}

impl Bamboo {
    pub(super) fn from_json(json: &Value, _: &Loader) -> Result<Self, LoadError> {
        let probability = json["probability"].as_f64().map(|p| p as f32);
        let Some(probability) = probability.filter(|p| (0.0..=1.0).contains(p)) else {
            return invalid("bamboo: invalid probability");
        };
        Ok(Self {
            probability,
            supports: predicate::tag("minecraft:block", "supports_bamboo")?,
            soil: predicate::tag("minecraft:block", "beneath_bamboo_podzol_replaceable")?,
        })
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        if !region.block(origin).air() {
            return false;
        }
        let below = region.block(offset_by(origin, [0, -1, 0]));
        if !predicate::in_block_tag(self.supports, below) {
            return true;
        }
        let height = random.next_int_bounded(12) + 5;
        if random.next_float() < self.probability {
            self.podzol(region, random.next_int_bounded(4) + 1, origin);
        }
        let trunk = state("none", "0");
        let [x, mut y, z] = origin;
        for _ in 0..height {
            if !region.block([x, y, z]).air() {
                break;
            }
            region.set_block([x, y, z], trunk, 2);
            y = y.wrapping_add(1);
        }
        if y.wrapping_sub(origin[1]) >= 3 {
            let tips = [("large", "1"), ("large", "0"), ("small", "0")];
            for (down, (leaves, stage)) in (0..).zip(tips) {
                region.set_block([x, y.wrapping_sub(down), z], state(leaves, stage), 2);
            }
        }
        true
    }

    fn podzol(&self, region: &mut Region<'_>, radius: i32, [ox, _, oz]: [i32; 3]) {
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if dx * dx + dz * dz > radius * radius {
                    continue;
                }
                let [x, z] = [ox.wrapping_add(dx), oz.wrapping_add(dz)];
                let top = region.height(Heightmap::WorldSurface, x, z);
                let pos = [x, top.wrapping_sub(1), z];
                if predicate::in_block_tag(self.soil, region.block(pos)) {
                    region.set_block(pos, Block::PODZOL.default_state(), 2);
                }
            }
        }
    }

    /// The patch of at most 9 columns across and the stalk.
    pub(super) fn cost() -> u64 {
        9 * 9 + 20
    }
}

/// A block of a grown stalk.
fn state(leaves: &str, stage: &str) -> BlockState {
    let mut state = Block::BAMBOO.default_state();
    for (name, value) in [("age", "1"), ("leaves", leaves), ("stage", stage)] {
        state = state.with_property(name, value).unwrap_or(state);
    }
    state
}
