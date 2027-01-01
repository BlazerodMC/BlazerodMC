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
