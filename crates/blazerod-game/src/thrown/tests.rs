use blazerod_nbt::Tag;

use super::*;
use crate::loaded_chunks::LoadedChunks;

fn snowball(velocity: [f64; 3]) -> Thrown {
    let stack = Stack::plain(Item::SNOWBALL, 1);
    let mut one = Thrown::new(5, 7, EntityType::SNOWBALL, [0.5, 100.0, 0.5], stack);
    one.launch(velocity);
    one
}

/// Gravity, then the drag, then the move.
#[test]
fn it_falls_and_slows_as_it_flies() {
    let world = LoadedChunks::default();
    let mut one = snowball([1.0, 0.0, 0.0]);
    one.tick(&world, -64, &[]);
    let inertia = f64::from(0.99_f32);
    assert_eq!(one.velocity, [inertia, -0.03 * inertia, 0.0]);
    assert_eq!(one.position, [0.5 + inertia, 100.0 - 0.03 * inertia, 0.5]);
    assert_eq!((one.struck, one.removed), (None, false));
}

#[test]
fn it_goes_once_far_below_the_world() {
    let world = LoadedChunks::default();
    let mut one = snowball([0.0, -1.0, 0.0]);
    one.tick(&world, 164, &[]);
    assert!(one.removed);
}

#[test]
fn what_is_saved_is_read_back() {
    let mut one = snowball([0.1, 0.2, -0.3]);
    (one.owner, one.left_owner, one.ticks) = (Some(9), true, 4);
    let read = Thrown::load(3, &one.save(), 1).unwrap();
    assert_eq!((read.kind, read.uuid), (EntityType::SNOWBALL, 7));
    assert_eq!(read.stack.kind.item, Item::SNOWBALL);
    assert_eq!(read.position, one.position);
    assert_eq!(read.velocity, one.velocity);
    assert_eq!(
        (read.owner, read.left_owner, read.ticks),
        (Some(9), true, 1)
    );
}

fn target(id: i32, uuid: u128, x: f64, z: f64) -> Target {
    Target {
        id,
        uuid,
        position: [x, 99.0, z],
        bounds: Bounds {
            min: [x - 0.25, 99.0, z - 0.25],
            max: [x + 0.25, 101.0, z + 0.25],
        },
        hittable: true,
        player: false,
        spared: false,
    }
}

fn struck(one: &mut Thrown, targets: &[Target]) -> Option<Struck> {
    one.tick(&LoadedChunks::default(), -64, targets);
    one.struck
}

#[test]
fn the_first_on_the_way_is_met_and_those_who_cannot_be_hurt_are_not() {
    let near = target(1, 1, 1.5, 0.5);
    let far = target(2, 2, 2.5, 0.5);
    let mut one = snowball([3.0, 0.0, 0.0]);
    assert_eq!(struck(&mut one, &[far, near]), Some(Struck::Entity(1)));
    assert!(one.position[0] < 1.5, "{:?}", one.position);
    let mut through = near;
    through.hittable = false;
    let mut one = snowball([3.0, 0.0, 0.0]);
    assert_eq!(struck(&mut one, &[far, through]), Some(Struck::Entity(2)));
}

/// The box widens with age, up to 0.3.
#[test]
fn a_near_miss_counts_once_it_has_flown_a_while() {
    // The box of the target ends 0.2 beside the way.
    let beside = [target(1, 1, 1.5, 0.95)];
    let mut young = snowball([2.0, 0.0, 0.0]);
    assert_eq!(struck(&mut young, &beside), None);
    let mut old = snowball([2.0, 0.0, 0.0]);
    old.ticks = 100;
    assert_eq!(struck(&mut old, &beside), Some(Struck::Entity(1)));
}

#[test]
fn its_shooter_is_met_only_once_it_has_left_them() {
    let shooter = [target(1, 9, 1.0, 0.5)];
    let mut one = snowball([2.0, 0.0, 0.0]);
    one.owner = Some(9);
    assert_eq!(struck(&mut one, &shooter), None);
    let mut back = snowball([2.0, 0.0, 0.0]);
    (back.owner, back.left_owner) = (Some(9), true);
    assert_eq!(struck(&mut back, &shooter), Some(Struck::Entity(1)));
}

/// Numbers out of a file.
#[test]
fn what_is_no_place_is_refused_and_a_wild_speed_is_dropped() {
    let mut data = snowball([0.0; 3]).save();
    let list = |a: [f64; 3]| Tag::List(a.map(Tag::Double).to_vec());
    data.insert("Pos", list([f64::NAN, 0.0, 0.0]));
    assert!(Thrown::load(1, &data, 1).is_none());
    data.insert("Pos", list([1.0e300, 0.0, 0.0]));
    data.insert("Motion", list([1.0e300, f64::NAN, 0.0]));
    let read = Thrown::load(1, &data, 1).unwrap();
    assert!(read.position[0] < 1.0e8, "{:?}", read.position);
    assert!(read.velocity.iter().all(|v| v.abs() <= 10.0));
}

/// Water drags harder than air.
#[test]
fn water_slows_it_more() {
    let mut one = snowball([1.0, 0.0, 0.0]);
    one.in_water = true;
    let water = f64::from(0.8_f32);
    assert_eq!(one.next_movement(), [water, -0.03 * water, 0.0]);
}

#[test]
fn it_turns_the_way_it_flies() {
    let world = LoadedChunks::default();
    let mut one = snowball([0.0, 0.0, 1.0]);
    let level = one.pitch;
    for _ in 0..20 {
        one.tick(&world, -64, &[]);
    }
    assert!(one.pitch < level, "{} {level}", one.pitch);
}

#[test]
fn it_is_clear_of_its_shooter_once_past_them() {
    let shooter = target(1, 9, 0.5, 0.5);
    let mut one = snowball([2.0, 0.0, 0.0]);
    one.owner = Some(9);
    assert_eq!(struck(&mut one, &[shooter]), None);
    for _ in 0..2 {
        assert_eq!(struck(&mut one, &[shooter]), None);
    }
    assert!(one.left_owner);
}

#[test]
fn its_look_is_saved() {
    let mut one = snowball([0.0; 3]);
    one.stack = Stack::plain(Item::BLUE_EGG, 1);
    let read = Thrown::load(3, &one.save(), 1).unwrap();
    assert_eq!(read.stack.kind.item, Item::BLUE_EGG);
}
