use std::collections::HashMap;

use blazerod_data::{Block, BlockState, properties};

use super::super::Activity;
use super::super::site::Retry;
use super::*;
use crate::mob::species::VILLAGER;

/// Blocks, and a bed wherever the head of one is.
#[derive(Default)]
struct World {
    blocks: HashMap<[i32; 3], BlockState>,
    /// The beds somebody has claimed.
    taken: Vec<[i32; 3]>,
}

impl BlockView for World {
    fn sees_sky(&self, [x, y, z]: [i32; 3]) -> bool {
        !(y + 1..y + 20).any(|y| self.blocks.contains_key(&[x, y, z]))
    }

    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.blocks.get(&[x, y, z]).copied()
    }

    fn beds(&self, at: [i32; 3], radius: i32, free: bool) -> Vec<[i32; 3]> {
        let far = |bed: &[i32; 3]| (0..3).map(|i| (bed[i] - at[i]).pow(2)).sum::<i32>();
        let beds = self
            .blocks
            .iter()
            .filter(|(_, state)| state.block() == Block::RED_BED);
        let mut found: Vec<_> = beds
            .map(|(&at, _)| at)
            .filter(|bed| far(bed) <= radius * radius && !(free && self.taken.contains(bed)))
            .collect();
        found.sort_by_key(far);
        found
    }
}

impl World {
    /// Stone below height 0.
    fn floor() -> Self {
        let mut world = Self::default();
        for x in -20..=20 {
            for z in -20..=20 {
                world
                    .blocks
                    .insert([x, -1, z], Block::STONE.default_state());
            }
        }
        world
    }

    fn bed(&mut self, at: [i32; 3], occupied: bool) {
        let state = Block::RED_BED.default_state();
        let state = state.set(properties::OCCUPIED, occupied).unwrap();
        self.blocks.insert(at, state);
    }

