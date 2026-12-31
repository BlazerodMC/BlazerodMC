use std::collections::HashMap;

use blazerod_data::{Block, BlockState, Item};
use blazerod_nbt::Tag;

use super::*;
use crate::experience_orb::Follower;
use crate::mob::VILLAGER;
use crate::mob::family::Kin;

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

/// A stone floor below height 0.
fn floor() -> World {
    let mut world = World::default();
    for x in -40..=40 {
        for z in -40..=40 {
            world.0.insert([x, -1, z], Block::STONE.default_state());
        }
    }
    world
}

/// Someone `east` and `south` blocks from the middle.
fn one(id: i32, east: f64, south: f64) -> Follower {
    Follower {
        id,
        position: [0.5 + east, 0.0, 0.5 + south],
        eye_height: 1.62,
        height: 1.95,
        width: 0.6,
        alive: true,
        attackable: true,
        visibility: 1.0,
        hands: [Item::AIR; 2],
        crouching: false,
    }
}

fn villager() -> Mob {
    let mut mob = Mob::new(&VILLAGER, 1, 2, [0.5, 0.0, 0.5]);
    mob.on_ground = true;
    mob
}

struct Around {
    world: World,
    players: Vec<Follower>,
    zombies: Vec<Follower>,
    kin: Vec<Kin>,
}

impl Around {
    fn new() -> Self {
        Self {
            world: floor(),
            players: Vec::new(),
            zombies: Vec::new(),
            kin: Vec::new(),
        }
    }

    fn seen(&self) -> Seen<'_, World> {
        Seen {
            world: &self.world,
            players: &self.players,
            others: &self.zombies,
            kin: &self.kin,
            fluids: (0.0, 0.0),
            min_y: -64,
        }
    }

    /// The brain alone for `ticks`: the body does not move.
    fn think(&self, mob: &mut Mob, ticks: u32) {
        let mut collider = Collider::default();
        for _ in 0..ticks {
            mob.ticks += 1;
            mob.tick_brain(&self.seen(), &mut collider);
        }
    }
}

/// A wall two blocks east, too high to see over.
fn wall(world: &mut World) {
    for y in 0..5 {
        for z in -8..=8 {
            world.0.insert([2, y, z], Block::STONE.default_state());
        }
    }
}

#[test]
fn a_zombie_in_sight_makes_it_panic_and_walk_away() {
    let mut around = Around::new();
    around.zombies = vec![one(7, 4.0, 0.0)];
    let mut mob = villager();
    around.think(&mut mob, SCAN);
    assert_eq!(mob.brain.activity, Activity::Panic);
    let to = mob.brain.walk_target.expect("a way out");
    let Aim::Spot([x, ..]) = to.aim else {
        panic!("{to:?}");
    };
    assert!(x <= 0.5 && to.speed == PANIC, "{x}");
    // Gone: calm again at the next reading.
    around.zombies.clear();
    around.think(&mut mob, SCAN);
    assert_eq!(mob.brain.activity, Activity::Idle);
}

#[test]
fn a_zombie_past_eight_blocks_or_hidden_leaves_it_calm() {
    let mut around = Around::new();
    around.zombies = vec![one(7, 8.5, 0.0)];
    let mut mob = villager();
    around.think(&mut mob, 3 * SCAN);
    assert_eq!(mob.brain.activity, Activity::Idle);
    around.zombies = vec![one(7, 4.0, 0.0)];
    wall(&mut around.world);
    around.think(&mut mob, 3 * SCAN);
    assert_eq!(mob.brain.activity, Activity::Idle);
}

/// Panic lasts while the one who hurt it is near and the hit remembered.
#[test]
fn a_hit_makes_it_panic_until_it_is_far_or_forgotten() {
    let mut around = Around::new();
    around.players = vec![one(9, 0.0, 3.0)];
    let mut mob = villager();
    mob.remember_hit(true);
    mob.hurt_by(9);
    around.think(&mut mob, SCAN);
    assert_eq!(mob.brain.activity, Activity::Panic);
    // Sensed as over, but the one who did it is by.
    mob.brain.hurt = false;
    mob.brain.sense_in = Some(SCAN);
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.activity, Activity::Panic);
    around.players = vec![one(9, 0.0, 7.0)];
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.activity, Activity::Idle);
}

#[test]
fn a_calm_one_strolls_and_rests_by_turns() {
    let around = Around::new();
    let mut mob = villager();
    let (mut strolled, mut rested) = (false, false);
    for _ in 0..600 {
        around.think(&mut mob, 1);
        match mob.brain.walk_target {
            Some(target) => {
                assert!(matches!(target.aim, Aim::Spot(_)) && target.speed == STROLL);
                strolled = true;
                mob.brain.walk_target = None;
            }
            None => rested |= mob.ticks < mob.brain.rests,
        }
    }
    assert!(strolled && rested);
}

#[test]
fn it_looks_at_those_near_and_no_further() {
    let mut around = Around::new();
    let mut mob = villager();
    let mut looked = |around: &Around| {
        let mut any = None;
        for _ in 0..600 {
            around.think(&mut mob, 1);
            any = any.or(mob.brain.look_target);
        }
        any
    };
    around.players = vec![one(9, 0.0, 9.0)];
    assert_eq!(looked(&around), None);
    around.players = vec![one(9, 0.0, 6.0)];
    assert_eq!(looked(&around), Some(Aim::Body(9)));
}

#[test]
fn it_walks_up_to_another_villager_and_stops_two_blocks_off() {
    let mut around = Around::new();
    let friend = Mob::new(&VILLAGER, 5, 3, [6.5, 0.0, 0.5]);
    around.kin = vec![Kin::of(&friend)];
    let mut mob = villager();
    let mut visits = false;
    for _ in 0..200 {
        around.think(&mut mob, 1);
        visits |= mob
            .brain
            .walk_target
            .is_some_and(|to| to.aim == Aim::Body(5) && to.close == 2);
    }
    assert!(visits);
    mob.position = [4.5, 0.0, 0.5];
    mob.brain.rests = u32::MAX;
    mob.walk_at(Aim::Body(5), STROLL, 2);
    around.think(&mut mob, 1);
    assert_eq!(mob.brain.walk_target, None);
}

#[test]
fn a_target_is_looked_at_for_a_while_only() {
    let mut around = Around::new();
    around.players = vec![one(9, 0.0, 6.0)];
    let mut mob = villager();
    mob.brain.look_target = Some(Aim::Body(9));
    mob.brain.stares = u32::MAX;
    around.think(&mut mob, 44);
    assert_eq!(mob.brain.look_target, Some(Aim::Body(9)));
    around.think(&mut mob, 48);
    assert_eq!(mob.brain.look_target, None);
}

#[test]
fn one_saved_asleep_stays_until_something_frightens_it() {
    let mut around = Around::new();
    around.players = vec![one(9, 0.0, 3.0)];
    let mut mob = villager();
    mob.set_tag("sleeping_pos", Tag::IntArray(vec![0, 0, 0]));
    around.think(&mut mob, 200);
    assert!(mob.brain.walk_target.is_none() && mob.brain.look_target.is_none());
    assert!(mob.tag("sleeping_pos").is_some());
    around.zombies = vec![one(7, 4.0, 0.0)];
    around.think(&mut mob, SCAN);
    assert!(mob.tag("sleeping_pos").is_none() && mob.tag("VillagerData").is_none());
    assert_eq!(mob.brain.activity, Activity::Panic);
}
