//! `coral_tree` and `coral_claw` (`CoralTreeFeature`, `CoralClawFeature`): a shape drawn
//! with another feature, one block of coral at a time.

use std::sync::Arc;

use serde_json::Value;

use super::{Loader, Nested, offset_by, shuffle};
use crate::{density::LoadError, random::RandomSource, region::Region};

/// North, east, south and west: each is a quarter turn clockwise from the one before.
const AROUND: [[i32; 3]; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];
const UP: [i32; 3] = [0, 1, 0];

/// The most times a shape places its feature: a trunk of 3 and 4 branches of 6 for a
/// tree, less for a claw.
const MOST_PLACED: u64 = 3 + 4 * 6;

#[derive(Debug)]
pub struct Coral {
    claw: bool,
    feature: Arc<Nested>,
}

impl Coral {
    pub(super) fn from_json(
        json: &Value,
        loader: &mut Loader,
        claw: bool,
    ) -> Result<Self, LoadError> {
        let feature = loader.nested(&json["feature"])?;
        Ok(Self { claw, feature })
    }

    pub(super) fn cost(&self) -> u64 {
        self.feature.work().saturating_mul(MOST_PLACED)
    }

    pub(super) fn depth(&self) -> u32 {
        self.feature.depth() + 1
    }

    pub(super) fn place<R: RandomSource>(
        &self,
        region: &mut Region<'_>,
        random: &mut R,
        origin: [i32; 3],
    ) -> bool {
        match self.claw {
            true => self.claw(region, random, origin),
            false => self.tree(region, random, origin),
        }
    }

    /// Places up to `most` blocks in a line from `pos`, up to the first refusal, and
    /// gives how many there are. `step` says where to go from the `n`th of them.
    fn line<R: RandomSource>(
        &self,
        region: &mut Region<'_>,
        random: &mut R,
        mut pos: [i32; 3],
        most: i32,
        mut step: impl FnMut(&mut R, i32) -> [i32; 3],
    ) -> i32 {
        for placed in 0..most {
            if !self.feature.place(region, random, pos) {
                return placed;
            }
            pos = offset_by(pos, step(random, placed + 1));
        }
        most
    }

    /// A trunk of one to three, and unless it was stopped, two to four branches from
    /// beside its top. A branch rises, and steps away from the trunk after its first
    /// block, then now and then, never twice within two blocks.
    fn tree<R: RandomSource>(
        &self,
        region: &mut Region<'_>,
        random: &mut R,
        origin: [i32; 3],
    ) -> bool {
        let height = random.next_int_bounded(3) + 1;
        if self.line(region, random, origin, height, |_, _| UP) < height {
            return true;
        }
        let top = offset_by(origin, [0, height, 0]);
        let branches = random.next_int_bounded(3) as usize + 2;
        let mut directions = AROUND;
        shuffle(&mut directions, random);
        for &[x, _, z] in &directions[..branches] {
            let length = random.next_int_bounded(5) + 2;
            let mut since = 0;
            let start = offset_by(top, [x, 0, z]);
            self.line(region, random, start, length, |random, placed| {
                since += 1;
                let away = placed == 1 || since >= 2 && random.next_float() < 0.25;
                if !away {
                    return UP;
                }
                since = 0;
                [x, 1, z]
            });
        }
        true
    }

    /// A block at the origin, without which there is nothing, then two or three fingers:
    /// one may go straight on, the others start to a side and higher. Each has a short
    /// first part, then turns or goes on the way of the claw, climbing now and then.
    fn claw<R: RandomSource>(
        &self,
        region: &mut Region<'_>,
        random: &mut R,
        origin: [i32; 3],
    ) -> bool {
        if !self.feature.place(region, random, origin) {
            return false;
        }
        let way = random.next_int_bounded(4) as usize;
        let fingers = random.next_int_bounded(2) as usize + 2;
        // Straight on, to the right and to the left.
        let mut sides = [0, 1, 3].map(|turn| (way + turn) % 4);
        shuffle(&mut sides, random);
        for &side in &sides[..fingers] {
            let first = random.next_int_bounded(2) + 1;
            let mut start = offset_by(origin, AROUND[side]);
            let (along, ahead) = if side == way {
                (AROUND[side], random.next_int_bounded(3) + 2)
            } else {
                start = offset_by(start, UP);
                let along = [AROUND[side], UP][random.next_int_bounded(2) as usize];
                (along, random.next_int_bounded(3) + 3)
            };
            let placed = self.line(region, random, start, first, |_, _| along);
            // The rest leaves from above the last block of the first part; from above
            // the block before its start if it has none.
            let last = offset_by(start, along.map(|step| step * (placed - 1)));
            let [x, _, z] = AROUND[way];
            let from = offset_by(last, [x, 1, z]);
            self.line(region, random, from, ahead, |random, _| {
                let climbs = random.next_float() < 0.25;
                [x, i32::from(climbs), z]
            });
        }
        true
    }
}