    /// Stone all around `[x, 0, z]`, too high to get over.
    fn shut_in(&mut self, [x, _, z]: [i32; 3]) {
        for dx in -1i32..=1 {
            for dz in -1i32..=1 {
                if (dx, dz) != (0, 0) {
                    for y in 0..3 {
                        let stone = Block::STONE.default_state();
                        self.blocks.insert([x + dx, y, z + dz], stone);
                    }
                }
            }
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

fn villager() -> Mob {
    let mut mob = Mob::new(&VILLAGER, 1, 2, [0.5, 0.0, 0.5]);
    mob.on_ground = true;
    mob
}

/// The ticks at which one looking for a bed asks for one, or finds no way, over `ticks`.
fn look_for_a_bed(mob: &mut Mob, world: &World, ticks: u32) -> Vec<u32> {
    let mut collider = Collider::default();
    let mut looked = Vec::new();
    for _ in 0..ticks {
        mob.ticks += 1;
        let before = mob.brain.bed_seek.retries.first().map(|one| one.tried);
        mob.claim_bed(&world.seen(), &mut collider);
        let after = mob.brain.bed_seek.retries.first().map(|one| one.tried);
        if before != after || !mob.brain.asks.is_empty() {
            looked.push(mob.ticks);
            mob.brain.asks.clear();
        }
    }
    looked
}

#[test]
fn a_bed_is_looked_for_every_second_or_two() {
    let mut world = World::floor();
    world.bed([5, 0, 0], false);
    let mut mob = villager();
    let asked = look_for_a_bed(&mut mob, &world, 2000);
    assert!(asked[0] <= 40, "{asked:?}");
    let gaps: Vec<_> = asked.windows(2).map(|two| two[1] - two[0]).collect();
    assert!(gaps.iter().all(|gap| (20..=39).contains(gap)), "{gaps:?}");
    assert!(gaps.iter().any(|&gap| gap > 30) && gaps.iter().any(|&gap| gap < 30));
    mob.brain.home = Some([5, 0, 0]);
    assert!(look_for_a_bed(&mut mob, &world, 100).is_empty());
}

#[test]
fn the_nearest_free_bed_with_a_way_to_it_is_asked_for() {
    let mut world = World::floor();
    for x in [3, 5, 7, 9] {
        world.bed([x, 0, 0], false);
    }
    world.shut_in([3, 0, 0]);
    world.bed([-4, 0, 0], true);
    world.bed([0, 0, -2], false);
    world.taken.push([0, 0, -2]);
    let mut mob = villager();
    let mut collider = Collider::default();
    mob.brain.bed_seek.due = Some(0);
    mob.claim_bed(&world.seen(), &mut collider);
    assert_eq!(mob.brain.asks, [Ask::Claim([5, 0, 0])]);
}

#[test]
fn no_more_than_five_beds_are_tried_at_once_and_within_forty_eight_blocks() {
    let mut world = World::floor();
    for x in 0..5 {
        world.bed([x * 3 + 3, 0, 0], true);
    }
    world.bed([0, 0, 17], false);
    world.bed([0, 0, -49], false);
    let mut mob = villager();
    let mut collider = Collider::default();
    mob.brain.bed_seek.due = Some(0);
    mob.claim_bed(&world.seen(), &mut collider);
    assert!(mob.brain.asks.is_empty());
    world.blocks.remove(&[3, 0, 0]);
    mob.brain.bed_seek.due = Some(0);
    mob.claim_bed(&world.seen(), &mut collider);
    assert_eq!(mob.brain.asks, [Ask::Claim([0, 0, 17])]);
}

#[test]
fn a_bed_with_no_way_is_tried_less_and_less_often() {
    let mut world = World::floor();
    world.bed([5, 0, 0], false);
    world.shut_in([5, 0, 0]);
    let mut mob = villager();
    let tried = look_for_a_bed(&mut mob, &world, 4000);
    let gaps: Vec<_> = tried.windows(2).map(|two| two[1] - two[0]).collect();
    // From 40 to 79 ticks, then as much more each time, never much past 400: it is
    // forgotten, and tried anew, once 400 ticks have gone by without a try.
    assert!((40..120).contains(&gaps[0]), "{gaps:?}");
    assert!(gaps.iter().all(|&gap| gap < 440), "{gaps:?}");
    assert!(gaps.iter().any(|&gap| gap >= 200), "{gaps:?}");
}

#[test]
fn a_bed_out_of_reach_for_a_minute_is_given_up() {
    let far = [9, 0, 0];
    let mut mob = villager();
    mob.ticks = 5000;
    mob.brain.home = Some(far);
    mob.brain.cant_reach.set(3800);
    assert!(mob.walk_home(0.5));
    assert_eq!(mob.brain.home, Some(far));
    let target = mob.brain.walk_target.get().unwrap();
    assert_eq!((target.aim, target.close), (Aim::Spot([9.5, 0.0, 0.5]), 1));
    mob.brain.walk_target.erase();
    mob.brain.cant_reach.set(3799);
    assert!(mob.walk_home(0.5));
    assert_eq!(mob.brain.home, None);
    assert_eq!(mob.brain.asks, [Ask::Forsake(far)]);
}

#[test]
fn one_beside_its_bed_does_not_walk_to_it() {
    let mut mob = villager();
    mob.brain.home = Some([1, 0, 0]);
    assert!(mob.walk_home(0.5) && !mob.brain.walk_target.is_set());
    mob.brain.home = Some([1, 0, 1]);
    assert!(mob.walk_home(0.5) && mob.brain.walk_target.is_set());
    // Nor does one already walking somewhere.
    assert!(!mob.walk_home(0.5));
}

#[test]
fn a_bed_is_checked_only_from_near_by() {
    let mut world = World::floor();
    let mut mob = villager();
    // Gone, but sixteen blocks away.
    mob.brain.home = Some([16, 0, 0]);
    assert!(!mob.check_home(&world.seen()));
    assert_eq!(mob.brain.home, Some([16, 0, 0]));
    mob.brain.home = Some([15, 0, 0]);
    assert!(mob.check_home(&world.seen()));
    assert_eq!((mob.brain.home, mob.brain.asks.len()), (None, 0));
    // Another has it.
    world.bed([4, 0, 0], true);
    mob.brain.home = Some([4, 0, 0]);
    assert!(mob.check_home(&world.seen()));
    assert_eq!(mob.brain.asks, [Ask::Forsake([4, 0, 0])]);
}

#[test]
fn it_lies_down_from_two_blocks_and_not_right_after_getting_up() {
    let mut world = World::floor();
    let lies = |mob: &mut Mob, world: &World, bed| {
        mob.brain.home = Some(bed);
        mob.brain.asks.clear();
        mob.lie_in_bed(&world.seen())
    };
    for bed in [[1, 0, 0], [2, 0, 0], [-1, 0, 0]] {
        world.bed(bed, false);
    }
    let mut mob = villager();
    assert!(!lies(&mut mob, &world, [2, 0, 0]));
    assert!(lies(&mut mob, &world, [-1, 0, 0]));
    assert!(lies(&mut mob, &world, [1, 0, 0]));
    assert_eq!(mob.brain.asks, [Ask::Lie([1, 0, 0])]);
    mob.brain.woken.set_for((), WOKEN);
    assert!(!lies(&mut mob, &world, [1, 0, 0]));
    mob.brain.woken.erase();
    world.bed([1, 0, 0], true);
    assert!(!lies(&mut mob, &world, [1, 0, 0]));
}

#[test]
fn a_sleeper_is_up_once_its_night_or_its_bed_is_no_more() {
    let mut world = World::floor();
    let bed = [0, 0, 0];
    world.bed(bed, true);
    let rises = |position, rested, world: &World| {
        let mut mob = villager();
        mob.asleep = Some(bed);
        mob.position = position;
        mob.keep_asleep(&world.seen(), rested);
        mob.brain.asks == [Ask::Rise(bed)]
    };
    let lying = [0.5, 0.6875, 0.5];
    assert!(!rises(lying, true, &world));
    assert!(rises(lying, false, &world));
    // Pushed away, or down beside it.
    assert!(rises([1.7, 0.6875, 0.5], true, &world));
    assert!(rises([0.5, 0.35, 0.5], true, &world));
    assert!(rises(lying, true, &World::floor()));
}

#[test]
fn only_a_resting_villager_walks_home() {
    let world = World::floor();
    let mut mob = villager();
    mob.brain.home = Some([9, 0, 0]);
    mob.day_time = 1000;
    let mut collider = Collider::default();
    let mut walks = |mob: &mut Mob| {
        mob.brain.walk_target.erase();
        mob.ticks += 30;
        mob.tick_brain(&world.seen(), &mut collider);
        let target = mob.brain.walk_target.get();
        target.is_some_and(|target| target.aim == Aim::Spot([9.5, 0.0, 0.5]))
    };
    assert!(!walks(&mut mob));
    mob.day_time = 13_000;
    walks(&mut mob);
    assert_eq!(mob.brain.activity, Activity::Rest);
    assert!(walks(&mut mob));
}

#[test]
fn nothing_is_looked_for_at_the_first_tick() {
    let mut world = World::floor();
    world.bed([5, 0, 0], false);
    for seed in 0..20 {
        let mut mob = Mob::new(&VILLAGER, 1, seed, [0.5, 0.0, 0.5]);
        mob.claim_bed(&world.seen(), &mut Collider::default());
        assert!(mob.brain.asks.is_empty(), "{seed}");
    }
}

#[test]
fn a_retry_waits_four_hundred_ticks_at_most_and_is_forgotten_after_as_many() {
    let mut world = World::floor();
    world.bed([5, 0, 0], false);
    world.shut_in([5, 0, 0]);
    let mut mob = villager();
    mob.ticks = 5000;
    mob.brain.bed_seek.due = Some(0);
    let retry = |at, tried| Retry {
        at,
        tried,
        next: 0,
        delay: 390,
    };
    mob.brain.bed_seek.retries = vec![retry([5, 0, 0], 4900), retry([9, 0, 0], 4600)];
    mob.claim_bed(&world.seen(), &mut Collider::default());
    let kept: Vec<_> = mob
        .brain
        .bed_seek
        .retries
        .iter()
        .map(|one| (one.at, one.delay))
        .collect();
    assert_eq!(kept, [([5, 0, 0], 400)]);
}

#[test]
fn lying_down_ends_the_walk_and_shuts_the_door_behind() {
    let mut world = World::floor();
    world.bed([1, 0, 0], false);
    let door = [-1, 0, 0];
    let state = Block::OAK_DOOR.default_state();
    let state = state.set(properties::OPEN, true).unwrap();
    world.blocks.insert(door, state);
    let mut mob = villager();
    mob.brain.home = Some([1, 0, 0]);
    mob.brain.opened = vec![door];
    mob.walk_at(Aim::Spot([1.5, 0.0, 0.5]), 0.5, 1);
    assert!(mob.lie_in_bed(&world.seen()));
    assert!(!mob.brain.walk_target.is_set());
    assert_eq!(mob.brain.doors, [(door, false)]);
    assert!(mob.brain.opened.is_empty());
}

#[test]
fn one_with_a_bed_looks_for_no_roof() {
    let mut world = World::floor();
    let mut mob = villager();
    for x in -1..=1 {
        for z in -1..=1 {
            world.blocks.insert([x, 3, z], Block::STONE.default_state());
        }
    }
    mob.brain.home = Some([9, 0, 0]);
    let shelter = super::super::villager::Behaviour::Shelter;
    let mut collider = Collider::default();
    assert!(!mob.villager_start(shelter, &world.seen(), &mut collider));
    assert!(!mob.brain.walk_target.is_set());
}

#[test]
fn a_sleeper_says_nothing() {
    let mut mob = villager();
    mob.asleep = Some([0, 0, 0]);
    for _ in 0..20 {
        mob.play_ambient();
    }
    assert!(mob.noises.is_empty());
    mob.asleep = None;
    mob.play_ambient();
    assert_eq!(mob.noises.len(), 1);
}
