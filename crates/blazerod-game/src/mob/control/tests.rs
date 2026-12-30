use super::*;
use crate::mob::COW;

/// A turn asked at a pace of its own leaves no pace behind it.
#[test]
fn a_plain_look_turns_the_head_at_its_own_pace_again() {
    let mut mob = Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5]);
    let turned = |mob: &mut Mob| {
        mob.head_yaw = 90.0;
        mob.turn_head();
        (mob.head_yaw - 90.0).abs()
    };
    mob.control.look_at_by([8.0, 1.0, 0.5], 95.0);
    assert!((turned(&mut mob) - 95.0).abs() < 0.1);
    mob.control.look_at([8.0, 1.0, 0.5]);
    assert!((turned(&mut mob) - 10.0).abs() < 0.1);
}
