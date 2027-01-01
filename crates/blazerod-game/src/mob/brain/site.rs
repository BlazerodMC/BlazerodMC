//! Looking for a point to claim (`AcquirePoi`), and a villager's job site: taken, walked to,
//! held and lost (`GoToPotentialJobSite`, `AssignProfessionFromJobSite`, `ResetProfession`,
//! `ValidateNearbyPoi`).

use blazerod_data::VillagerProfession;
use blazerod_nbt::Tag;
use blazerod_worldgen::random::RandomSource;

use super::super::goals::{Seen, squared};
use super::{Activity, Aim, Ask, Mob};
use crate::body::cell;
use crate::collision::{BlockView, Collider};
use crate::mob::path;

/// The blocks a point is looked for within (`AcquirePoi.SCAN_RANGE`).
pub(super) const SCAN: i32 = 48;
/// The most points a way is looked for to at once.
const BATCH: usize = 5;
/// `JitteredLinearRetry`: the steps by which a point with no way to it is tried less often.
const RETRY_STEP: u32 = 40;
const RETRY_MOST: u32 = 400;
/// How near its job site a villager takes the job, and how near it is checked to be there.
const TAKEN_FROM: f64 = 2.0;
const CHECKED: f64 = 16.0;
/// The ticks it walks to a site before it gives it up.
const APPROACH: u32 = 1200;
const APPROACH_SPEED: f64 = 0.5;

/// A point there was no way to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Retry {
    pub(super) at: [i32; 3],
    pub(super) tried: u32,
    pub(super) next: u32,
    pub(super) delay: u32,
}

/// When a kind of point is looked for next, and those with no way to them.
#[derive(Debug, Clone, Default)]
pub(super) struct Seek {
    pub(super) due: Option<u32>,
    pub(super) retries: Vec<Retry>,
}

