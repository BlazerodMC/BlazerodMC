//! The movement, against vanilla's own class over tracks of ours (`vectors.txt`, made by
//! calling `OldMinecartBehavior` on a world which holds only those blocks).

use std::collections::HashMap;

use blazerod_data::{Block, BlockState};

use super::Minecart;
use crate::collision::{BlockView, Collider};

/// Stone up to -61, and what the case lays.
#[derive(Default)]
struct Track(HashMap<[i32; 3], BlockState>);

impl BlockView for Track {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let floor = if y <= -61 { Block::STONE } else { Block::AIR };
        Some(*self.0.get(&[x, y, z]).unwrap_or(&floor.default_state()))
    }
}

/// A block as `name` or `name[key=value,...]`.
fn state(written: &str) -> BlockState {
    let (name, properties) = written.split_once('[').unwrap_or((written, ""));
    let state = Block::from_name(name).expect(name).default_state();
    let pairs = properties.trim_end_matches(']').split(',');
    pairs
        .filter_map(|pair| pair.split_once('='))
        .fold(state, |state, (key, value)| {
            state.with_property(key, value).expect(written)
        })
}

fn number<T: std::str::FromStr>(word: &str) -> T {
    word.parse().ok().expect("number")
}

#[test]
fn a_cart_goes_where_vanillas_goes() {
    let mut track = Track::default();
    let mut collider = Collider::default();
    let mut cart = Minecart::new(1, 1, [0.0; 3]);
    let (mut case, mut tick) = ("", 0);
    let mut cases = 0;
    for line in include_str!("vectors.txt").lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "case" => {
                (case, tick) = (words[1], 0);
                cases += 1;
                track.0.clear();
            }
            "block" => {
                let at = [1, 2, 3].map(|i| number(words[i]));
                track.0.insert(at, state(words[4]));
            }
            "cart" => {
                let at = [1, 2, 3].map(|i| number(words[i]));
                cart = Minecart::new(1, 1, at);
                cart.velocity = [number(words[4]), 0.0, number(words[5])];
                if number(words[6]) {
                    cart.riders.push(2);
                }
            }
            _ => {
                tick += 1;
                cart.tick(&track, &mut collider, -64);
                let expected = [1, 2, 3, 4, 5, 6].map(|i| number::<f64>(words[i]));
                let [x, y, z] = cart.position;
                let [vx, vy, vz] = cart.velocity;
                let got = [x, y, z, vx, vy, vz];
                let close = got
                    .iter()
                    .zip(expected)
                    .all(|(a, b)| (a - b).abs() < 1.0e-9);
                let yaw = (cart.yaw - number::<f32>(words[7])).abs() < 1.0e-3;
                assert!(
                    close && yaw,
                    "{case} tick {tick}: {got:?} {} | {line}",
                    cart.yaw
                );
            }
        }
    }
    assert_eq!(cases, 28);
}
