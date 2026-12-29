//! `Vec2Argument` against lines written by a Java program from vanilla's classes: the line, the
//! `x` and `z` and the yaw of its source, then the bits of the two floats placed and where the
//! argument ends, or the key and the cursor of its error. `BLAZEROD_VEC2_VECTORS` names
//! another file from the same program, for a larger draw.

use super::{Raw, Reader, Value};
use crate::command::ArgumentType;

fn check(line: &str) {
    let mut words = line.split('\t');
    let mut next = || words.next().expect("a whole line");
    let typed: Vec<u16> = next().encode_utf16().collect();
    let [x, z]: [f64; 2] = std::array::from_fn(|_| next().parse().expect("a number"));
    let yaw: f32 = next().parse().expect("a yaw");
    let expected = next();

    let mut reader = Reader {
        input: &typed,
        cursor: 0,
    };
    let found = match ArgumentType::Vec2.parse(&mut reader, true) {
        Ok(Raw::Value(Value::Vec2(pos))) => {
            let [a, b] = pos.place([x, z], yaw).map(|at| at.to_bits() as i32);
            format!("ok {a} {b} {}", reader.cursor)
        }
        Ok(other) => panic!("{other:?}"),
        Err(error) => format!("err {} {}", error.key(), error.cursor()),
    };
    assert_eq!(found, expected, "{line}");
}

#[test]
fn coordinates_are_read_and_placed_as_by_vanilla() {
    let other = std::env::var("BLAZEROD_VEC2_VECTORS").ok();
    let text = other.map_or_else(
        || include_str!("vec2.txt").to_owned(),
        |path| std::fs::read_to_string(path).expect("the vectors named"),
    );
    // Without the carriage returns a checkout may add.
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() >= 400);
    lines.into_iter().for_each(check);
}
