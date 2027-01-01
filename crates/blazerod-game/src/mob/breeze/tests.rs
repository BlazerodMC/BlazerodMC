use std::collections::HashMap;

use blazerod_data::{BlockState, Item};

use super::*;
use crate::mob::BREEZE;

#[derive(Default)]
struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

fn player(east: f64) -> Follower {
    Follower {
        id: 7,
        position: [east, 0.0, 0.0],
        eye_height: 1.62,
        yaw: 0.0,
        height: 1.8,
        width: 0.6,
        alive: true,
        attackable: true,
        visibility: 1.0,
        hands: [Item::AIR; 2],
        crouching: false,
        gilded: false,
        uuid: 0,
    }
}

/// One at the origin which wants to shoot.
fn eager() -> Mob {
    let mut mob = Mob::new(&BREEZE, 1, 2, [0.0; 3]);
    mob.breeze.eager.set(EAGER);
    mob
}

#[test]
fn it_inhales_only_for_one_closer_than_sixteen_blocks() {
    for (far, inhales) in [(15.9, true), (16.0, false)] {
        let mut mob = eager();
        mob.go_on_shooting(Some(player(far)));
        assert_eq!(mob.pose() == Pose::Shooting, inhales, "{far}");
        // Too far, it no longer wants to.
        assert_eq!(mob.breeze.eager.gone(), !inhales);
    }
}

#[test]
fn with_nobody_left_it_no_longer_wants_to_shoot() {
    let mut mob = eager();
    let world = World::default();
    let seen = Seen {
        world: &world,
        players: &[],
        others: &[],
        kin: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    };
    mob.tick_breeze(&seen, &mut Collider::default());
    assert!(mob.breeze.eager.gone());
}
