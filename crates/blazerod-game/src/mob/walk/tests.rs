use std::collections::HashMap;

use blazerod_data::{Block, BlockState};

use super::*;
use crate::experience_orb::Follower;
use crate::mob::COW;

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

/// `floor` below height 0.
fn world(floor: Block) -> World {
    let mut world = World::default();
    for x in -24..=24 {
        for z in -24..=24 {
            for y in -9..0 {
                world.0.insert([x, y, z], floor.default_state());
            }
        }
    }
    world
}

fn dry(world: &World) -> Seen<'_, World> {
    Seen {
        world,
        players: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    }
}

fn cow() -> Mob {
    Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5])
}

impl Mob {
    /// One tick of walking, without the goals.
    fn tick_walking(&mut self, seen: &Seen<World>, collider: &mut Collider) {
        let (water, lava) = super::super::fluid_heights(seen.world, &self.body).into();
        // What `FloatGoal` asks.
        self.control.jump = water > 0.4;
        self.navigate(seen);
        self.steer(seen.world, water > 0.0 || lava > 0.0);
        self.jump((water, lava));
        if water > 0.0 || lava > 0.0 {
            self.swim(seen.world, collider, 0.08, (water, lava));
        } else {
            self.walk(seen.world, collider, 0.08);
        }
    }
}

/// A cow standing, told to walk to `to`: where it is after `ticks`, with no goal of its own.
fn walked(world: &World, to: [f64; 3], ticks: u32) -> Mob {
    let mut mob = cow();
    let mut collider = Collider::default();
    mob.on_ground = true;
    for tick in 0..ticks {
        let seen = dry(world);
        if tick == 0 {
            mob.walk_to(&seen, &mut collider, to, 1.0);
        }
        mob.navigate(&seen);
        mob.steer(world, false);
        mob.jump((0.0, 0.0));
        let gravity = 0.08;
        mob.walk(world, &mut collider, gravity);
    }
    mob
}

fn near(mob: &Mob, to: [f64; 3]) -> bool {
    squared(mob.position, to).sqrt() < 1.5
}

#[test]
fn a_cow_walks_to_where_it_is_told_and_stops() {
    let to = [6.5, 0.0, 4.5];
    let mob = walked(&world(Block::STONE), to, 200);
    assert!(near(&mob, to), "{:?}", mob.position);
    assert!(mob.walk.done() && mob.velocity[0].abs() < 0.01);
    assert_eq!(mob.walk.forward, 0.0);
    // Not there at once: 0.2 of speed is about two blocks a second.
    let early = walked(&world(Block::STONE), to, 20);
    assert!(!near(&early, to), "{:?}", early.position);
    assert!(early.position[0] > 1.0, "{:?}", early.position);
}

#[test]
fn a_cow_jumps_up_a_step_on_its_way() {
    let mut steps = world(Block::STONE);
    for x in 3..=10 {
        for z in -24..=24 {
            steps.0.insert([x, 0, z], Block::STONE.default_state());
        }
    }
    let to = [6.5, 1.0, 0.5];
    let mob = walked(&steps, to, 200);
    assert!(near(&mob, to), "{:?}", mob.position);
}

/// The strolls of a cow alone for two minutes, with a player `east` blocks away: how far from
/// where it was it got.
fn strolled(world: &World, east: f64) -> f64 {
    let mut mob = cow();
    let mut collider = Collider::default();
    let player = [Follower {
        id: 9,
        position: [0.5 + east, 0.0, 0.5],
        eye_height: 1.62,
        alive: true,
    }];
    let mut most: f64 = 0.0;
    for _ in 0..2400 {
        mob.tick(world, &mut collider, &player, -64);
        most = most.max(squared(mob.position, [0.5, 0.0, 0.5]).sqrt());
    }
    most
}

#[test]
fn a_cow_strolls_while_a_player_is_within_32_blocks() {
    let grass = world(Block::GRASS_BLOCK);
    assert!(strolled(&grass, 20.0) > 4.0);
    // Far from all: no stroll begins after five seconds, and the first chance is small.
    let alone = strolled(&grass, 100.0);
    assert!(alone < 12.0, "{alone}");
}

#[test]
fn a_stroll_goes_to_grass_and_keeps_out_of_water() {
    let mut world = world(Block::STONE);
    for x in 2..=24 {
        for z in -24..=24 {
            world
                .0
                .insert([x, -1, z], Block::GRASS_BLOCK.default_state());
        }
    }
    let mut mob = cow();
    let mut spots = |world: &World| -> Vec<[f64; 3]> {
        (0..50).filter_map(|_| mob.wander(&dry(world))).collect()
    };
    let drawn = spots(&world);
    // Grass is worth far more than stone: taken whenever one of the ten draws finds it.
    let grassy = drawn.iter().filter(|spot| spot[0] > 2.0).count();
    assert!(
        drawn.len() > 40 && grassy * 4 > drawn.len() * 3,
        "{drawn:?}"
    );
    assert!(drawn.iter().all(|spot| spot[1] == 0.0), "{drawn:?}");
    for z in -24..=24 {
        for x in 2..=24 {
            world.0.insert([x, 0, z], Block::WATER.default_state());
        }
    }
    let drawn = spots(&world);
    assert!(drawn.iter().all(|spot| spot[0] < 2.0), "{drawn:?}");
}

#[test]
fn a_cow_swims_to_a_bank_and_climbs_out() {
    let mut pool = world(Block::STONE);
    for x in -3..=2 {
        for z in -3..=3 {
            for y in -3..0 {
                pool.0.insert([x, y, z], Block::WATER.default_state());
            }
        }
    }
    let mut mob = cow();
    mob.body.position[1] = -1.5;
    let mut collider = Collider::default();
    for tick in 0..200 {
        let seen = Seen {
            fluids: super::super::fluid_heights(&pool, &mob.body).into(),
            ..dry(&pool)
        };
        if tick % 40 == 0 {
            mob.walk_to(&seen, &mut collider, [6.5, 0.0, 0.5], 1.0);
        }
        mob.tick_walking(&seen, &mut collider);
    }
    assert!(
        mob.position[0] > 3.0 && mob.position[1] == 0.0,
        "{:?}",
        mob.position
    );
}

/// A wall put up in the way after it was found: given up.
#[test]
fn a_cow_which_gets_nowhere_gives_its_way_up() {
    let mut floor = world(Block::STONE);
    let mut mob = cow();
    let mut collider = Collider::default();
    mob.on_ground = true;
    mob.walk_to(&dry(&floor), &mut collider, [8.5, 0.0, 0.5], 1.0);
    for y in 0..3 {
        for z in -24..=24 {
            floor.0.insert([3, y, z], Block::STONE.default_state());
        }
    }
    let mut ticks = 0;
    while !mob.walk.done() {
        mob.tick_walking(&dry(&floor), &mut collider);
        ticks += 1;
        assert!(ticks < 300, "{:?}", mob.position);
    }
    assert!(ticks > 20, "{ticks}");
}

#[test]
fn a_hit_counts_as_action_again() {
    let mut mob = cow();
    mob.idle = 500;
    mob.hurt(1.0, false);
    assert_eq!(mob.idle, 0);
}

#[test]
fn the_head_stays_within_75_degrees_of_the_body_while_walking() {
    let mut mob = cow();
    mob.walk.way = vec![[5, 0, 0]];
    mob.control.look_at([0.5, 1.3, -5.0]);
    for _ in 0..30 {
        mob.control.look_at([0.5, 1.3, -5.0]);
        mob.turn_head();
    }
    assert_eq!(mob.head_yaw, 75.0_f32.copysign(mob.head_yaw));
}
