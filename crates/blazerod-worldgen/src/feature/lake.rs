//! `lake` (`LakeFeature`): a pool in a hollow of a few overlapping ellipsoids, air
//! above, a wall of rock around.

use blazerod_data::{Block, BlockState};
use serde_json::Value;

use super::{
    Level, Loader, freeze::Freeze, mark_above, offset_by, predicate, predicate::Predicate,
    state::StateProvider,
};
use crate::{density::LoadError, random::RandomSource, region::Region};

/// The box the hollow is dug in: 16 by 16 columns of 8 blocks, the fluid in the lower 4.
const SIDE: i32 = 16;
const HEIGHT: i32 = 8;
const LEVEL: i32 = 4;
const CELLS: usize = (SIDE * SIDE * HEIGHT) as usize;

#[derive(Debug)]
pub struct Lake {
    fluid: StateProvider,
    barrier: StateProvider,
    place: Predicate,
    replace_with_fluid: Predicate,
    replace_with_barrier: Predicate,
    /// `#minecraft:water`, the fluids which freeze.
    water: &'static [u16],
    freeze: Freeze,
}

/// The blocks of the box which are hollow.
struct Hollow([bool; CELLS]);

impl Hollow {
    fn index([x, y, z]: [i32; 3]) -> usize {
        ((x * SIDE + z) * HEIGHT + y) as usize
    }

    fn has(&self, pos @ [x, y, z]: [i32; 3]) -> bool {
        (0..SIDE).contains(&x)
            && (0..HEIGHT).contains(&y)
            && (0..SIDE).contains(&z)
            && self.0[Self::index(pos)]
    }

    /// Whether the block is not hollow and touches one which is.
    fn walls(&self, pos: [i32; 3]) -> bool {
        const SIDES: [[i32; 3]; 6] = [
            [1, 0, 0],
            [-1, 0, 0],
            [0, 0, 1],
            [0, 0, -1],
            [0, 1, 0],
            [0, -1, 0],
        ];
        !self.has(pos) && SIDES.iter().any(|&side| self.has(offset_by(pos, side)))
    }

    /// Four to seven ellipsoids.
    fn dig(random: &mut impl RandomSource) -> Self {
        let mut hollow = Self([false; CELLS]);
        for _ in 0..random.next_int_bounded(4) + 4 {
            let size = [(6.0, 3.0), (4.0, 2.0), (6.0, 3.0)]
                .map(|(range, least)| random.next_double() * range + least);
            let [xr, yr, zr] = size;
            let center = [
                random.next_double() * (16.0 - xr - 2.0) + 1.0 + xr / 2.0,
                random.next_double() * (8.0 - yr - 4.0) + 2.0 + yr / 2.0,
                random.next_double() * (16.0 - zr - 2.0) + 1.0 + zr / 2.0,
            ];
            for x in 1..SIDE - 1 {
                for z in 1..SIDE - 1 {
                    for y in 1..HEIGHT - 1 {
                        let at = [x, y, z];
                        let far: f64 = (0..3)
                            .map(|a| (f64::from(at[a]) - center[a]) / (size[a] / 2.0))
                            .map(|d| d * d)
                            .sum();
                        hollow.0[Self::index(at)] |= far < 1.0;
                    }
                }
            }
        }
        hollow
    }
}

/// The blocks of the box, x first, then z, then up.
fn cells() -> impl Iterator<Item = [i32; 3]> {
    (0..SIDE).flat_map(|x| (0..SIDE).flat_map(move |z| (0..HEIGHT).map(move |y| [x, y, z])))
}

/// `liquid`, a property of these blocks.
fn liquid(state: BlockState) -> bool {
    [Block::WATER, Block::LAVA, Block::BUBBLE_COLUMN].contains(&state.block())
}

impl Lake {
    pub(super) fn from_json(json: &Value, loader: &Loader) -> Result<Self, LoadError> {
        let provider = |key: &str| StateProvider::from_json(&json[key], loader);
        let test = |key: &str| Predicate::from_json(&json[key], loader);
        Ok(Self {
            fluid: provider("fluid")?,
            barrier: provider("barrier")?,
            place: test("can_place_feature")?,
            replace_with_fluid: test("can_replace_with_air_or_fluid")?,
            replace_with_barrier: test("can_replace_with_barrier")?,
            water: predicate::tag("minecraft:fluid", "minecraft:water")?,
            freeze: Freeze::from_loader(loader)?,
        })
    }

    pub(super) fn place(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        origin: [i32; 3],
    ) -> bool {
        if origin[1] <= region.min_y().saturating_add(LEVEL) {
            return false;
        }
        let corner = offset_by(origin, [-SIDE / 2, -LEVEL, -SIDE / 2]);
        let hollow = Hollow::dig(random);
        let fluid = self.fluid.state(region, random, corner);
        // Liquid above the level or nothing to hold the fluid below: no lake.
        let broken = cells().filter(|&at| hollow.walls(at)).any(|at| {
            let pos = offset_by(corner, at);
            let state = region.block(pos);
            let open = if at[1] >= LEVEL {
                liquid(state)
            } else {
                !state.legacy_solid() && state != fluid
            };
            open || !self.place.test(region, pos)
        });
        if broken {
            return false;
        }
        for at in cells().filter(|&at| hollow.has(at)) {
            let pos = offset_by(corner, at);
            if !self.replace_with_fluid.test(region, pos) {
                continue;
            }
            if at[1] >= LEVEL {
                region.set_block(pos, Block::CAVE_AIR.default_state(), 2);
                region.schedule_block_tick(pos, Block::CAVE_AIR);
                mark_above(region, pos);
            } else {
                region.set_block(pos, fluid, 2);
            }
        }
        self.wall(region, random, corner, &hollow);
        if self.water.contains(&fluid.fluid().id()) {
            for [x, z] in (0..SIDE).flat_map(|x| (0..SIDE).map(move |z| [x, z])) {
                let pos = offset_by(corner, [x, LEVEL, z]);
                if self.freeze.freezes_at(region, pos) && self.replace_with_fluid.test(region, pos)
                {
                    region.set_block(pos, Block::ICE.default_state(), 2);
                }
            }
        }
        true
    }

    /// The barrier in the place of the solid blocks around; above the level, of half of
    /// them.
    fn wall(
        &self,
        region: &mut Region<'_>,
        random: &mut impl RandomSource,
        corner: [i32; 3],
        hollow: &Hollow,
    ) {
        let barrier = self.barrier.state(region, random, corner);
        if barrier.air() {
            return;
        }
        for at in cells().filter(|&at| hollow.walls(at)) {
            if at[1] >= LEVEL && random.next_int_bounded(2) == 0 {
                continue;
            }
            let pos = offset_by(corner, at);
            if region.block(pos).legacy_solid() && self.replace_with_barrier.test(region, pos) {
                region.set_block(pos, barrier, 2);
                mark_above(region, pos);
            }
        }
    }

    /// Seven ellipsoids at most over the box, and three passes over it.
    pub(super) fn cost(&self) -> u64 {
        let tests = [
            &self.place,
            &self.replace_with_fluid,
            &self.replace_with_barrier,
        ];
        let each = tests
            .iter()
            .fold(4_u64, |sum, test| sum.saturating_add(test.cost()));
        (CELLS as u64)
            .saturating_mul(7)
            .saturating_add((CELLS as u64).saturating_mul(each))
            .saturating_add(self.fluid.cost())
            .saturating_add(self.barrier.cost())
    }
}
