//! A villager's bed (`AcquirePoi`, `SetWalkTargetFromBlockMemory`, `ValidateNearbyPoi` and
//! `SleepInBed` for the home): claimed, walked to, slept in, given up.

use blazerod_data::properties;

use super::super::goals::{Seen, squared};
use blazerod_worldgen::random::RandomSource;

use super::{Aim, Mob};
use crate::body::{cell, state_at};
use crate::collision::{BlockView, Collider};
use crate::mob::{path, tagged};

/// The blocks a bed is looked for within (`AcquirePoi.SCAN_RANGE`).
const SCAN: i32 = 48;
/// The most beds a way is looked for to at once.
const BATCH: usize = 5;
/// How near a bed is looked at again, and how near it is lain down in.
const CHECKED: f64 = 16.0;
const LIES_FROM: f64 = 2.0;
/// A sleeper this far from its bed, or no higher than this above its block, is not in it.
const HELD_WITHIN: f64 = 1.14;
const HELD_ABOVE: f64 = 0.4;
/// The ticks after getting up before lying down again.
pub(super) const WOKEN: u32 = 99;
/// The ticks without a way home before the bed is given up.
const UNREACHABLE: u32 = 1200;
/// `JitteredLinearRetry`: the steps by which a bed with no way to it is tried less often.
const RETRY_STEP: u32 = 40;
const RETRY_MOST: u32 = 400;

/// What a villager asks the game to do with a bed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BedAsk {
    Claim([i32; 3]),
    /// Gives the claim back, unless somebody sleeps there.
    Forsake([i32; 3]),
    Lie([i32; 3]),
    Rise([i32; 3]),
}

/// A bed there was no way to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Retry {
    bed: [i32; 3],
    tried: u32,
    next: u32,
    delay: u32,
}

fn center([x, y, z]: [i32; 3]) -> [f64; 3] {
    [x, y, z].map(|c| f64::from(c) + 0.5)
}

/// `VILLAGERS_CAN_SLEEP_ON_BED`, and nobody in it.
fn free_bed<V: BlockView>(world: &V, at: [i32; 3]) -> Option<bool> {
    let state = state_at(world, at);
    tagged(state.block(), "minecraft:villagers_can_sleep_on_bed")
        .then(|| state.get(properties::OCCUPIED) != Some(true))
}

impl Mob {
    /// One without a bed takes the nearest free one it has a way to.
    pub(super) fn claim_bed<V: BlockView>(&mut self, seen: &Seen<V>, collider: &mut Collider) {
        if self.brain.home.is_some() {
            return;
        }
        let ticks = self.ticks;
        let Some(due) = self.brain.claim_at else {
            self.brain.claim_at = Some(self.ticks_between(0, 19));
            return;
        };
        if ticks < due {
            return;
        }
        self.brain.claim_at = Some(self.ticks_between(20, 39));
        self.brain
            .retries
            .retain(|one| ticks - one.tried < RETRY_MOST);
        let mut beds = seen.world.beds(cell(self.position), SCAN, true);
        beds.retain(|&bed| {
            let Some(one) = self.brain.retries.iter_mut().find(|one| one.bed == bed) else {
                return true;
            };
            if ticks < one.next {
                return false;
            }
            one.tried = ticks;
            true
        });
        beds.truncate(BATCH);
        beds.retain(|&bed| free_bed(seen.world, bed) == Some(true));
        if let Some(&bed) = beds.iter().find(|&&bed| self.has_way(seen, collider, bed)) {
            self.brain.retries.clear();
            self.brain.beds.push(BedAsk::Claim(bed));
            return;
        }
        for bed in beds {
            let drawn = u32::try_from(self.ai.random.next_int_bounded(RETRY_STEP as i32));
            let drawn = drawn.unwrap_or(0) + RETRY_STEP;
            let known = self.brain.retries.iter_mut().find(|one| one.bed == bed);
            let delay = (known.as_ref().map_or(0, |one| one.delay) + drawn).min(RETRY_MOST);
            let retry = Retry {
                bed,
                tried: ticks,
                next: ticks + delay,
                delay,
            };
            match known {
                Some(one) => *one = retry,
                None => self.brain.retries.push(retry),
            }
        }
    }

