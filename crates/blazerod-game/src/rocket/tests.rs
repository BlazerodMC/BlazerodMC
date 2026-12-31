use blazerod_data::Item;
use blazerod_nbt::{Compound, Tag};

use super::*;
use crate::inventory::{Slot, read_slot};

fn stack(text: &str) -> Stack {
    let units: Vec<u16> = text.encode_utf16().collect();
    let (entry, _) = blazerod_nbt::snbt::parse_argument(&units, 0).unwrap();
    match read_slot(&entry) {
        Slot::Stack(stack) => stack,
        other => panic!("{text}: {other:?}"),
    }
}

fn of(components: &str) -> (i32, usize) {
    fireworks(&stack(&format!(
        "{{id:'firework_rocket',count:1,components:{{{components}}}}}"
    )))
}

#[test]
fn the_flight_and_the_blasts_are_those_the_stack_says_and_bounded() {
    assert_eq!(fireworks(&Stack::plain(Item::FIREWORK_ROCKET, 1)), (1, 0));
    assert_eq!(fireworks(&Stack::plain(Item::STICK, 1)), (0, 0));
    assert_eq!(of("'!fireworks':{}"), (0, 0));
    assert_eq!(of("fireworks:{}"), (0, 0));
    assert_eq!(of("fireworks:{flight_duration:3b}"), (3, 0));
    assert_eq!(of("fireworks:{flight_duration:255}"), (255, 0));
    // The low byte of the number.
    assert_eq!(of("fireworks:{flight_duration:-56b}"), (200, 0));
    assert_eq!(of("fireworks:{flight_duration:-1}"), (255, 0));
    assert_eq!(of("fireworks:{flight_duration:256}"), (0, 0));
    for (written, read) in [(1, 1), (256, 256), (257, 256)] {
        let list = vec!["{shape:'star'}"; written].join(",");
        assert_eq!(of(&format!("fireworks:{{explosions:[{list}]}}")), (0, read));
    }
}

#[test]
fn a_rocket_is_read_back_as_it_was_saved() {
    let held = stack("{id:'firework_rocket',count:1,components:{fireworks:{flight_duration:2b}}}");
    let mut one = Rocket::bare(1, 7, [1.5, 2.0, -3.5], held);
    one.velocity = [0.5, -0.25, 0.125];
    (one.yaw, one.pitch) = (10.0, 20.0);
    (one.owner, one.left_owner, one.shot) = (Some(9), true, true);
    (one.life, one.lifetime, one.on_ground) = (4, 33, true);
    let saved = one.save();
    assert_eq!(
        saved.get("id"),
        Some(&Tag::String("minecraft:firework_rocket".into()))
    );
    let back = Rocket::load(2, &saved, 8).unwrap();
    assert_eq!(
        (back.id, back.uuid, back.position),
        (2, 7, [1.5, 2.0, -3.5])
    );
    assert_eq!(back.velocity, [0.5, -0.25, 0.125]);
    assert_eq!((back.yaw, back.pitch), (10.0, 20.0));
    assert_eq!(
        (back.owner, back.left_owner, back.shot),
        (Some(9), true, true)
    );
    assert_eq!((back.life, back.lifetime, back.on_ground), (4, 33, true));
    assert_eq!(fireworks(&back.stack), (2, 0));

    let mut bare = Compound::new();
    bare.insert("id", Tag::String("minecraft:firework_rocket".into()));
    bare.insert("Pos", Tag::List(vec![Tag::Double(0.0); 3]));
    let plain = Rocket::load(3, &bare, 8).unwrap();
    assert_eq!(
        (plain.uuid, plain.life, plain.lifetime, plain.shot),
        (8, 0, 0, false)
    );
    assert_eq!(plain.stack.kind.item, Item::FIREWORK_ROCKET);
    bare.insert("Pos", Tag::List(vec![Tag::Double(f64::NAN); 3]));
    assert!(Rocket::load(3, &bare, 8).is_none());
}
