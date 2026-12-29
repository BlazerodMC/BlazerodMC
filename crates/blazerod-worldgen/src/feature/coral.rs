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

    /// A trunk, then branches which go up and now and then step outwards.
    fn tree<R: RandomSource>(
        &self,
        region: &mut Region<'_>,
        random: &mut R,
        mut pos: [i32; 3],
    ) -> bool {
        for _ in 0..random.next_int_bounded(3) + 1 {
            if !self.feature.place(region, random, pos) {
                return true;
            }
            pos = offset_by(pos, UP);
        }
        let top = pos;
        let branches = random.next_int_bounded(3) as usize + 2;
        let mut directions = AROUND;
        shuffle(&mut directions, random);
        for &outwards in &directions[..branches] {
            let mut pos = offset_by(top, outwards);
            let height = random.next_int_bounded(5) + 2;
            let mut segment = 0;
            for up in 0..height {
                if !self.feature.place(region, random, pos) {
                    break;
                }
                segment += 1;
                pos = offset_by(pos, UP);
                if up == 0 || segment >= 2 && random.next_float() < 0.25 {
                    pos = offset_by(pos, outwards);
                    segment = 0;
                }
            }
        }
        true
    }

    /// Two or three fingers which leave the origin and all end up pointing one way.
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
            let outwards = AROUND[side];
            let sideways = random.next_int_bounded(2) + 1;
            let mut pos = offset_by(origin, outwards);
            let (along, ahead) = if side == way {
                (outwards, random.next_int_bounded(3) + 2)
            } else {
                pos = offset_by(pos, UP);
                let along = [outwards, UP][random.next_int_bounded(2) as usize];
                (along, random.next_int_bounded(3) + 3)
            };
            for _ in 0..sideways {
                if !self.feature.place(region, random, pos) {
                    break;
                }
                pos = offset_by(pos, along);
            }
            // Back to the last block placed, then on from above it.
            pos = offset_by(offset_by(pos, along.map(|step| -step)), UP);
            for _ in 0..ahead {
                pos = offset_by(pos, AROUND[way]);
                if !self.feature.place(region, random, pos) {
                    break;
                }
                if random.next_float() < 0.25 {
                    pos = offset_by(pos, UP);
                }
            }
        }
        true
    }
}
