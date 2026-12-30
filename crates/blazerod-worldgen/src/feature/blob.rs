//! `block_blob`: a boulder of three lumps, set down where something holds it.

use blazerod_data::BlockState;
use serde_json::Value;

use super::{
    Level, Loader, offset_by,
    predicate::{Predicate, block_state},
};
use crate::{density::LoadError, random::RandomSource, region::Region};

/// The most blocks a world is high, and so the longest way down.
const HIGHEST_WORLD: u64 = 4064;

#[derive(Debug)]
pub struct Blob {
    state: BlockState,
    on: Predicate,
}

impl Blob {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        Ok(Self {
            state: block_state(&json["state"])?,
            on: Predicate::from_json(&json["can_place_on"], loader)?,
        })
    }

    /// The way down, then three lumps of at most 27 blocks.
    pub(super) fn cost(&self) -> u64 {
        let down = self.on.cost().saturating_add(1);
        down.saturating_mul(HIGHEST_WORLD).saturating_add(3 * 27)
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        mut origin: [i32; 3],
    ) -> bool {
        let lowest = region.min_y() + 3;
        while origin[1] > lowest && !self.on.test(region, offset_by(origin, [0, -1, 0])) {
            origin[1] -= 1;
        }
        if origin[1] <= lowest {
            return false;
        }
        for _ in 0..3 {
            let [a, b, c] = std::array::from_fn(|_| random.next_int_bounded(2));
            let radius = (a + b + c) as f32 * 0.333 + 0.5;
            let reach = f64::from(radius * radius);
            // `BlockPos.betweenClosed`: x first, then y, then z.
            for z in -c..=c {
                for y in -b..=b {
                    for x in -a..=a {
                        if f64::from(x * x + y * y + z * z) <= reach {
                            region.set_block(offset_by(origin, [x, y, z]), self.state, 3);
                        }
                    }
                }
            }
            let dx = -1 + random.next_int_bounded(2);
            let dy = -random.next_int_bounded(2);
            let dz = -1 + random.next_int_bounded(2);
            origin = offset_by(origin, [dx, dy, dz]);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use blazerod_data::Block;

    use super::*;

    /// The predicate is asked at every block of the way down.
    #[test]
    fn the_way_down_is_counted() {
        let blob = Blob {
            state: Block::STONE.default_state(),
            on: Predicate::AllOf(vec![Predicate::True, Predicate::True]),
        };
        assert_eq!(blob.cost(), (3 + 1) * 4064 + 81);
    }
}
