//! `rays.txt` comes from `BlockGetter.clip` of vanilla 26.4.1 with `ClipContext.Block.OUTLINE` and
//! no entity, called by a program outside the repository. `S` starts a scene, `B x y z state` is a
//! block of it, and `R from to sources hit` a line, with the hit block and the `Direction` of its
//! face, or `-`. `BLAZEROD_RAYS` names another file.

use blazerod_data::BlockState;

use super::*;
use crate::loaded_chunks::LoadedChunks;

#[test]
fn lines_meet_what_vanillas_meet() {
    let other = std::env::var("BLAZEROD_RAYS").ok();
    let text = match &other {
        Some(path) => std::fs::read_to_string(path).expect("rays"),
        None => include_str!("rays.txt").to_owned(),
    };
    let mut chunks = LoadedChunks::default();
    let mut lines = 0;
    for line in text.lines() {
        let words: Vec<_> = line.split(' ').collect();
        let number = |i: usize| words[i].parse::<f64>().expect("number");
        match words[0] {
            "S" => chunks = crate::fluid::tests::chunks_to(2),
            "B" => {
                let state = BlockState::from_id(number(4) as u16).expect("state");
                let [x, y, z] = [1, 2, 3].map(|i| number(i) as i32);
                crate::fluid::tests::put(&mut chunks, [x, y, z], state);
            }
            _ => {
                let from = [1, 2, 3].map(number);
                let to = [4, 5, 6].map(number);
                let hit = clip(&chunks, from, to, words[7] == "1");
                let ours = hit.map_or_else(
                    || "-".to_owned(),
                    |Hit {
                         pos: [x, y, z],
                         face,
                         ..
                     }| format!("{x} {y} {z} {}", face as u8),
                );
                assert_eq!(ours, words[8..].join(" "), "{line}");
                lines += 1;
            }
        }
    }
    assert!(lines > 1000);
}

/// A square border of 12 and nothing else.
struct Border;

impl BlockView for Border {
    fn block_state(&self, _x: i32, _y: i32, _z: i32) -> Option<BlockState> {
        None
    }

    fn border(&self) -> Option<[f64; 4]> {
        Some([-6.0, -6.0, 6.0, 6.0])
    }
}

/// The face is that of the way the line went, not of what is left of it within.
#[test]
fn the_face_of_the_border_is_taken_before_the_line_is_brought_within() {
    let stop = clip_including_border(&Border, [5.9, 64.0, 0.5], [6.5, 63.9, 0.5]).unwrap();
    assert_eq!(stop.face, Direction::East);
    assert_eq!(stop.cell, [5, 63, 0]);
}