fn short(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

/// Whether a point of this name is a job site: those are named as their professions.
pub(crate) fn gives(kind: &str) -> bool {
    VillagerProfession::from_name(&format!("minecraft:{}", short(kind))).is_some()
}

fn center([x, y, z]: [i32; 3]) -> [f64; 3] {
    [x, y, z].map(|c| f64::from(c) + 0.5)
}

impl Mob {
    /// Every second or two, from the second look on.
    pub(super) fn due(&mut self, seek: &mut Seek) -> bool {
        let Some(due) = seek.due else {
            seek.due = Some(self.ticks_between(0, 19));
            return false;
        };
        if self.ticks < due {
            return false;
        }
        seek.due = Some(self.ticks_between(20, 39));
        true
    }

    /// The nearest of `found`, closest first, which is `usable` and has a way to it.
    pub(super) fn choose<V: BlockView>(
        &mut self,
        seek: &mut Seek,
        seen: &Seen<V>,
        collider: &mut Collider,
        mut found: Vec<[i32; 3]>,
        usable: impl Fn([i32; 3]) -> bool,
    ) -> Option<[i32; 3]> {
        let ticks = self.ticks;
        seek.retries.retain(|one| ticks - one.tried < RETRY_MOST);
        found.retain(|&at| {
            let Some(one) = seek.retries.iter_mut().find(|one| one.at == at) else {
                return true;
            };
            if ticks < one.next {
                return false;
            }
            one.tried = ticks;
            true
        });
        found.truncate(BATCH);
        found.retain(|&at| usable(at));
        if let Some(&at) = found.iter().find(|&&at| self.has_way(seen, collider, at)) {
            seek.retries.clear();
            return Some(at);
        }
        for at in found {
            let drawn = u32::try_from(self.ai.random.next_int_bounded(RETRY_STEP as i32));
            let drawn = drawn.unwrap_or(0) + RETRY_STEP;
            let known = seek.retries.iter_mut().find(|one| one.at == at);
            let delay = (known.as_ref().map_or(0, |one| one.delay) + drawn).min(RETRY_MOST);
            let retry = Retry {
                at,
                tried: ticks,
                next: ticks + delay,
                delay,
            };
            match known {
                Some(one) => *one = retry,
                None => seek.retries.push(retry),
            }
        }
        None
    }

    /// Whether a way leads to within a block of `at`.
    fn has_way<V: BlockView>(
        &mut self,
        seen: &Seen<V>,
        collider: &mut Collider,
        at: [i32; 3],
    ) -> bool {
        let world = seen.world;
        let min_y = seen.min_y;
        let [width, height, _] = self.dimensions();
        let size = [(width / 2.0).into(), height.into()];
        let gait = self.gait();
        let start = path::start(world, min_y, size, self.position, self.on_ground, false);
        let (way, _) = path::find(world, collider, min_y, size, start, at, gait);
        way.last()
            .is_some_and(|end| (0..3).map(|i| (end[i] - at[i]).abs()).sum::<i32>() <= 1)
    }

    /// A grown one without a job site claims a free one: of its profession, or any if it has
    /// none.
    pub(super) fn claim_job<V: BlockView>(&mut self, seen: &Seen<V>, collider: &mut Collider) {
        if self.baby() || self.brain.job.is_some() || self.brain.potential.is_some() {
            return;
        }
        // A nitwit looks too: no point is of its kind.
        let job = self.profession();
        let mut seek = std::mem::take(&mut self.brain.job_seek);
        if self.due(&mut seek) {
            let of = (job != "none").then_some(job);
            let sites = seen.world.job_sites(cell(self.position), SCAN, of);
            if let Some(site) = self.choose(&mut seek, seen, collider, sites, |_| true) {
                self.brain.beds.push(Ask::ClaimJob(site));
            }
        }
        self.brain.job_seek = seek;
    }

    /// Walks to the site it has claimed; too long on the way and it is given up.
    pub(super) fn approach_job(&mut self) -> bool {
        let Some(site) = self.brain.potential else {
            self.brain.approached = None;
            return false;
        };
        let activity = self.brain.activity;
        let since = match self.brain.approached {
            Some(since) => since,
            None if matches!(activity, Activity::Idle | Activity::Work | Activity::Play) => {
                self.brain.approached = Some(self.ticks);
                self.ticks
            }
            None => return false,
        };
        if self.ticks - since > APPROACH {
            self.brain.potential = None;
            self.brain.approached = None;
            self.brain.walk_target.erase();
            self.brain.beds.push(Ask::Release(site));
            return true;
        }
        let [x, y, z] = site.map(f64::from);
        let at = Aim::Spot([x + 0.5, y, z + 0.5]);
        self.walk_at(at, APPROACH_SPEED, 1);
        self.brain.look_target.set(at);
        true
    }

    /// Beside the site it claimed it takes it, and its profession if it had none.
    pub(super) fn take_job<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        let Some(site) = self.brain.potential else {
            return false;
        };
        if squared(self.position, center(site)) >= TAKEN_FROM * TAKEN_FROM {
            return false;
        }
        self.brain.potential = None;
        self.brain.approached = None;
        (self.brain.job, self.brain.job_in) = (Some(site), self.brain.potential_in);
        self.brain.beds.push(Ask::Employed);
        // A job site is named as its profession.
        if self.profession() == "none"
            && let Some(kind) = seen.world.site_at(site)
        {
            self.set_profession(kind);
        }
        true
    }

    /// One who never traded loses its profession with its job site.
    pub(super) fn lose_job(&mut self) -> bool {
        let job = self.profession();
        let traded = self.tag("Xp").and_then(Tag::as_int).unwrap_or(0) != 0;
        if self.brain.job.is_some() || job == "none" || job == "nitwit" {
            return false;
        }
        if traded || self.villager_data()[2] > 1 {
            return false;
        }
        self.set_profession("minecraft:none");
        true
    }

    /// Near its site it finds out that it is gone.
    pub(super) fn check_job<V: BlockView>(&mut self, seen: &Seen<V>) -> bool {
        let near = |site: [i32; 3]| squared(self.position, center(site)) < CHECKED * CHECKED;
        let job = self.profession();
        let kind = |site| seen.world.site_at(site).map(short);
        if let Some(site) = self.brain.job.filter(|&site| near(site))
            && kind(site) != Some(job)
        {
            self.brain.job = None;
        }
        // The claim counts while its block still gives a profession, the one it has if any.
        if let Some(site) = self.brain.potential
            && squared(self.position, center(site)) < CHECKED * CHECKED
            && !kind(site).is_some_and(|kind| gives(kind) && (job == "none" || job == kind))
        {
            self.brain.potential = None;
            self.brain.approached = None;
        }
        true
    }
}

#[cfg(test)]
mod tests;
