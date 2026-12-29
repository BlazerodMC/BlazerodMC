use blazerod_data::Item;

use super::*;
use crate::inventory::Stack;

fn compound<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
    let mut compound = Compound::new();
    for (key, value) in entries {
        compound.insert(key, value);
    }
    compound
}

fn stone(count: i32) -> Stack {
    let stone = Item::from_name("minecraft:stone").unwrap();
    let mut raw = Compound::new();
    raw.insert("id", Tag::String("minecraft:stone".into()));
    Stack::new(stone, count, raw)
}

/// The keys, types and values that vanilla's `Entity.save` gave for a new `ItemEntity` of 5
/// stones with a target, run on its classes outside any server. Its yaw and UUID are random.
fn vanilla() -> Compound {
    compound([
        ("Age", Tag::Short(0)),
        ("Air", Tag::Short(300)),
        ("Fire", Tag::Short(0)),
        ("Health", Tag::Short(5)),
        ("Invulnerable", Tag::Byte(0)),
        (
            "Item",
            Tag::Compound(compound([
                ("count", Tag::Int(5)),
                ("id", Tag::String("minecraft:stone".into())),
            ])),
        ),
        ("Motion", Tag::List([0.0; 3].map(Tag::Double).to_vec())),
        ("OnGround", Tag::Byte(0)),
        ("Owner", Tag::IntArray(vec![0, 1, 0, 2])),
        ("PickupDelay", Tag::Short(0)),
        ("PortalCooldown", Tag::Int(0)),
        ("Pos", Tag::List([1.5, 2.0, -3.5].map(Tag::Double).to_vec())),
        (
            "Rotation",
            Tag::List(vec![Tag::Float(288.2053), Tag::Float(0.0)]),
        ),
        ("UUID", Tag::IntArray(vec![1, -2, 3, -4])),
        ("fall_distance", Tag::Double(0.0)),
        ("id", Tag::String("minecraft:item".into())),
    ])
}

#[test]
fn a_new_item_is_written_with_vanillas_keys() {
    let id = 0x0000_0001_ffff_fffe_0000_0003_ffff_fffc;
    let mut item = ItemEntity::new(1, id, [1.5, 2.0, -3.5], [0.0; 3], stone(5));
    item.yaw = 288.2053;
    item.target = Some(1 << 64 | 2);
    let (ours, theirs) = (item.save(), vanilla());
    assert_eq!(ours.len(), theirs.len());
    for (key, value) in theirs.iter() {
        assert_eq!(ours.get(&key.to_string_lossy()), Some(value), "{key:?}");
    }
}

#[test]
fn what_is_read_is_written_back_with_what_we_do_not_know() {
    let mut data = vanilla();
    data.insert("Age", Tag::Short(-32768));
    data.insert("PickupDelay", Tag::Short(32767));
    data.insert("Health", Tag::Short(3));
    data.insert("Thrower", Tag::IntArray(vec![5, 6, 7, 8]));
    data.insert("Glowing", Tag::Byte(1));
    data.insert("someone_elses", Tag::String("kept".into()));
    let item = ItemEntity::load(9, &data, 0).unwrap();
    assert_eq!((item.age, item.pickup_delay), (-32768, 32767));
    assert_eq!(item.position, [1.5, 2.0, -3.5]);
    assert_eq!(item.stack, stone(5));
    assert!(item.thrower.is_some() && item.target == Some(1 << 64 | 2));
    let written = item.save();
    assert_eq!(written.len(), data.len());
    for (key, value) in data.iter() {
        assert_eq!(written.get(&key.to_string_lossy()), Some(value), "{key:?}");
    }
}

#[test]
fn extreme_values_are_bounded_as_by_vanilla_and_the_rest_is_refused() {
    let read = |key: &str, tag| {
        let mut data = vanilla();
        data.insert(key, tag);
        ItemEntity::load(1, &data, 0)
    };
    let list = |v: [f64; 3]| Tag::List(v.map(Tag::Double).to_vec());
    let fast = read("Motion", list([11.0, -10.0, f64::INFINITY])).unwrap();
    assert_eq!(fast.velocity, [0.0, -10.0, 0.0]);
    let lost = read("Motion", list([1.0, f64::NAN, 1.0])).unwrap();
    assert_eq!(lost.velocity, [0.0; 3]);
    // What does not fit a `float` is not kept, and what is written back is read again.
    let turned = read("Rotation", Tag::List(vec![Tag::Double(1.0e300); 2])).unwrap();
    assert_eq!(turned.yaw, 0.0);
    assert!(ItemEntity::load(1, &turned.save(), 0).is_some());
    let far = read("Pos", list([1.0e300, -1.0e300, 0.0])).unwrap();
    assert_eq!(far.position, [3.000_051_2e7, -2.0e7, 0.0]);
    assert!(read("Pos", list([f64::NAN, 0.0, 0.0])).is_none());
    assert!(read("Pos", Tag::Int(1)).is_none());
    assert!(read("id", Tag::String("minecraft:pig".into())).is_none());
    assert!(read("Item", Tag::Int(1)).is_none());
    let unknown = compound([("id", Tag::String("mod:thing".into()))]);
    assert!(read("Item", Tag::Compound(unknown)).is_none());
}
