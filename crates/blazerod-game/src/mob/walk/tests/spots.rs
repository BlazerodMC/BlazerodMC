//! The choice of a spot against vanilla's own classes. A program outside the repository called
//! `LandRandomPos` and `DefaultRandomPos` with a cow and its `getWalkTargetValue`, over the
//! grounds of the path vectors with grass and waterlogged leaves added, by day and in the dark;
//! `spots.txt` holds the four cells each gave, one line a ground.

use std::collections::HashMap;

use blazerod_data::{Block, BlockState, properties};
use blazerod_worldgen::random::LegacyRandom;

use super::*;
use crate::mob::path::tests::vectors::{Ground, ground};

struct Lit {
    blocks: HashMap<[i32; 3], BlockState>,
    round: i32,
}

impl Lit {
    fn sky(&self, x: i32, y: i32, z: i32) -> u8 {
        (x * 7 + z * 3 + y * 5 + self.round).rem_euclid(16) as u8
    }
}

impl BlockView for Lit {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.blocks.get(&[x, y, z]).copied()
    }

    fn block_light(&self, x: i32, y: i32, z: i32) -> u8 {
        (x * 5 + z * 11 + y + self.round).rem_euclid(13) as u8
    }

    fn brightness(&self, x: i32, y: i32, z: i32) -> u8 {
        self.sky(x, y, z).max(self.block_light(x, y, z))
    }
}

fn spots(i: u64) -> String {
    let Ground {
        mut blocks,
        at,
        mut draw,
        ..
    } = ground(i);
    for _ in 0..40 {
        let [x, z] = [draw.next(25) - 12, draw.next(25) - 12];
        if draw.next(3) == 0 {
            let leaf = Block::BIG_DRIPLEAF.default_state();
            let leaf = leaf.set(properties::WATERLOGGED, true).unwrap();
            blocks.insert([x, 0, z], leaf);
        } else {
            blocks.insert([x, -1, z], Block::GRASS_BLOCK.default_state());
        }
    }
    let world = Lit {
        blocks,
        round: i as i32,
    };
    let seen = Seen {
        world: &world,
        players: &[],
        others: &[],
        kin: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    };
    let mut mob = Mob::new(&COW, 1, 2, at);
    mob.darken = [0, 4, 11][(i % 3) as usize];
    let searches = [
        ([10, 7], true),
        ([10, 7], false),
        ([15, 7], true),
        ([5, 4], false),
    ];
    let found = searches.map(|(far, land)| {
        mob.ai.random = LegacyRandom::new(i as i64);
        mob.random_spot(&seen, far, land).map_or_else(
            || "-".to_string(),
            |spot| {
                let [x, y, z] = cell(spot);
                format!("{x},{y},{z}")
            },
        )
    });
    found.join(" ")
}

#[test]
fn the_spots_are_those_vanilla_picks() {
    let expected: Vec<&str> = include_str!("spots.txt").lines().collect();
    assert_eq!(expected.len(), 600);
    let differ: Vec<String> = (0..)
        .zip(expected)
        .filter_map(|(i, expected)| {
            let ours = spots(i);
            (ours != expected).then(|| format!("{i}: {ours} / vanilla {expected}"))
        })
        .collect();
    assert!(differ.is_empty(), "{}\n{}", differ.len(), differ.join("\n"));
}
