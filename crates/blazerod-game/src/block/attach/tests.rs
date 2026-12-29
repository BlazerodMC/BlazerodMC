//! The hinge of a placed door, in every neighbourhood and over the clicked point.

use super::*;
use crate::block::{Use, cases};

/// The cells beside the door and above them; `None` is a cell which is not loaded.
struct Beside([([i32; 3], Option<BlockState>); 4]);

impl BlockView for Beside {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let cell = self.0.iter().find(|(pos, _)| *pos == [x, y, z]);
        cell.map_or(Some(Block::AIR.default_state()), |&(_, state)| state)
    }
}

#[test]
fn a_door_is_hinged_the_same_in_every_neighbourhood() {
    let door = Block::OAK_DOOR.default_state();
    let upper = door.set(properties::HALF, properties::Half::Upper);
    let states = [
        Some(Block::AIR.default_state()),
        Some(Block::STONE.default_state()),
        Some(door),
        upper,
        None,
    ];
    // The points on each axis of the clicked face: both sides of the middle, the middle, and
    // what only a forged packet sends.
    let points = [
        -0.5,
        0.0,
        0.25,
        0.499_999_97,
        0.5,
        0.500_000_06,
        0.75,
        1.0,
        f32::NAN,
    ];
    let at = [0, 64, 0];
    let mut lines = Vec::new();
    for yaw in [0.0, 90.0, 180.0, 270.0] {
        for mut n in 0..states.len().pow(4) {
            let choice = [(); 4].map(|()| {
                let choice = n % states.len();
                n /= states.len();
                choice
            });
            let right = super::super::context::horizontal(yaw).clockwise();
            let [left, right] = [right.opposite(), right].map(|side| side.from(at));
            let [over_left, over_right] = [left, right].map(|pos| Direction::Up.from(pos));
            let cells = [left, over_left, right, over_right];
            let world = Beside(std::array::from_fn(|i| (cells[i], states[choice[i]])));
            let mut answers = String::new();
            for x in points {
                for z in points {
                    let used = Use {
                        item: blazerod_data::Item::from_name("minecraft:oak_door").expect("item"),
                        clicked: at,
                        face: Direction::Up,
                        cursor: [x, 0.0, z],
                        sneaking: false,
                        yaw,
                        pitch: 0.0,
                        heights: -64..=319,
                        entities: &[],
                    };
                    let context = Context::new(&world, &used).expect("air");
                    answers.push(match hinge(&context) {
                        Ok(properties::Hinge::Left) => 'l',
                        Ok(properties::Hinge::Right) => 'r',
                        Err(_) => '?',
                    });
                }
            }
            lines.push(format!("yaw={yaw} {choice:?} {answers}"));
        }
    }
    cases::check(
        "door_hinge",
        &lines,
        625,
        &[
            0xf0b65beb9299ed14,
            0x1cf0a66d2d4cc77,
            0xf27aca5f6944d73b,
            0xf02aaf98d461982d,
        ],
    );
}
