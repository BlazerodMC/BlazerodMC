use super::*;

/// Where one which leaves at `velocity` is, in height, once `across` blocks further.
fn height_at(velocity: [f64; 3], across: f64) -> f64 {
    let [east, up, south] = velocity.map(|v| v / SHORT);
    let ticks = across / east.hypot(south);
    up * ticks - GRAVITY * ticks * ticks / 2.0
}

#[test]
fn a_leap_lands_half_a_block_short_of_its_spot() {
    for angle in ANGLES {
        for to in [[10.0, 0.0, 0.0], [0.0, 2.0, -9.0], [-6.0, -3.0, 6.0]] {
            let velocity = leap_velocity([0.0; 3], to, angle, 10.0).unwrap();
            let across = to[0].hypot(to[2]) - 0.5;
            let off = (height_at(velocity, across) - to[1]).abs();
            assert!(off < 1.0e-6, "{angle} {to:?} {off}");
            let [east, _, south] = velocity;
            assert!(east * to[0] + south * to[2] > 0.0);
        }
    }
}

#[test]
fn no_leap_is_faster_than_it_may_or_higher_than_its_angle() {
    let needed = |to| leap_velocity([0.0; 3], to, 55, 10.0).unwrap();
    let speed = |v: [f64; 3]| v.iter().map(|v| v * v).sum::<f64>().sqrt() / SHORT;
    let most = speed(needed([12.0, 0.0, 0.0])) as f32;
    assert!(leap_velocity([0.0; 3], [11.9, 0.0, 0.0], 55, most).is_some());
    assert!(leap_velocity([0.0; 3], [12.1, 0.0, 0.0], 55, most).is_none());
    // At 40 degrees nothing goes up faster than it goes forward.
    assert!(leap_velocity([0.0; 3], [5.0, 6.0, 0.0], 40, 10.0).is_none());
    assert!(leap_velocity([0.0; 3], [0.0, 0.0, 0.0], 40, 10.0).is_none());
}

#[test]
fn it_leaves_with_95_hundredths_of_the_speed_which_would_reach() {
    // Level ground: v squared is the way times gravity over the sine of twice the angle.
    let angle = 40.0_f64.to_radians();
    let exact = (9.5 * GRAVITY / (2.0 * angle).sin()).sqrt();
    let [east, up, south] = leap_velocity([0.0; 3], [10.0, 0.0, 0.0], 40, 2.0).unwrap();
    assert!((east - exact * angle.cos() * 0.95).abs() < 1.0e-6, "{east}");
    assert!((up - exact * angle.sin() * 0.95).abs() < 1.0e-6, "{up}");
    assert_eq!(south, 0.0);
}

#[derive(Default)]
struct Ground(std::collections::HashMap<[i32; 3], blazerod_data::BlockState>);

impl BlockView for Ground {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<blazerod_data::BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

#[test]
fn it_does_not_leap_into_what_hurts() {
    let covered = |over: Block| {
        let mut world = Ground::default();
        for x in -30..=30 {
            for z in -30..=30 {
                world.0.insert([x, -1, z], Block::STONE.default_state());
                world.0.insert([x, 0, z], over.default_state());
            }
        }
        let mut mob = Mob::new(&crate::mob::BREEZE, 1, 2, [0.5, 0.0, 0.5]);
        let target = Follower {
            id: 7,
            position: [10.5, 0.5, 0.5],
            eye_height: 1.62,
            yaw: 0.0,
            height: 1.8,
            width: 0.6,
            alive: true,
            attackable: true,
            visibility: 1.0,
            hands: [blazerod_data::Item::AIR; 2],
            crouching: false,
            gilded: false,
            uuid: 0,
        };
        mob.landing(&world, target)
    };
    // The cell over the one over the floor: where the ray met is a cell of air already.
    assert_eq!(covered(Block::AIR).map(|spot| spot[1]), Some(1));
    for block in [Block::FIRE, Block::WITHER_ROSE, Block::SWEET_BERRY_BUSH] {
        assert_eq!(covered(block), None, "{}", block.name());
    }
}
