//! `spike`: a pointed column of one block, such as the ice spikes, sometimes far up on a
//! thin pillar.

use blazerod_data::BlockState;
use serde_json::Value;

use super::{
    Level, Loader, offset_by,
    predicate::{Predicate, block_state},
};
use crate::{density::LoadError, random::RandomSource, region::Region};

/// The most blocks a world is high: the longest way down, to the ground and to the foot.
const HIGHEST_WORLD: u64 = 4064;

/// The pillar goes no lower, whatever is there.
const FOOT: i32 = 50;

#[derive(Debug)]
pub struct Spike {
    state: BlockState,
    on: Predicate,
    replace: Predicate,
}

impl Spike {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        Ok(Self {
            state: block_state(&json["state"])?,
            on: Predicate::from_json(&json["can_place_on"], loader)?,
            replace: Predicate::from_json(&json["can_replace"], loader)?,
        })
    }

    /// The way down to the ground, at most ten layers of seven blocks by seven above and
    /// below the middle, and nine columns as deep as the world.
    pub(super) fn cost(&self) -> u64 {
        let each = self.replace.cost().saturating_add(1);
        let body = each.saturating_mul(2 * 10 * 7 * 7);
        let pillar = each.saturating_mul(9 * HIGHEST_WORLD);
        let down = HIGHEST_WORLD.saturating_add(self.on.cost());
        down.saturating_add(body).saturating_add(pillar)
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        mut origin: [i32; 3],
    ) -> bool {
        while region.block(origin).air() && origin[1] > region.min_y() + 2 {
            origin[1] -= 1;
        }
        if !self.on.test(region, origin) {
            return false;
        }
        origin[1] += random.next_int_bounded(4);
        let height = random.next_int_bounded(4) + 7;
        let width = height / 4 + random.next_int_bounded(2);
        if width > 1 && random.next_int_bounded(60) == 0 {
            origin[1] += 10 + random.next_int_bounded(30);
        }
        self.body(region, random, origin, [height, width]);
        self.pillar(region, random, origin, (width - 1).clamp(0, 1));
        true
    }

    /// Layers which narrow upwards, ragged at their edges, each wide one with its mirror
    /// below the origin.
    fn body(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        [height, width]: [i32; 2],
    ) {
        for up in 0..height {
            let scale = (1.0 - up as f32 / height as f32) * width as f32;
            let reach = scale.ceil() as i32;
            for x in -reach..=reach {
                let dx = x.abs() as f32 - 0.25;
                for z in -reach..=reach {
                    let dz = z.abs() as f32 - 0.25;
                    if (x, z) != (0, 0) && dx * dx + dz * dz > scale * scale {
                        continue;
                    }
                    // Only a block of the edge is drawn for.
                    let edge = x.abs() == reach || z.abs() == reach;
                    if edge && random.next_float() > 0.75 {
                        continue;
                    }
                    self.put(region, offset_by(origin, [x, up, z]));
                    if up != 0 && reach > 1 {
                        self.put(region, offset_by(origin, [x, -up, z]));
                    }
                }
            }
        }
    }

    fn put(&self, region: &mut Region<'_>, pos: [i32; 3]) {
        if region.block(pos).air() || self.replace.test(region, pos) {
            region.set_block(pos, self.state, 3);
        }
    }

    /// The columns under the origin, broken by gaps below their first fifty blocks; those
    /// at the corners break off sooner.
    fn pillar(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
        width: i32,
    ) {
        for x in -width..=width {
            for z in -width..=width {
                let mut pos = offset_by(origin, [x, -1, z]);
                let mut run = 50;
                if x.abs() == 1 && z.abs() == 1 {
                    run = random.next_int_bounded(5);
                }
                while pos[1] > FOOT {
                    let state = region.block(pos);
                    if !state.air() && !self.replace.test(region, pos) && state != self.state {
                        break;
                    }
                    region.set_block(pos, self.state, 3);
                    pos[1] -= 1;
                    run -= 1;
                    if run <= 0 {
                        pos[1] -= random.next_int_bounded(5) + 1;
                        run = random.next_int_bounded(5);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use blazerod_data::Block;

    use super::*;

    /// The predicates are asked at every block of the layers and of the nine columns.
    #[test]
    fn the_layers_and_the_pillar_are_counted() {
        let two = || Predicate::AllOf(vec![Predicate::True, Predicate::True]);
        let spike = Spike {
            state: Block::PACKED_ICE.default_state(),
            on: two(),
            replace: two(),
        };
        assert_eq!(spike.cost(), 4064 + 3 + 4 * (980 + 9 * 4064));
    }
}
