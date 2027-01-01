use std::collections::HashMap;

use blazerod_data::{Block, BlockState, Item, SoundEvent};

use super::LavaFloor;
use crate::collision::{BlockView, Collider};
use crate::experience_orb::Follower;
use crate::mob::harm::Harm;
use crate::mob::path::Kind;
use crate::mob::{Mob, STRIDER};

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

/// Stone below height 0, `block` in the cells of heights 0 to `depth`.
fn world(block: Block, depth: i32) -> World {
    let mut world = World::default();
    for x in -8..=8 {
        for z in -8..=8 {
            world.0.insert([x, -1, z], Block::STONE.default_state());
            for y in 0..depth {
                world.0.insert([x, y, z], block.default_state());
            }
        }
    }
    world
}

fn strider(at: [f64; 3]) -> Mob {
    Mob::new(&STRIDER, 1, 2, at)
}

fn ticks(mob: &mut Mob, world: &World, count: u32) {
    let mut collider = Collider::default();
    for _ in 0..count {
        mob.tick(world, &mut collider, &[], -64);
    }
}

#[test]
fn a_strider_stands_on_lava_and_comes_up_out_of_it() {
    let pool = world(Block::LAVA, 3);
    for height in [4.0, 0.2] {
        let mut mob = strider([-0.5, height, -0.5]);
        ticks(&mut mob, &pool, 200);
        assert!(
            (mob.position[1] - 2.5).abs() < 0.06,
            "from {height}: {}",
            mob.position[1]
        );
        assert_eq!(mob.fall_distance, 0.0);
        assert!(!mob.strider.cold);
    }
}

#[test]
fn the_floor_of_lava_is_the_lower_half_of_a_source_with_none_above() {
    let slab = Block::SMOOTH_STONE_SLAB.default_state();
    let mut world = world(Block::LAVA, 2);
    let flowing = Block::LAVA
        .default_state()
        .with_property("level", "1")
        .unwrap();
    world.0.insert([3, 1, 0], flowing);
    let at = |feet, [x, y, z]: [i32; 3]| {
        let floor = LavaFloor {
            world: &world,
            feet,
        };
        floor.block_state(x, y, z)
    };
    assert_eq!(at(1.5, [0, 1, 0]), Some(slab));
    // Its feet under the half, lava above, and lava which flows: no floor.
    assert_ne!(at(1.4, [0, 1, 0]), Some(slab));
    assert_ne!(at(1.5, [0, 0, 0]), Some(slab));
    assert_eq!(at(1.5, [3, 1, 0]), Some(flowing));
}

#[test]
fn a_strider_shivers_and_slows_out_of_all_that_is_warm() {
    let mut mob = strider([0.5, 0.0, 0.5]);
    ticks(&mut mob, &world(Block::AIR, 0), 1);
    assert!(mob.strider.cold);
    let slow = f64::from(0.175_f32) * (1.0 + f64::from(-0.34_f32));
    assert!((mob.movement_speed() - slow).abs() < 1.0e-9);
    // A warm block under it, then lava around it.
    let mut warm = world(Block::AIR, 0);
    for x in -2..=2 {
        for z in -2..=2 {
            warm.0.insert([x, -1, z], Block::LAVA.default_state());
        }
    }
    let mut mob = strider([0.5, 0.0, 0.5]);
    ticks(&mut mob, &warm, 1);
    assert!(!mob.strider.cold);
    assert_eq!(mob.movement_speed(), f64::from(0.175_f32));
}

#[test]
fn water_hurts_a_strider() {
    let mut mob = strider([0.5, 0.0, 0.5]);
    ticks(&mut mob, &world(Block::WATER, 2), 1);
    assert!(mob.harms.contains(&Harm::Block("minecraft:drown", 1.0)));
}

#[test]
fn a_strider_goes_to_the_lava_it_finds() {
    let mut ground = world(Block::AIR, 0);
    for x in 3..=8 {
        for z in -8..=8 {
            ground.0.insert([x, -1, z], Block::LAVA.default_state());
        }
    }
    let mut mob = strider([0.5, 0.0, 0.5]);
    let mut collider = Collider::default();
    for _ in 0..160 {
        // One long left alone strolls no more: only the goal to the lava takes it there.
        mob.idle = 1000;
        mob.tick(&ground, &mut collider, &[], -64);
    }
    assert!(mob.position[0] > 3.0, "{:?}", mob.position);
}

