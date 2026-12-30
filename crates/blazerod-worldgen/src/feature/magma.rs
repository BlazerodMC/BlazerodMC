//! `underwater_magma`: magma blocks set into the floor under water, only where no side of
//! them nor the bottom can be seen.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{Level, invalid, survival};
use crate::{density::LoadError, random::RandomSource, region::Region};

const HORIZONTAL: [usize; 4] = [2, 5, 3, 4];

#[derive(Debug)]
pub struct Magma {
    /// How far down the floor is looked for, the origin included.
    search: i32,
    radius: i32,
    probability: f32,
}

impl Magma {
    pub(super) fn from_json(json: &Value) -> Result<Self, LoadError> {
        let bad = |name: &str| invalid(format!("underwater_magma: invalid {name}"));
        let whole = |name: &str, most: i64| {
            let number = json[name].as_i64().filter(|n| (0..=most).contains(n));
            number.and_then(|n| i32::try_from(n).ok())
        };
        let Some(search) = whole("floor_search_range", 512) else {
            return bad("floor_search_range");
        };
        let Some(radius) = whole("placement_radius_around_floor", 64) else {
            return bad("placement_radius_around_floor");
        };
        let probability = json["placement_probability_per_valid_position"].as_f64();
        let Some(probability) = probability.filter(|p| (0.0..=1.0).contains(p)) else {
            return bad("placement_probability_per_valid_position");
        };
        Ok(Self {
            search,
            radius,
            probability: probability as f32,
        })
    }

    /// The blocks of the column, then each block of the cube with its five neighbours.
    pub(super) fn cost(&self) -> u64 {
        let side = 2 * u64::from(self.radius.unsigned_abs()) + 1;
        u64::from(self.search.unsigned_abs()) + side.saturating_pow(3).saturating_mul(6)
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        let Some(floor) = self.floor(region, origin) else {
            return false;
        };
        let [x, _, z] = origin;
        let around = -self.radius..=self.radius;
        let mut placed = false;
        // One draw for each block of the cube, `x` fastest; what is laid counts for the
        // blocks after it.
        for dz in around.clone() {
            for dy in around.clone() {
                for dx in around.clone() {
                    let at = [x.wrapping_add(dx), floor + dy, z.wrapping_add(dz)];
                    if random.next_float() < self.probability && hidden(region, at) {
                        region.set_block(at, Block::MAGMA_BLOCK.default_state(), 2);
                        placed = true;
                    }
                }
            }
        }
        placed
    }

    /// The first block under the water of the origin which is not water.
    fn floor(&self, region: &Region<'_>, [x, y, z]: [i32; 3]) -> Option<i32> {
        let water = |y: i32| region.block([x, y, z]).block() == Block::WATER;
        if !water(y) {
            return None;
        }
        let mut at = y;
        for _ in 1..self.search {
            if !water(at) {
                break;
            }
            at -= 1;
        }
        (!water(at)).then_some(at)
    }
}

/// A block which may turn to magma: not air nor water, with a full face against it below
/// and on each side.
fn hidden(region: &Region<'_>, [x, y, z]: [i32; 3]) -> bool {
    let there = region.block([x, y, z]);
    if there.air() || there.block() == Block::WATER {
        return false;
    }
    let covers = |face: usize| {
        let step = survival::STEPS[face].1;
        let next = [x + step[0], y + step[1], z + step[2]];
        occludes(region.block(next), face ^ 1)
    };
    covers(0) && HORIZONTAL.into_iter().all(covers)
}

/// Whether the face of the occlusion shape towards `face` is the whole square.
fn occludes(state: BlockState, face: usize) -> bool {
    state.can_occlude() && survival::face_is_full(state.occlusion_shape(), face)
}
