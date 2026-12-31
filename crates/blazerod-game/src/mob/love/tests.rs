use super::*;
use crate::mob::COW;

fn cow(age: i32) -> Mob {
    let mut mob = Mob::new(&COW, 1, 2, [0.5, 0.0, 0.5]);
    mob.set_age(age);
    mob
}

#[test]
fn a_grown_one_which_has_rested_falls_in_love_once() {
    let mut mob = cow(0);
    assert_eq!(mob.feed(7), Some(Fed::InLove));
    assert_eq!((mob.love, mob.love_cause), (600, Some(7)));
    assert_eq!(mob.feed(8), None);
    assert_eq!(mob.love_cause, Some(7));
    assert_eq!(cow(1).feed(7), None);
}

#[test]
fn food_takes_a_tenth_of_what_is_left_off_a_young_one_in_whole_seconds() {
    for (age, after) in [(-24_000, -21_600), (-399, -379), (-200, -180), (-199, -199)] {
        let mut mob = cow(age);
        assert_eq!(mob.feed(7), Some(Fed::Grew), "{age}");
        assert_eq!((mob.age, mob.forced_age), (after, after - age), "{age}");
        assert_eq!(mob.love, 0);
    }
    let mut locked = cow(-200);
    locked.age_locked = true;
    assert_eq!(locked.feed(7), None);
}

#[test]
fn love_runs_out_and_is_only_for_the_grown_and_rested() {
    let mut mob = cow(0);
    mob.feed(7);
    mob.pass_love();
    assert_eq!(mob.love, 599);
    for _ in 0..700 {
        mob.pass_love();
    }
    assert_eq!(mob.love, 0);
    for age in [1, -1] {
        let mut mob = cow(0);
        mob.feed(7);
        mob.set_age(age);
        mob.pass_love();
        assert_eq!(mob.love, 0, "{age}");
    }
}

#[test]
fn a_hit_which_does_something_ends_love() {
    let mut mob = cow(0);
    mob.feed(7);
<<<<<<< HEAD
    assert!(mob.hurt(1.0, false, false, 1.0).is_some());
    assert_eq!(mob.love, 0);
    // One refused within the cooldown does not.
    mob.love = 5;
    assert!(mob.hurt(1.0, false, false, 1.0).is_none());
=======
    assert!(mob.hurt(1.0, false, false, 0.0).is_some());
    assert_eq!(mob.love, 0);
    // One refused within the cooldown does not.
    mob.love = 5;
    assert!(mob.hurt(1.0, false, false, 0.0).is_none());
>>>>>>> origin/main
    assert_eq!(mob.love, 5);
}

/// `forcedAgeTimer`: forty ticks, one particle every four.
#[test]
fn a_fed_young_one_shows_ten_times_that_it_grows() {
    let mut mob = cow(-24_000);
    mob.feed(7);
    let shown: Vec<usize> = (0..100)
        .filter(|_| {
            mob.pass_love();
            mob.shows_growth
        })
        .collect();
    assert_eq!(shown, (0..40).step_by(4).collect::<Vec<_>>());
}

#[test]
fn a_particle_is_drawn_within_the_box_and_half_a_block_up() {
    let mut mob = cow(-24_000);
    let [width, height, _] = COW.size[1].map(f64::from);
    let mut most = [0.0_f64; 3];
    for _ in 0..200 {
        let [x, y, z] = mob.somewhere();
        let off = [(x - 0.5).abs(), y - 0.5, (z - 0.5).abs()];
        for (most, off) in most.iter_mut().zip(off) {
            assert!(off >= 0.0);
            *most = most.max(off);
        }
    }
    for (most, limit) in most.iter().zip([width, height, width]) {
        assert!(*most <= limit && *most > 0.8 * limit, "{most} {limit}");
    }
}

#[test]
fn love_and_the_forced_age_are_saved() {
    let mut mob = cow(0);
    mob.feed(0x1234_5678_9abc_def0_1122_3344_5566_7788);
    let read = Mob::load(1, &mob.save(), 3).unwrap();
    assert_eq!((read.love, read.love_cause), (mob.love, mob.love_cause));
    let mut young = cow(-24_000);
    young.feed(7);
    let read = Mob::load(1, &young.save(), 3).unwrap();
    assert_eq!(
        (read.age, read.forced_age, read.love_cause),
        (-21_600, 2400, None)
    );
    young.age_locked = true;
    assert!(Mob::load(1, &young.save(), 3).unwrap().age_locked);
}

/// Food given while it still shows does not start the forty ticks again.
#[test]
fn a_second_feeding_does_not_show_for_longer() {
    let mut mob = cow(-24_000);
    mob.feed(7);
    let mut shown = 0;
    for tick in 0..100 {
        if tick == 20 {
            mob.feed(7);
        }
        mob.pass_love();
        shown += usize::from(mob.shows_growth);
    }
    assert_eq!(shown, 10);
}
