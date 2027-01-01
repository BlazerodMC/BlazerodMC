use std::collections::HashMap;

use blazerod_data::{Block, BlockState, properties};

use super::*;
use crate::collision::Collider;
use crate::experience_orb::Follower;
use crate::mob::COW;
use crate::mob::goals::Goal;

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

/// Grass below height 0.
fn meadow() -> World {
    let mut world = World::default();
    for x in -24..=24 {
        for z in -24..=24 {
            world
                .0
                .insert([x, -1, z], Block::GRASS_BLOCK.default_state());
        }
    }
    world
}

fn dry(world: &World) -> Seen<'_, World> {
    Seen {
        world,
        players: &[],
        others: &[],
        kin: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    }
}

fn cow() -> Mob {
    Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5])
}

fn panics(mob: &Mob) -> bool {
    let at = COW
        .goals
        .iter()
        .position(|goal| goal.1 == Goal::Panic(2.0))
        .unwrap();
    mob.runs(at)
}

fn tick(mob: &mut Mob, world: &World, ticks: u32) {
    let mut collider = Collider::default();
    for _ in 0..ticks {
        mob.tick(world, &mut collider, &[], -64);
    }
}

#[test]
fn a_cow_which_was_hit_runs() {
    let world = meadow();
    let mut mob = cow();
    tick(&mut mob, &world, 5);
    mob.remember_hit(true);
    let mut most: f64 = 0.0;
    let mut ran = false;
    for _ in 0..40 {
        tick(&mut mob, &world, 1);
        ran |= panics(&mob);
        most = most.max(mob.velocity[0].hypot(mob.velocity[2]));
    }
    // Twice the speed of a stroll, which stays under 0.11 blocks a tick.
    assert!(ran && most > 0.15, "{most}");
    // Forgotten after two seconds: the way is finished, no other begins.
    tick(&mut mob, &world, 200);
    assert!(!panics(&mob) && mob.walk.done());
}

#[test]
fn what_does_not_frighten_is_not_run_from() {
    let world = meadow();
    let mut mob = cow();
    tick(&mut mob, &world, 5);
    mob.remember_hit(true);
    mob.remember_hit(false);
    tick(&mut mob, &world, 10);
    assert!(!panics(&mob));
}

#[test]
fn a_hit_is_remembered_for_forty_ticks() {
    let world = meadow();
    let mut mob = cow();
    mob.no_ai = true;
    let mut world = world;
    world.0.insert([2, 0, 0], Block::WATER.default_state());
    mob.remember_hit(true);
    let mut seen = 0;
    for _ in 0..60 {
        tick(&mut mob, &world, 1);
        mob.fire = 100;
        seen += u32::from(mob.escape(&dry(&world)).is_some());
    }
    assert_eq!(seen, 40);
}

/// The goal of a lower number takes the legs from the stroll.
#[test]
fn a_fright_takes_the_legs_from_a_stroll() {
    let world = meadow();
    let mut mob = cow();
    mob.on_ground = true;
    let mut collider = Collider::default();
    mob.walk_to(&dry(&world), &mut collider, [6.5, 0.0, 0.5], 1.0);
    let stroll = COW
        .goals
        .iter()
        .position(|goal| goal.1 == Goal::Stroll(1.0))
        .unwrap();
    mob.ai.running |= 1 << stroll;
    // On fire beside water there is always somewhere to run to.
    let mut world = world;
    world.0.insert([2, 0, 0], Block::WATER.default_state());
    mob.fire = 100;
    mob.remember_hit(true);
    mob.ticks = 0;
    mob.tick_goals(&dry(&world), &mut collider);
    assert!(panics(&mob) && !mob.runs(stroll));
}

#[test]
fn a_cow_on_fire_runs_to_the_nearest_water() {
    let mut world = meadow();
    let mut mob = cow();
    mob.fire = 100;
    mob.remember_hit(true);
    let water = Block::WATER.default_state();
    world.0.insert([4, 0, 0], water);
    world.0.insert([2, 0, -1], water);
    // Below the floor and two up: one is looked at, the other not.
    world.0.insert([0, 2, 0], water);
    assert_eq!(mob.escape(&dry(&world)), Some([2.0, 0.0, -1.0]));
    world.0.insert([0, -1, 0], water);
    assert_eq!(mob.escape(&dry(&world)), Some([0.0, -1.0, 0.0]));
}

