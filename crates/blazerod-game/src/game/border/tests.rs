use blazerod_nbt::{Compound, Tag};

use super::WorldBorder;

/// Lines written by a Java program from vanilla's `WorldBorder`: the file (centre x and z, size,
/// target, ticks of the transition, damage per block, safe zone), `max-world-size`, the ticks
/// run, a position, then the size, ticks left, target, four edges, the damage of a player there
/// and whether the block there is within.
const VECTORS: &str = include_str!("vectors.txt");

fn file(fields: [f64; 7]) -> Compound {
    let [x, z, size, target, time, per_block, safe] = fields;
    let mut data = Compound::new();
    data.insert("center_x", Tag::Double(x));
    data.insert("center_z", Tag::Double(z));
    data.insert("size", Tag::Double(size));
    data.insert("lerp_target", Tag::Double(target));
    #[allow(clippy::cast_possible_truncation)]
    data.insert("lerp_time", Tag::Long(time as i64));
    data.insert("damage_per_block", Tag::Double(per_block));
    data.insert("safe_zone", Tag::Double(safe));
    data.insert("warning_blocks", Tag::Int(5));
    data.insert("warning_time", Tag::Int(300));
    data
}

fn read(data: Compound) -> Option<WorldBorder> {
    WorldBorder::read(&Tag::Compound(data), 29_999_984)
}

#[allow(clippy::float_cmp, clippy::cast_possible_truncation)]
fn check(line: &str) {
    let mut words = line.split_whitespace();
    let mut next = || words.next().expect("a whole line");
    let mut number = || next().parse::<f64>().expect("a number");
    let fields = std::array::from_fn(|_| number());
    let (max, ticks, x, z) = (number(), number(), number(), number());
    let expected: [f64; 7] = std::array::from_fn(|_| number());
    let damage = number();
    let within: bool = next().parse().expect("true or false");

    let mut border = WorldBorder::read(&Tag::Compound(file(fields)), max as i32).expect("read");
    for _ in 0..ticks as i32 {
        border.tick();
    }
    let (left, target) = border.transition();
    #[allow(clippy::cast_precision_loss)]
    let [west, north, east, south] = border.edges();
    let found = [border.size, left as f64, target, west, north, east, south];
    assert_eq!(found, expected, "{line}");
    let half = f64::from(0.6_f32 / 2.0);
    let found = border.damage([x, z], half).map_or(0.0, f64::from);
    #[allow(clippy::cast_precision_loss)]
    let damage = f64::from(damage as f32);
    assert_eq!(found, damage, "{line}");
    let block = [x, z].map(|at| at.floor() as i32);
    assert_eq!(border.holds_block(block[0], block[1]), within, "{line}");
}

#[test]
fn the_border_grows_hurts_and_holds_as_vanillas_does() {
    assert_eq!(VECTORS.lines().count(), 30);
    VECTORS.lines().for_each(check);
}

/// A new border is written as vanilla writes one.
#[test]
fn a_new_border_is_the_default_one() {
    let Tag::Compound(written) = WorldBorder::default().write() else {
        panic!("a compound");
    };
    let size = f64::from(5.999_997e7_f32);
    let default = file([0.0, 0.0, size, size, 0.0, 0.2, 5.0]);
    assert_eq!(written, default);
}

#[test]
fn what_is_read_is_written_back() {
    let mut data = file([10.5, -3.0, 100.0, 50.0, 40.0, 1.5, 2.0]);
    data.insert("warning_blocks", Tag::Int(9));
    data.insert("warning_time", Tag::Int(-1));
    data.insert("of_somebody_else", Tag::Int(7));
    let border = read(data.clone()).expect("read");
    assert_eq!(border.write(), Tag::Compound(data.clone()));

    let packet = border.packet();
    assert_eq!((packet.center_x, packet.center_z), (10.5, -3.0));
    assert_eq!((packet.old_size, packet.new_size), (100.0, 50.0));
    assert_eq!(packet.lerp_time.0, 40);
    assert_eq!(packet.warning_blocks.0, 9);
    assert_eq!(packet.warning_time.0, -1);
    assert_eq!(packet.absolute_max_size.0, 29_999_984);

    // Any numeric tag does.
    data.insert("size", Tag::Int(100));
    data.insert("lerp_time", Tag::Int(40));
    // A long is cut to its low bits, as `Number.intValue` does.
    data.insert("warning_blocks", Tag::Long((1 << 32) + 7));
    data.insert("warning_time", Tag::Long(i64::MAX));
    let border = read(data).expect("read");
    assert_eq!(border.packet().old_size, 100.0);
    assert_eq!(border.packet().warning_blocks.0, 7);
    assert_eq!(border.packet().warning_time.0, -1);
}

#[test]
fn what_vanilla_would_not_read_is_not() {
    let whole = file([0.0, 0.0, 100.0, 100.0, 0.0, 0.2, 5.0]);
    assert!(read(whole.clone()).is_some());
    for missing in 0..whole.iter().count() {
        let mut data = Compound::new();
        for (at, (name, value)) in whole.iter().enumerate() {
            if at != missing {
                data.insert(name.clone(), value.clone());
            }
        }
        assert!(read(data).is_none(), "field {missing}");
    }
    for center in [3.0e7, -3.0e7, f64::NAN] {
        let mut data = whole.clone();
        data.insert("center_x", Tag::Double(center));
        assert!(read(data).is_none(), "{center}");
    }
    assert!(WorldBorder::read(&Tag::Int(1), 100).is_none());
}

/// Nothing a file can say stops the server.
#[test]
fn extreme_numbers_are_taken() {
    let extremes = [f64::NAN, f64::INFINITY, -f64::INFINITY, f64::MAX, -1.0];
    for value in extremes {
        let data = file([0.0, 0.0, value, value / 2.0, 3.0, value, value]);
        let mut border = read(data).expect("read");
        for _ in 0..5 {
            border.tick();
            border.damage([0.0, 0.0], 0.3);
            border.damage([1.0e9, value], 0.3);
        }
        border.write();
    }
    let long = file([0.0, 0.0, 1.0, 2.0, f64::MAX, 0.2, 5.0]);
    let mut border = read(long).expect("read");
    border.tick();
    assert_eq!(border.transition().0, i64::MAX - 1);
}

/// A box which ends on an upper edge is within, and one which is within hurts nobody, however
/// far under zero the safe zone is.
#[test]
fn a_box_within_the_border_is_never_hurt() {
    let data = file([0.0, 0.0, 100.0, 100.0, 0.0, 1.0, -3.0]);
    let border = read(data).expect("read");
    let half = f64::from(0.6_f32 / 2.0);
    for x in [49.0, 50.0 - half] {
        assert_eq!(border.damage([x, 0.0], half), None, "{x}");
    }
    assert_eq!(border.damage([50.001 - half, 0.0], half), Some(2.0));
}