    /// Whether a way leads to within a block of `bed`.
    fn has_way<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        bed: [i32; 3],
    ) -> bool {
        let world = seen.world;
        let min_y = seen.min_y;
        let [width, height, _] = self.dimensions();
        let size = [(width / 2.0).into(), height.into()];
        let gait = self.gait();
        let start = path::start(world, min_y, size, self.position, self.on_ground, false);
        let (way, _) = path::find(world, collider, min_y, size, start, bed, gait);
        way.last()
            .is_some_and(|end| (0..3).map(|i| (end[i] - bed[i]).abs()).sum::<i32>() <= 1)
    }

    /// On the way home for the night; a bed out of reach for too long is given up.
    pub(super) fn walk_home(&mut self, speed: f64) -> bool {
        let Some(home) = self.brain.home.filter(|_| !self.brain.walk_target.is_set()) else {
            return false;
        };
        let since = self.brain.cant_reach.get();
        if since.is_some_and(|since| self.ticks - since > UNREACHABLE) {
            self.brain.home = None;
            self.brain.beds.push(BedAsk::Forsake(home));
            self.brain.cant_reach.set(self.ticks);
            return true;
        }
        let at = cell(self.position);
        if (0..3).map(|i| (at[i] - home[i]).abs()).sum::<i32>() > 1 {
            let [x, y, z] = home.map(f64::from);
            self.walk_at(Aim::Spot([x + 0.5, y, z + 0.5]), speed, 1);
        }
        true
    }

    /// Near its bed it finds out that it is gone, or that another has it.
    pub(super) fn check_home<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        let Some(home) = self.brain.home else {
            return false;
        };
        if squared(self.position, center(home)) >= CHECKED * CHECKED {
            return false;
        }
        if !seen.world.bed_at(home) {
            self.brain.home = None;
        } else if free_bed(seen.world, home) == Some(false) && self.asleep.is_none() {
            self.brain.home = None;
            self.brain.beds.push(BedAsk::Forsake(home));
        }
        true
    }

    /// Lies down in its bed once beside it.
    pub(super) fn lie_in_bed<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        let Some(home) = self.brain.home.filter(|_| self.asleep.is_none()) else {
            return false;
        };
        if self.brain.woken.is_set()
            || squared(self.position, center(home)) >= LIES_FROM * LIES_FROM
            || free_bed(seen.world, home) != Some(true)
        {
            return false;
        }
        // No step is left to hold a door open (`SleepInBed.start`).
        self.shut_doors_but(seen, &[]);
        self.brain.walk_target.erase();
        self.brain.cant_reach.erase();
        self.brain.beds.push(BedAsk::Lie(home));
        true
    }

    /// It has got up: it does not lie down again at once (`LAST_WOKEN`).
    pub(crate) fn woke(&mut self) {
        self.brain.woken.set_for((), WOKEN);
    }

    /// A sleeper gets up at the end of the night, in fright, or when its bed is no more
    /// (`WakeUp`, `checkBedExists` and the end of `SleepInBed`).
    pub(super) fn keep_asleep<V: BlockView>(&mut self, seen: &Seen<V>, rested: bool) {
        let Some(bed) = self.asleep else {
            return;
        };
        let there = state_at(seen.world, bed)
            .get(properties::OCCUPIED)
            .is_some();
        let [_, y, _] = self.position;
        let held = squared(self.position, center(bed)) < HELD_WITHIN * HELD_WITHIN
            && y > f64::from(bed[1]) + HELD_ABOVE;
        if !rested || !there || !held {
            self.brain.beds.push(BedAsk::Rise(bed));
        }
    }
}

#[cfg(test)]
mod tests;