#[test]
fn a_strider_walks_through_lava_and_fire_and_not_into_water() {
    let mob = strider([0.5, 0.0, 0.5]);
    let gait = mob.gait();
    for kind in [Kind::Lava, Kind::Fire, Kind::FireNear] {
        assert_eq!(gait.malus(kind), 0.0, "{kind:?}");
    }
    assert!(gait.malus(Kind::Water) < 0.0);
    assert_eq!(gait.malus(Kind::Fence), -1.0);
}

#[test]
fn a_strider_is_heard_stepping_loud_and_another_way_on_lava() {
    for (block, step) in [
        (Block::STONE, SoundEvent::ENTITY_STRIDER_STEP),
        (Block::LAVA, SoundEvent::ENTITY_STRIDER_STEP_LAVA),
    ] {
        let floor = world(block, 1);
        let top = if block == Block::LAVA { 0.5 } else { 1.0 };
        let mut mob = strider([0.5, top, 0.5]);
        let mut heard = Vec::new();
        let mut collider = Collider::default();
        for _ in 0..40 {
            mob.velocity = [0.15, mob.velocity[1], 0.0];
            mob.tick(&floor, &mut collider, &[], -64);
            heard.append(&mut mob.noises);
        }
        assert!(
            heard
                .iter()
                .any(|noise| noise.sound == step && noise.volume == 1.0),
            "{block:?}: {heard:?}"
        );
    }
}

/// How far the strider goes in 6000 ticks of strolls, and that it stays west of `east`.
fn strolls(world: &World, from: [f64; 3], east: f64) -> f64 {
    let mut mob = strider(from);
    let mut collider = Collider::default();
    let mut walked = 0.0;
    for _ in 0..6000 {
        // As with a player near: one long left alone strolls no more.
        mob.idle = 0;
        let from = mob.position;
        mob.tick(world, &mut collider, &[], -64);
        walked += (mob.position[0] - from[0]).hypot(mob.position[2] - from[2]);
        assert!(mob.position[0] < east, "{:?}", mob.position);
    }
    walked
}

#[test]
fn a_strider_in_its_lava_does_not_stroll_out_of_it() {
    let mut shore = world(Block::AIR, 0);
    for z in -8..=8 {
        for x in -8..=0 {
            shore.0.insert([x, 0, z], Block::LAVA.default_state());
        }
        for x in 1..=8 {
            shore.0.insert([x, 0, z], Block::STONE.default_state());
        }
    }
    let walked = strolls(&shore, [-2.5, 0.5, 0.5], 1.0);
    assert!(walked > 10.0, "{walked}");
}

#[test]
fn a_strider_strolls_over_lava_with_nothing_solid_near() {
    // Deeper than a spot is looked for below it: only the lava itself can be stopped in.
    let deep = world(Block::LAVA, 10);
    let walked = strolls(&deep, [0.5, 9.5, 0.5], 30.0);
    assert!(walked > 10.0, "{walked}");
}

#[test]
fn fire_does_not_take_to_a_strider() {
    let mut mob = strider([0.5, 0.0, 0.5]);
    mob.ignite(100);
    assert_eq!(mob.fire, 0);
}

#[test]
fn a_strider_which_follows_the_fungus_warbles_and_says_nothing_idle() {
    let mut mob = strider([0.5, 0.0, 0.5]);
    let floor = world(Block::AIR, 0);
    let holder = Follower {
        id: 7,
        position: [6.5, 0.0, 0.5],
        eye_height: 1.62,
        yaw: 0.0,
        alive: true,
        height: 1.8,
        width: 0.6_f32.into(),
        attackable: true,
        visibility: 1.0,
        hands: [Item::WARPED_FUNGUS, Item::AIR],
        crouching: false,
        gilded: false,
        uuid: 0,
    };
    let mut collider = Collider::default();
    let mut warbled = false;
    for _ in 0..2000 {
        // Held at its distance, so that it goes on following.
        mob.position = [0.5, 0.0, 0.5];
        mob.tick(&floor, &mut collider, &[holder], -64);
        let happy = SoundEvent::ENTITY_STRIDER_HAPPY;
        warbled |= mob.noises.iter().any(|noise| noise.sound == happy);
        mob.noises.clear();
    }
    assert!(warbled);
    mob.play_ambient();
    assert!(mob.noises.is_empty(), "{:?}", mob.noises);
}
