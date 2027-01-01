use blazerod_data::EntityType;

use super::*;

#[test]
fn each_point_of_damage_counts_ten_and_more_than_forty_breaks() {
    let mut boat = Boat::new(1, 2, EntityType::OAK_BOAT, [0.0; 3]);
    assert!(!boat.knock(1.0));
    assert_eq!((boat.shake, boat.side, boat.damage), (10, -1, 10.0));
    assert!(!boat.knock(3.0));
    assert_eq!((boat.side, boat.damage), (1, 40.0));
    assert!(boat.knock(0.5));
}

#[test]
fn the_shake_and_the_knocks_die_down() {
    let mut boat = Boat::new(1, 2, EntityType::OAK_BOAT, [0.0; 3]);
    boat.knock(1.0);
    boat.dirty = false;
    boat.tick();
    assert_eq!((boat.shake, boat.damage, boat.dirty), (9, 9.0, true));
    for _ in 0..20 {
        boat.tick();
    }
    boat.dirty = false;
    boat.tick();
    assert_eq!((boat.shake, boat.damage, boat.dirty), (0, 0.0, false));
}

#[test]
fn boats_and_rafts_are_boats_some_with_a_chest() {
    for (name, chest) in [
        ("minecraft:oak_boat", false),
        ("minecraft:bamboo_raft", false),
        ("minecraft:oak_chest_boat", true),
        ("minecraft:bamboo_chest_raft", true),
    ] {
        assert_eq!((is_boat(name), has_chest(name)), (true, chest), "{name}");
    }
    assert!(!is_boat("minecraft:minecart"));
}

#[test]
fn a_boat_is_saved_with_its_wood_turn_and_what_is_unknown() {
    let mut boat = Boat::new(7, 9, EntityType::SPRUCE_BOAT, [1.5, 64.0, -2.5]);
    boat.yaw = 90.0;
    let mut data = boat.save();
    data.insert("CustomName", blazerod_nbt::Tag::String("Ark".into()));
    let read = Boat::load(8, &data, 1).unwrap();
    assert_eq!(
        (read.kind, read.yaw, read.uuid),
        (EntityType::SPRUCE_BOAT, 90.0, 9)
    );
    assert_eq!(read.position, [1.5, 64.0, -2.5]);
    assert!(read.save().get("CustomName").is_some());
    let mut other = data.clone();
    other.insert("id", blazerod_nbt::Tag::String("minecraft:minecart".into()));
    assert!(Boat::load(1, &other, 1).is_none());
}
