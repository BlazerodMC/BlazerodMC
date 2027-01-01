//! A villager's bed (`AcquirePoi`, `SetWalkTargetFromBlockMemory`, `ValidateNearbyPoi` and
//! `SleepInBed` for the home): claimed, walked to, slept in, given up.

use blazerod_data::properties;

use super::super::goals::{Seen, squared};

use super::{Aim, Mob, site};
use crate::body::{cell, state_at};
use crate::collision::{BlockView, Collider};
use crate::mob::tagged;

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

/// What a brain asks the game to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ask {
    Claim([i32; 3]),
    /// Gives the claim back, unless somebody sleeps there.
    Forsake([i32; 3]),
    Lie([i32; 3]),
    Rise([i32; 3]),
    ClaimJob([i32; 3]),
    /// Gives back the claim on a job site.
    Release([i32; 3]),
    /// Tells of its new job with the green of happiness.
    Employed,
    /// A piglin has admired its gold: it pays.
    Barter,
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
        let mut seek = std::mem::take(&mut self.brain.bed_seek);
        if self.due(&mut seek) {
            let beds = seen.world.beds(cell(self.position), site::SCAN, true);
            let free = |bed| free_bed(seen.world, bed) == Some(true);
            if let Some(bed) = self.choose(&mut seek, seen, collider, beds, free) {
                self.brain.asks.push(Ask::Claim(bed));
            }
        }
        self.brain.bed_seek = seek;
    }

    /// On the way home for the night; a bed out of reach for too long is given up.
    pub(super) fn walk_home(&mut self, speed: f64) -> bool {
        let Some(home) = self.brain.home.filter(|_| !self.brain.walk_target.is_set()) else {
            return false;
        };
        let since = self.brain.cant_reach.get();
        if since.is_some_and(|since| self.ticks - since > UNREACHABLE) {
            self.brain.home = None;
            self.brain.asks.push(Ask::Forsake(home));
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
            self.brain.asks.push(Ask::Forsake(home));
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
        self.brain.asks.push(Ask::Lie(home));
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
            self.brain.asks.push(Ask::Rise(bed));
        }
    }
}

#[cfg(test)]
mod tests;
