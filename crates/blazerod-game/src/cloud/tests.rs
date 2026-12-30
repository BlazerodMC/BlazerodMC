use blazerod_nbt::{Compound, Tag};

use super::*;

fn cloud() -> Cloud {
    Cloud::new(1, 2, [0.5, 64.0, 0.5])
}

#[test]
fn it_waits_then_looks_every_fifth_tick_and_ends() {
    let mut one = cloud();
    (one.wait, one.duration) = (7, 9);
    let mut looked = Vec::new();
    for age in 1..=15 {
        one.tick();
        assert_eq!(one.waiting, age < 7, "{age}");
        if std::mem::take(&mut one.looks) {
            looked.push(age);
        }
        assert!(!one.removed, "{age}");
    }
    assert_eq!(looked, [10, 15]);
    one.tick();
    assert!(one.removed);
}

#[test]
fn it_shrinks_once_it_has_waited_and_goes_when_too_narrow() {
    let mut one = cloud();
    (one.wait, one.radius_per_tick) = (3, -1.0);
    one.tick();
    one.tick();
    assert_eq!(one.radius, 3.0);
    one.tick();
    assert_eq!((one.radius, one.bounds().max[0]), (2.0, 2.5));
    one.tick();
    one.tick();
    assert!(one.removed);
    let mut one = cloud();
    (one.wait, one.radius_per_tick, one.radius) = (0, -1.5, 2.0);
    one.tick();
    assert!(!one.removed && one.radius == 0.5);
}

#[test]
fn a_cloud_which_never_ends_stays() {
    let mut one = cloud();
    one.age = i32::MAX - 1;
    for _ in 0..3 {
        one.tick();
    }
    assert!(!one.removed);
}

#[test]
fn it_is_saved_and_read_back_with_what_we_do_not_know() {
    let mut one = cloud();
    (one.age, one.duration, one.wait, one.reapplication) = (4, 600, 10, 7);
    (one.duration_on_use, one.radius_on_use) = (-3, -0.5);
    (one.radius_per_tick, one.radius, one.scale) = (-0.005, 2.0, 0.25);
    one.owner = Some(9);
    one.contents = Some(Tag::String("minecraft:swiftness".into()));
    let mut saved = one.save();
    saved.insert("custom_particle", Tag::String("kept".into()));
    let read = Cloud::load(5, &saved, 1).unwrap();
    assert_eq!(read.save(), saved);
    assert_eq!((read.id, read.uuid, read.radius), (5, 2, 2.0));
    assert_eq!(
        (read.owner, read.reapplication, read.scale),
        (Some(9), 7, 0.25)
    );
    assert_eq!((read.age, read.duration, read.wait), (4, 600, 10));
    assert_eq!((read.duration_on_use, read.radius_on_use), (-3, -0.5));
    assert_eq!(
        (read.radius_per_tick, read.contents),
        (-0.005, one.contents)
    );
}

#[test]
fn wild_numbers_are_tamed_and_a_bare_one_is_as_new() {
    let mut data = Compound::new();
    data.insert("id", Tag::String("minecraft:area_effect_cloud".into()));
    assert!(Cloud::load(1, &data, 1).is_none());
    data.insert("Pos", Tag::List(vec![Tag::Double(0.0); 3]));
    let new = Cloud::load(1, &data, 7).unwrap();
    assert_eq!((new.radius, new.duration, new.wait), (3.0, -1, 20));
    assert_eq!((new.reapplication, new.scale, new.uuid), (20, 1.0, 7));
    for (given, radius) in [(f32::NAN, 3.0), (33.0, 32.0), (32.0, 32.0), (-1.0, 0.0)] {
        data.insert("Radius", Tag::Float(given));
        data.insert("RadiusPerTick", Tag::Float(f32::INFINITY));
        data.insert("RadiusOnUse", Tag::Float(f32::NAN));
        let read = Cloud::load(1, &data, 1).unwrap();
        assert_eq!(read.radius, radius, "{given}");
        assert_eq!((read.radius_per_tick, read.radius_on_use), (0.0, 0.0));
    }
    data.insert("id", Tag::String("minecraft:snowball".into()));
    assert!(Cloud::load(1, &data, 1).is_none());
}
