use std::collections::HashMap;

use blazerod_data::{Block, BlockState};

use super::*;

mod spots;
use crate::experience_orb::Follower;
use crate::mob::{COW, Species};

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
        others: &[],
        kin: &[],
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

/// A way is as long as the follow range of its kind lets it be.
#[test]
fn a_kind_with_a_longer_follow_range_finds_a_longer_way() {
    static FAR: Species = Species {
        follow_range: 35.0,
        ..COW
    };
    let ground = world(Block::STONE);
    let end = |species| {
        let mut mob = Mob::new(species, 1, 2, [0.5, 0.0, 0.5]);
        mob.on_ground = true;
        let mut collider = Collider::default();
        mob.walk_to(&dry(&ground), &mut collider, [22.5, 0.0, 0.5], 1.0);
        mob.walk.way.last().map_or(0, |at| at[0])
    };
    assert!(end(&COW) <= 16, "{}", end(&COW));
    assert!(end(&FAR) >= 21, "{}", end(&FAR));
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
            others: &[],
            kin: &[],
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
    mob.hurt(1.0, false, false, 0.0, 1.0);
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

/// A node which is not reached in three times the time it should take is given up, before the
/// five seconds of the other check.
#[test]
fn a_node_waited_for_too_long_gives_the_way_up() {
    let mut mob = cow();
    let node = [0, 2, 0];
    (mob.walk.way, mob.walk.speed) = (vec![node], 2.0);
    let mut ticks = 0;
    while !mob.walk.done() {
        mob.walk.ticks += 1;
        mob.follow(&World::default(), mob.position, node);
        ticks += 1;
        assert!(ticks < 90, "{ticks}");
    }
    assert!(ticks > 55, "{ticks}");
}

/// `canUpdatePath`: in the air no way is looked for, which would be sought down to the bottom
/// of the world.
#[test]
fn a_cow_in_the_air_looks_for_no_way() {
    let floor = world(Block::STONE);
    let mut mob = cow();
    let mut collider = Collider::default();
    mob.body.position[1] = 5.0;
    mob.on_ground = false;
    mob.walk_to(&dry(&floor), &mut collider, [6.5, 0.0, 0.5], 1.0);
    assert!(mob.walk.done());
    mob.on_ground = true;
    mob.body.position[1] = 0.0;
    mob.walk_to(&dry(&floor), &mut collider, [6.5, 0.0, 0.5], 1.0);
    assert!(!mob.walk.done());
}

/// Swimming, a corner is cut as seen from the surface, not from where the cow is under it.
#[test]
fn a_swimming_cow_cuts_a_corner_as_from_the_surface() {
    let mut pool = world(Block::STONE);
    for x in 0..=1 {
        for y in -3..0 {
            pool.0.insert([x, y, 0], Block::WATER.default_state());
        }
    }
    let mut mob = cow();
    mob.body.position = [1.1, -1.5, 0.5];
    mob.walk.way = vec![[0, 0, 0], [1, 0, 0]];
    let seen = Seen {
        others: &[],
        kin: &[],
        fluids: (1.4, 0.0),
        ..dry(&pool)
    };
    mob.navigate(&seen);
    assert_eq!(mob.walk.next, 1);
}

/// Each node is walked to at the height of the floor under it.
#[test]
fn a_node_over_a_slab_is_walked_to_at_the_top_of_the_slab() {
    let mut floor = world(Block::STONE);
    floor
        .0
        .insert([3, -1, 0], Block::STONE_SLAB.default_state());
    let mut mob = cow();
    mob.on_ground = true;
    mob.walk.way = vec![[3, 0, 0]];
    mob.navigate(&dry(&floor));
    assert_eq!(mob.walk.wanted, Some([3.5, -0.5, 0.5]));
}

#[test]
fn a_falling_cow_goes_on_from_the_node_under_it() {
    let floor = world(Block::STONE);
    let mut mob = cow();
    mob.body.position[1] = 1.2;
    mob.on_ground = false;
    mob.walk.way = vec![[0, 0, 0], [1, 0, 0]];
    mob.navigate(&dry(&floor));
    assert_eq!(mob.walk.next, 1);
}

/// Between a node and the next, and nearer the next: the node is left.
#[test]
fn a_node_already_passed_is_not_gone_back_to() {
    let mut mob = cow();
    mob.body.position = [2.1, 0.0, 0.5];
    mob.walk.way = vec![[1, 0, 0], [2, 0, 0]];
    mob.follow(&World::default(), mob.position, [1, 0, 0]);
    assert_eq!(mob.walk.next, 1);
}

#[test]
fn a_cow_turns_a_quarter_turn_a_tick_at_most() {
    let mut mob = cow();
    mob.walk.modifier = 1.0;
    mob.walk.wanted = Some([0.5, 0.0, -5.0]);
    mob.steer(&world(Block::STONE), false);
    assert_eq!(mob.yaw, 270.0);
}

#[test]
fn a_jump_goes_on_until_it_lands() {
    let floor = world(Block::STONE);
    let mut mob = cow();
    (mob.walk.jumping, mob.walk.modifier) = (true, 1.0);
    mob.on_ground = false;
    mob.steer(&floor, false);
    assert!(mob.walk.jumping && mob.walk.forward > 0.0);
    mob.on_ground = true;
    mob.steer(&floor, false);
    assert!(!mob.walk.jumping);
}

#[test]
fn a_cow_jumps_out_of_a_slab_it_stands_in() {
    let mut floor = world(Block::STONE);
    floor.0.insert([0, 0, 0], Block::STONE_SLAB.default_state());
    let mut mob = cow();
    mob.body.position[1] = 0.2;
    mob.walk.wanted = Some([5.5, 0.2, 0.5]);
    mob.steer(&floor, false);
    assert!(mob.control.jump);
}

/// `jumpOutOfFluid` only where there is room out of the fluid.
#[test]
fn a_cow_does_not_jump_at_a_wall_under_water() {
    let pool = world(Block::WATER);
    let mut mob = cow();
    mob.body.position[1] = -4.0;
    (mob.control.jumping, mob.body.horizontal_collision) = (true, true);
    mob.leave_fluid(&pool, &mut Collider::default(), -4.0);
    assert_eq!(mob.velocity[1], 0.0);
}

/// Where the legs push a cow which starts from rest, facing south, in one tick.
fn pushed(floor: Block, on_ground: bool) -> f64 {
    let mut mob = cow();
    mob.on_ground = on_ground;
    (mob.walk.forward, mob.walk.speed) = (0.2, 0.2);
    mob.walk(&world(floor), &mut Collider::default(), 0.08);
    mob.position[2] - 0.5
}

/// The input, less two hundredths, times the speed: less on ice, and a fiftieth in the air.
#[test]
fn the_push_of_the_legs_is_by_what_is_underfoot() {
    let input = f64::from(0.2_f32 * 0.98);
    let slip = f64::from(0.98_f32);
    let ice = 0.2 * 0.216 / (slip * slip * slip);
    for (floor, on_ground, speed) in [
        (Block::STONE, true, 0.2),
        (Block::ICE, true, ice),
        (Block::STONE, false, 0.02),
    ] {
        let moved = pushed(floor, on_ground);
        assert!((moved - input * speed).abs() < 1.0e-7, "{floor:?} {moved}");
    }
}

#[test]
fn a_dead_cow_walks_no_more() {
    let mut mob = cow();
    mob.walk.forward = 0.2;
    mob.health = 0.0;
    mob.tick(&world(Block::STONE), &mut Collider::default(), &[], -64);
    assert_eq!(mob.walk.forward, 0.0);
}

#[test]
fn only_a_player_within_32_blocks_counts_as_action() {
    let floor = world(Block::STONE);
    // As vanilla: started anew by the despawn check, then counted by the tick which follows.
    for (east, idle) in [(31.0, 1), (33.0, 8)] {
        let mut mob = cow();
        mob.idle = 7;
        let player = Follower {
            id: 9,
            position: [0.5 + east, 0.0, 0.5],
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
        };
        mob.tick(&floor, &mut Collider::default(), &[player], -64);
        assert_eq!(mob.idle, idle, "{east}");
    }
}

/// The last cell of the way found to `to`.
fn way_ends(world: &World, to: [f64; 3]) -> [i32; 3] {
    let mut mob = cow();
    mob.on_ground = true;
    mob.walk_to(&dry(world), &mut Collider::default(), to, 1.0);
    *mob.walk.way.last().unwrap()
}

/// `findSurfacePosition`: a target in the air or in the ground is brought to the floor, not
/// walked towards up a stair or down a pit.
#[test]
fn a_target_off_the_floor_is_brought_to_it() {
    let mut stairs = world(Block::STONE);
    for step in 0..5 {
        for y in 0..=step {
            stairs
                .0
                .insert([3, y, 3 + step], Block::STONE.default_state());
        }
    }
    // The search stops a block short of its target.
    let end = way_ends(&stairs, [3.5, 8.0, 0.5]);
    assert!(end == [2, 0, 0] || end == [3, 0, 0], "{end:?}");
    let mut pit = world(Block::STONE);
    pit.0.remove(&[7, -1, 0]);
    pit.0.remove(&[7, -2, 0]);
    let end = way_ends(&pit, [6.5, -3.0, 0.5]);
    assert!(end == [5, 0, 0] || end == [6, 0, 0], "{end:?}");
}

#[test]
fn the_same_way_found_again_is_not_started_over() {
    let floor = world(Block::STONE);
    let mut mob = cow();
    let mut collider = Collider::default();
    mob.on_ground = true;
    mob.walk_to(&dry(&floor), &mut collider, [6.5, 0.0, 0.5], 1.0);
    mob.walk.next = 2;
    mob.walk_to(&dry(&floor), &mut collider, [6.5, 0.0, 0.5], 1.0);
    assert_eq!(mob.walk.next, 2);
}

/// Beside fire a corner is not cut.
#[test]
fn a_corner_beside_fire_is_not_cut() {
    let mut floor = world(Block::STONE);
    floor.0.insert([1, 0, 1], Block::FIRE.default_state());
    let mut mob = cow();
    mob.body.position = [2.1, 0.0, 0.5];
    mob.walk.way = vec![[1, 0, 0], [2, 0, 0]];
    mob.follow(&floor, mob.position, [1, 0, 0]);
    assert_eq!(mob.walk.next, 0);
}

/// A calf has to come nearer its node than 0.525 blocks, a cow than 0.45.
#[test]
fn a_calf_counts_a_node_as_reached_from_a_little_farther() {
    for (age, next) in [(-24_000, 1), (0, 0)] {
        let mut mob = cow();
        mob.age = age;
        mob.body.position = [0.99, 0.0, 0.5];
        mob.walk.way = vec![[0, 0, 0]];
        mob.follow(&World::default(), mob.position, [0, 0, 0]);
        assert_eq!(mob.walk.next, next, "{age}");
    }
}

/// `advancePath`: a node reached starts the five seconds again.
#[test]
fn a_node_reached_starts_the_watch_on_progress_again() {
    let mut mob = cow();
    (mob.walk.way, mob.walk.speed, mob.walk.ticks) = (vec![[0, 0, 0], [9, 0, 0]], 0.2, 101);
    mob.follow(&World::default(), mob.position, [0, 0, 0]);
    assert_eq!((mob.walk.next, mob.walk.checked), (1, 101));
    assert!(!mob.walk.done());
}

/// In the air a node is left once the height, rounded to the nearest block, is above it.
#[test]
fn a_cow_in_the_air_leaves_a_node_from_half_a_block_up() {
    let floor = world(Block::STONE);
    for (y, next) in [(0.3, 0), (0.6, 1)] {
        let mut mob = cow();
        mob.body.position[1] = y;
        mob.on_ground = false;
        mob.walk.way = vec![[0, 0, 0], [1, 0, 0]];
        mob.navigate(&dry(&floor));
        assert_eq!(mob.walk.next, next, "{y}");
    }
}

#[test]
fn swimming_far_under_the_surface_the_feet_are_followed_from() {
    let mut pool = world(Block::STONE);
    for y in 0..40 {
        pool.0.insert([0, y, 0], Block::WATER.default_state());
    }
    let mut mob = cow();
    for (y, from) in [(30.5, 40.0), (2.5, 2.0)] {
        mob.body.position[1] = y;
        assert_eq!(mob.surface(&pool, 1.0)[1], from);
    }
}

/// The ticks between two looks at the same node are waited ones too.
#[test]
fn the_ticks_in_the_air_count_for_the_node() {
    let mut mob = cow();
    let node = [0, 2, 0];
    (mob.walk.way, mob.walk.speed) = (vec![node], 2.0);
    mob.walk.ticks = 1;
    mob.follow(&World::default(), mob.position, node);
    mob.walk.ticks = 90;
    mob.follow(&World::default(), mob.position, node);
    assert!(mob.walk.done());
}

#[test]
fn a_cow_in_water_looks_farther_for_a_bank() {
    let floor = world(Block::STONE);
    let mut mob = cow();
    let seen = Seen {
        others: &[],
        kin: &[],
        fluids: (1.0, 0.0),
        ..dry(&floor)
    };
    let far = (0..200)
        .filter_map(|_| mob.wander(&seen))
        .map(|spot| (spot[0] - 0.5).abs().max((spot[2] - 0.5).abs()))
        .fold(0.0, f64::max);
    assert_eq!(far, 15.0);
}

#[test]
fn a_cow_in_lava_looks_for_a_way() {
    let floor = world(Block::STONE);
    let mut mob = cow();
    mob.on_ground = false;
    let seen = Seen {
        others: &[],
        kin: &[],
        fluids: (0.0, 1.0),
        ..dry(&floor)
    };
    mob.walk_to(&seen, &mut Collider::default(), [4.5, 0.0, 0.5], 1.0);
    assert!(!mob.walk.done());
}

/// Under a wall which leaves one block free: a calf goes, a cow does not.
#[test]
fn a_calf_finds_its_way_under_what_stops_a_cow() {
    let mut walled = world(Block::STONE);
    for z in -24..=24 {
        for y in 1..4 {
            walled.0.insert([3, y, z], Block::STONE.default_state());
        }
    }
    for (age, through) in [(-24_000, true), (0, false)] {
        let mut mob = cow();
        (mob.age, mob.on_ground) = (age, true);
        mob.walk_to(
            &dry(&walled),
            &mut Collider::default(),
            [6.5, 0.0, 0.5],
            1.0,
        );
        let end = mob.walk.way.last().unwrap()[0];
        assert_eq!(end > 3, through, "{age} {end}");
    }
}

/// What the legs do about a spot `to` of a cow at the middle of `floor`.
fn steered(floor: &World, to: [f64; 3]) -> Mob {
    let mut mob = cow();
    mob.walk.modifier = 1.0;
    mob.walk.wanted = Some(to);
    mob.steer(floor, false);
    mob
}

#[test]
fn a_cow_walks_at_the_speed_of_its_attribute() {
    let floor = world(Block::STONE);
    let mut mob = cow();
    let mut speed = blazerod_nbt::Compound::new();
    let id = blazerod_nbt::Tag::String("minecraft:movement_speed".into());
    speed.insert("id", id);
    speed.insert("base", blazerod_nbt::Tag::Double(0.5));
    let list = vec![blazerod_nbt::Tag::Compound(speed)];
    mob.set_tag("attributes", blazerod_nbt::Tag::List(list));
    (mob.walk.modifier, mob.walk.wanted) = (2.0, Some([5.5, 0.0, 0.5]));
    mob.steer(&floor, false);
    assert_eq!(mob.walk.speed, 1.0);
}

#[test]
fn a_step_is_jumped_only_from_within_a_block_of_it() {
    let floor = world(Block::STONE);
    assert!(steered(&floor, [1.0, 1.0, 0.5]).control.jump);
    assert!(!steered(&floor, [3.5, 1.0, 0.5]).control.jump);
}

#[test]
fn a_door_stood_in_is_not_jumped_out_of() {
    let mut floor = world(Block::STONE);
    floor.0.insert([0, 0, 0], Block::OAK_DOOR.default_state());
    assert!(!steered(&floor, [5.5, 0.0, 0.5]).control.jump);
}

#[test]
fn a_cow_already_there_stands() {
    let mob = steered(&world(Block::STONE), [0.5, 0.0, 0.5]);
    assert_eq!((mob.walk.forward, mob.yaw), (0.0, 0.0));
}

/// At the speed of a stroll, a cow which made less than a block in five seconds gives up.
#[test]
fn five_seconds_of_less_than_a_block_give_the_way_up() {
    for (moved, done) in [(0.5, true), (1.5, false)] {
        let mut mob = cow();
        (mob.walk.way, mob.walk.speed, mob.walk.ticks) = (vec![[9, 0, 0]], 0.2, 101);
        mob.walk.checked_at = mob.position;
        let at = [0.5 + moved, 0.0, 0.5];
        mob.follow(&World::default(), at, [9, 0, 0]);
        assert_eq!(mob.walk.done(), done, "{moved}");
    }
}

/// `resetStuckCheck` starts from the height a way is followed from, not from that of the feet.
#[test]
fn the_watch_on_progress_starts_from_the_height_followed_from() {
    let floor = world(Block::STONE);
    for (y, from) in [(0.3, 0.0), (0.6, 1.0)] {
        let mut mob = cow();
        mob.body.position[1] = y;
        mob.on_ground = true;
        mob.walk_to(&dry(&floor), &mut Collider::default(), [6.5, 0.0, 0.5], 1.0);
        assert!(!mob.walk.done());
        assert_eq!(mob.walk.checked_at[1], from, "{y}");
    }
}

/// What every tick of a walking cow asks of the tags is not looked up by name, stood in a block
/// with a shape or not.
#[test]
fn walking_looks_no_tag_up_by_name() {
    let mut floor = world(Block::STONE);
    floor.0.insert([0, 0, 0], Block::STONE_SLAB.default_state());
    let mut mob = cow();
    let mut collider = Collider::default();
    mob.body.position[1] = 0.2;
    let by_name = || crate::mob::tests::BY_NAME.with(std::cell::Cell::get);
    let before = by_name();
    for _ in 0..3 {
        mob.walk.wanted = Some([5.5, 0.2, 0.5]);
        mob.steer(&floor, false);
        mob.walk(&floor, &mut collider, 0.08);
    }
    assert_eq!(by_name(), before);
}

/// The floor of [`world`], lit at full day east of 0 and dark west of it.
struct Shaded(World);

impl BlockView for Shaded {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.block_state(x, y, z)
    }

    fn brightness(&self, x: i32, _: i32, _: i32) -> u8 {
        if x < 0 { 0 } else { 15 }
    }
}

/// `getWalkTargetValue`: a monster strolls to the dark, an animal to the light.
#[test]
fn a_monster_strolls_to_the_dark_and_an_animal_to_the_light() {
    let shaded = Shaded(world(Block::STONE));
    let seen = Seen {
        others: &[],
        kin: &[],
        world: &shaded,
        players: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    };
    for uuid in 1..20 {
        let spot = |species| {
            let mut mob = Mob::new(species, 1, uuid, [0.5, 0.0, 0.5]);
            mob.random_spot(&seen, [10, 0], true).unwrap()[0]
        };
        assert!(spot(&crate::mob::ZOMBIE) < 0.0, "{uuid}");
        assert!(spot(&COW) > 0.0, "{uuid}");
    }
}