#[test]
fn water_is_looked_for_five_blocks_across_and_one_up_or_down() {
    let water = Block::WATER.default_state();
    for (at, found) in [
        ([5, 1, 5], true),
        ([-5, -1, -5], true),
        ([6, 0, 0], false),
        ([0, 0, -6], false),
        ([0, 2, 0], false),
    ] {
        let mut world = World::default();
        world.0.insert(at, water);
        assert_eq!(cow().nearest_water(&world).is_some(), found, "{at:?}");
    }
    // The one in front before the one behind.
    let mut world = World::default();
    world.0.insert([0, 0, -2], water);
    world.0.insert([0, 0, 2], water);
    assert_eq!(cow().nearest_water(&world), Some([0, 0, 2]));
    world.0.insert([0, 0, 0], Block::STONE_SLAB.default_state());
    assert_eq!(cow().nearest_water(&world), None);
}

/// Only fire sends a creature to the water.
#[test]
fn a_cow_which_does_not_burn_does_not_look_for_water() {
    let mut world = meadow();
    world.0.insert([2, 0, 0], Block::WATER.default_state());
    let mut mob = cow();
    mob.remember_hit(true);
    for _ in 0..20 {
        assert_ne!(mob.escape(&dry(&world)), Some([2.0, 0.0, 0.0]));
    }
}

/// `PanicGoal` takes the legs only: a frightened cow still looks at who is near.
#[test]
fn a_frightened_cow_still_looks_at_players() {
    let mut world = meadow();
    world.0.insert([2, 0, 0], Block::WATER.default_state());
    let player = [Follower {
        id: 9,
        position: [3.5, 0.0, 0.5],
        eye_height: 1.62,
        yaw: 0.0,
        alive: true,
        height: 1.8,
        width: 0.6_f32.into(),
        attackable: true,
        visibility: 1.0,
        hands: [blazerod_data::Item::AIR; 2],
        crouching: false,
        gilded: false,
        uuid: 0,
    }];
    let seen = Seen {
        players: &player,
        ..dry(&world)
    };
    let look = COW
        .goals
        .iter()
        .position(|goal| goal.1 == Goal::LookAtPlayer(6.0))
        .unwrap();
    let mut mob = cow();
    mob.on_ground = true;
    mob.fire = 100;
    let mut collider = Collider::default();
    let mut both = false;
    for _ in 0..1000 {
        mob.remember_hit(true);
        mob.ticks = 0;
        mob.tick_goals(&seen, &mut collider);
        both |= panics(&mob) && mob.runs(look);
    }
    assert!(both);
}

/// Forgotten on the way, the flight still ends where it was going.
#[test]
fn a_flight_ends_with_its_way_not_with_the_fright() {
    let world = meadow();
    let mut mob = cow();
    mob.walk.way = vec![[3, 0, 0]];
    assert_eq!(mob.fear, 0);
    assert!(mob.goes_on(Goal::Panic(2.0), &dry(&world)));
    mob.walk.way.clear();
    assert!(!mob.goes_on(Goal::Panic(2.0), &dry(&world)));
}

#[test]
fn a_flight_is_to_a_spot_within_five_blocks() {
    let world = meadow();
    let mut mob = cow();
    mob.remember_hit(true);
    let far = (0..300)
        .filter_map(|_| mob.escape(&dry(&world)))
        .map(|spot| (spot[0] - 0.5).abs().max((spot[2] - 0.5).abs()))
        .fold(0.0, f64::max);
    assert_eq!(far, 5.0);
}

/// `DefaultRandomPos`: a cell drawn inside the ground is not brought up out of it.
#[test]
fn a_flight_is_not_to_a_spot_raised_out_of_the_ground() {
    let mut world = World::default();
    for x in -6..=6 {
        for z in -6..=6 {
            for y in -12..=0 {
                world.0.insert([x, y, z], Block::STONE.default_state());
            }
        }
    }
    let mut mob = cow();
    mob.body.position[1] = -5.0;
    mob.remember_hit(true);
    for _ in 0..50 {
        assert_eq!(mob.escape(&dry(&world)), None);
    }
}

#[test]
fn a_waterlogged_block_is_water_to_run_to() {
    let mut world = meadow();
    let slab = Block::STONE_SLAB.default_state();
    let wet = slab.set(properties::WATERLOGGED, true).unwrap();
    world.0.insert([2, 0, 0], wet);
    assert_eq!(cow().nearest_water(&world), Some([2, 0, 0]));
}
