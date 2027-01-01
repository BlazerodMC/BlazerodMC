use std::collections::HashMap;

use blazerod_data::{Block, BlockState};
use blazerod_nbt::Tag;

use super::*;
use crate::mob::species::VILLAGER;

/// A floor, and points of interest by their names.
#[derive(Default)]
struct World {
    points: HashMap<[i32; 3], &'static str>,
}

impl BlockView for World {
    fn block_state(&self, _: i32, y: i32, _: i32) -> Option<BlockState> {
        let stone = y < 0;
        Some(if stone { Block::STONE } else { Block::AIR }.default_state())
    }

    fn job_sites(&self, at: [i32; 3], radius: i32, of: Option<&str>) -> Vec<[i32; 3]> {
        let far = |site: &[i32; 3]| (0..3).map(|i| (site[i] - at[i]).pow(2)).sum::<i32>();
        let mut found: Vec<_> = self
            .points
            .iter()
            .filter(|(_, name)| of.is_none_or(|of| name.strip_prefix("minecraft:") == Some(of)))
            .map(|(&site, _)| site)
            .filter(|site| far(site) <= radius * radius)
            .collect();
        found.sort_by_key(far);
        found
    }

    fn site_at(&self, at: [i32; 3]) -> Option<&'static str> {
        self.points.get(&at).copied()
    }
}

