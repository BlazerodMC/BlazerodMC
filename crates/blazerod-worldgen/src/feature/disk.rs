//! `disk` (`DiskFeature`): sand, clay and gravel in round patches.

use serde_json::Value;

use super::{Loader, invalid, mark_above, offset_by, predicate::Predicate, state::StateProvider};
use crate::{density::LoadError, provider::IntProvider, random::RandomSource, region::Region};

#[derive(Debug)]
pub struct Disk {
    provider: StateProvider,
    target: Predicate,
    radius: IntProvider,
    half_height: i32,
}

impl Disk {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        let radius = IntProvider::from_json(&json["radius"])
            .filter(|radius| radius.bounds()[0] >= 0 && radius.most() <= 8);
        let Some(radius) = radius else {
            return invalid("disk: invalid radius");
        };
        let half_height = json["half_height"].as_i64().filter(|h| (0..=4).contains(h));
        let Some(half_height) = half_height else {
            return invalid("disk: invalid half_height");
        };
        Ok(Self {
            provider: StateProvider::from_json(&json["state_provider"], loader)?,
            target: Predicate::from_json(&json["target"], loader)?,
            radius,
            half_height: half_height as i32,
        })
    }

    pub(super) fn cost(&self) -> u64 {
        let across = 2 * self.radius.most().max(0) as u64 + 1;
        let blocks = across * across * (2 * self.half_height as u64 + 1);
        let each = self.target.cost().saturating_add(self.provider.cost());
        blocks.saturating_mul(each.saturating_add(1))
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let r = self.radius.sample(random);
        let mut placed = false;
        // `BlockPos.betweenClosed`: x first, then z.
        for z in -r..=r {
            for x in -r..=r {
                if x * x + z * z <= r * r {
                    placed |= self.column(region, random, offset_by(origin, [x, 0, z]));
                }
            }
        }
        placed
    }

    /// From the top down. Above the highest of each run set, the blocks are marked.
    fn column(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        [x, y, z]: [i32; 3],
    ) -> bool {
        let (mut placed, mut above) = (false, false);
        for dy in (-self.half_height..=self.half_height).rev() {
            let pos = [x, y.wrapping_add(dy), z];
            if !self.target.test(region, pos) {
                above = false;
                continue;
            }
            let Some(state) = self.provider.optional(region, random, pos) else {
                continue;
            };
            region.set_block(pos, state, 2);
            if !above {
                mark_above(region, pos);
            }
            (placed, above) = (true, true);
        }
        placed
    }
}
