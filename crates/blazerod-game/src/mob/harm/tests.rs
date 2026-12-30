use std::collections::HashMap;

use blazerod_data::{Block, BlockState};

use super::*;
use crate::mob::COW;

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

/// Stone below height 0, then each of `layers` in the cells of its height.
fn world(layers: &[(i32, Block)]) -> World {
    let mut world = World::default();
    for x in -2..=2 {
        for z in -2..=2 {
            world.0.insert([x, -1, z], Block::STONE.default_state());
            for &(y, block) in layers {
                world.0.insert([x, y, z], block.default_state());
            }
        }
    }
    world
}

fn cow(height: f64) -> Mob {
    Mob::new(&COW, 1, 2, [0.5, height, 0.5])
}

/// The falls noted while a cow drops from `height`.
fn falls(world: &World, height: f64) -> Vec<f64> {
    let mut mob = cow(height);
    let mut collider = Collider::default();
    let mut found = Vec::new();
    for _ in 0..200 {
        mob.tick(world, &mut collider, &[], -64);
        let fell = |harm| match harm {
            Harm::Fall(distance, _) => Some(distance),
            _ => None,
        };
        found.extend(mob.harms.drain(..).filter_map(fell));
    }
    found
}

/// Water ends a fall, however shallow: in the tick which crosses it too.
#[test]
fn water_met_on_the_way_ends_a_fall() {
    for height in 4..=40 {
        let shallow = world(&[(0, Block::WATER)]);
        assert_eq!(
            falls(&shallow, f64::from(height)),
            Vec::<f64>::new(),
            "on the floor, {height}"
        );
        let sheet = world(&[(2, Block::WATER)]);
        let noted = falls(&sheet, f64::from(height));
        // Only the two blocks under the water count.
        assert!(noted.iter().all(|&d| d < 3.0), "{height}: {noted:?}");
    }
}

/// Lava halves the fall of the ticks spent in it (`getFallDistanceMultiplier`).
#[test]
fn lava_stood_in_halves_a_fall() {
    let dry = falls(&world(&[]), 8.0);
    let through = falls(&world(&[(0, Block::LAVA), (1, Block::LAVA)]), 8.0);
    assert_eq!(dry.len(), 1);
    assert!(through.iter().all(|&d| d < dry[0] / 2.0), "{through:?}");
    let mut mob = cow(0.0);
    mob.body.fall_distance = 8.0;
    mob.tick(
        &world(&[(0, Block::LAVA)]),
        &mut Collider::default(),
        &[],
        -64,
    );
    assert!(mob.body.fall_distance <= 4.1, "{}", mob.body.fall_distance);
}

/// A fall fast enough to cross a sheet of water and land in one tick is ended all the same.
#[test]
fn water_crossed_in_one_tick_ends_a_fall() {
    let mut mob = cow(3.5);
    mob.body.fall_distance = 10.0;
    mob.body.velocity[1] = -5.0;
    mob.tick(
        &world(&[(2, Block::WATER)]),
        &mut Collider::default(),
        &[],
        -64,
    );
    assert!(
        mob.on_ground && mob.position[1] == 0.0,
        "{:?}",
        mob.position
    );
    assert_eq!(mob.body.fall_distance, 0.0);
    let fell = |harm: &Harm| matches!(harm, Harm::Fall(..));
    assert!(!mob.harms.iter().any(fell), "{:?}", mob.harms);
}