impl World {
    fn with(sites: &[([i32; 3], &'static str)]) -> Self {
        Self {
            points: sites.iter().copied().collect(),
        }
    }

    fn seen(&self) -> Seen<'_, Self> {
        Seen {
            world: self,
            players: &[],
            others: &[],
            kin: &[],
            fluids: (0.0, 0.0),
            min_y: -64,
        }
    }
}

fn villager(job: &str) -> Mob {
    let mut mob = Mob::new(&VILLAGER, 1, 2, [0.5, 0.0, 0.5]);
    mob.on_ground = true;
    mob.set_profession(job);
    mob
}

/// What it asks for on one look, made to look now.
fn looks(mob: &mut Mob, world: &World) -> Vec<Ask> {
    mob.brain.job_seek.due = Some(0);
    mob.claim_job(&world.seen(), &mut Collider::default());
    std::mem::take(&mut mob.brain.asks)
}

const NEAR: [i32; 3] = [4, 0, 0];
const FAR: [i32; 3] = [8, 0, 0];

#[test]
fn one_without_a_job_claims_any_site_and_one_with_a_job_its_own_kind() {
    let world = World::with(&[(NEAR, "minecraft:farmer"), (FAR, "minecraft:mason")]);
    let claim = |job| looks(&mut villager(job), &world);
    assert_eq!(claim("minecraft:none"), [Ask::ClaimJob(NEAR)]);
    assert_eq!(claim("minecraft:mason"), [Ask::ClaimJob(FAR)]);
    assert_eq!(claim("minecraft:cleric"), []);
    assert_eq!(claim("minecraft:nitwit"), []);
}

#[test]
fn a_child_and_one_which_holds_a_site_look_for_none() {
    let world = World::with(&[(NEAR, "minecraft:farmer")]);
    let mut child = villager("minecraft:none");
    child.set_age(-24_000);
    assert_eq!(looks(&mut child, &world), []);
    let mut mob = villager("minecraft:none");
    mob.brain.job = Some(FAR);
    assert_eq!(looks(&mut mob, &world), []);
    (mob.brain.job, mob.brain.potential) = (None, Some(FAR));
    assert_eq!(looks(&mut mob, &world), []);
}

#[test]
fn it_walks_to_its_claim_by_day_and_gives_it_up_after_a_minute() {
    let mut mob = villager("minecraft:none");
    mob.brain.potential = Some(FAR);
    mob.brain.activity = Activity::Rest;
    assert!(!mob.approach_job() && !mob.brain.walk_target.is_set());
    mob.brain.activity = Activity::Idle;
    mob.ticks = 100;
    assert!(mob.approach_job());
    let target = mob.brain.walk_target.get().unwrap();
    let spot = Aim::Spot([8.5, 0.0, 0.5]);
    assert_eq!((target.aim, target.speed, target.close), (spot, 0.5, 1));
    assert_eq!(mob.brain.look_target.get(), Some(spot));
    // Once on its way it goes on at night.
    mob.brain.activity = Activity::Rest;
    mob.ticks = 1300;
    assert!(mob.approach_job());
    assert_eq!(mob.brain.potential, Some(FAR));
    mob.ticks = 1301;
    assert!(mob.approach_job());
    assert_eq!(mob.brain.potential, None);
    assert!(!mob.brain.walk_target.is_set());
    assert_eq!(mob.brain.asks, [Ask::Release(FAR)]);
}

#[test]
fn it_takes_the_job_from_two_blocks() {
    let world = World::with(&[
        ([2, 0, 0], "minecraft:mason"),
        ([1, 0, 0], "minecraft:farmer"),
    ]);
    let takes = |job, site| {
        let mut mob = villager(job);
        (mob.brain.potential, mob.brain.potential_in) = (Some(site), 1);
        let taken = mob.take_job(&world.seen());
        (taken, mob)
    };
    // The middle of the block two to the east is 2.06 blocks away.
    let (taken, mob) = takes("minecraft:none", [2, 0, 0]);
    assert!(!taken && mob.brain.job.is_none());
    let (taken, mob) = takes("minecraft:none", [1, 0, 0]);
    assert!(taken);
    assert_eq!((mob.brain.job, mob.brain.job_in), (Some([1, 0, 0]), 1));
    assert_eq!(mob.brain.potential, None);
    assert_eq!(mob.brain.asks, [Ask::Employed]);
    assert_eq!(mob.profession(), "farmer");
    // One with a profession keeps it.
    let (_, mob) = takes("minecraft:cleric", [1, 0, 0]);
    assert_eq!(mob.profession(), "cleric");
}

#[test]
fn only_one_which_never_traded_loses_its_profession_with_its_site() {
    let lose = |job, xp: i32, level: i32, site: Option<[i32; 3]>| {
        let mut mob = villager(job);
        let mut data = blazerod_nbt::Compound::new();
        data.insert("profession", Tag::String(job.into()));
        data.insert("level", Tag::Int(level));
        mob.set_tag("VillagerData", Tag::Compound(data));
        mob.set_tag("Xp", Tag::Int(xp));
        mob.set_tag("Offers", Tag::Compound(blazerod_nbt::Compound::new()));
        mob.brain.job = site;
        let lost = mob.lose_job();
        assert_eq!(mob.tag("Offers").is_none(), lost);
        assert_eq!(mob.profession() == "none", lost || job == "minecraft:none");
        lost
    };
    assert!(lose("minecraft:farmer", 0, 1, None));
    assert!(!lose("minecraft:farmer", 1, 1, None));
    assert!(!lose("minecraft:farmer", 0, 2, None));
    assert!(!lose("minecraft:farmer", 0, 1, Some(NEAR)));
    assert!(!lose("minecraft:nitwit", 0, 1, None));
    assert!(!lose("minecraft:none", 0, 1, None));
}

#[test]
fn a_site_which_is_gone_is_forgotten_from_near_by() {
    let world = World::with(&[(NEAR, "minecraft:mason")]);
    let check = |job, site: [i32; 3], potential: [i32; 3]| {
        let mut mob = villager(job);
        (mob.brain.job, mob.brain.potential) = (Some(site), Some(potential));
        mob.check_job(&world.seen());
        (mob.brain.job.is_some(), mob.brain.potential.is_some())
    };
    assert_eq!(check("minecraft:mason", NEAR, NEAR), (true, true));
    // Another's kind is neither its job nor what it may claim.
    assert_eq!(check("minecraft:farmer", NEAR, NEAR), (false, false));
    assert_eq!(
        check("minecraft:mason", [15, 0, 0], [15, 0, 0]),
        (false, false)
    );
    assert_eq!(
        check("minecraft:mason", [16, 0, 0], [16, 0, 0]),
        (true, true)
    );
}

#[test]
fn a_claim_whose_block_gives_no_profession_of_its_own_is_forgotten() {
    let forgotten = |job, there| {
        let world = World::with(&[(NEAR, there)]);
        let mut mob = villager(job);
        mob.brain.potential = Some(NEAR);
        mob.check_job(&world.seen());
        mob.brain.potential.is_none()
    };
    for there in [
        "minecraft:home",
        "minecraft:meeting",
        "minecraft:beehive",
        "minecraft:lightning_rod",
    ] {
        assert!(forgotten("minecraft:none", there), "{there}");
    }
    assert!(!forgotten("minecraft:none", "minecraft:mason"));
    assert!(forgotten("minecraft:farmer", "minecraft:mason"));
    assert!(!forgotten("minecraft:mason", "minecraft:mason"));
}

#[test]
fn only_a_profession_is_written_and_a_change_of_it_drops_the_offers() {
    let mut mob = villager("minecraft:farmer");
    mob.set_tag("Offers", Tag::Compound(blazerod_nbt::Compound::new()));
    mob.set_profession("minecraft:home");
    mob.set_profession("minecraft:farmer");
    assert_eq!(mob.profession(), "farmer");
    assert!(mob.tag("Offers").is_some());
    mob.set_profession("minecraft:mason");
    assert!(mob.tag("Offers").is_none());
}
