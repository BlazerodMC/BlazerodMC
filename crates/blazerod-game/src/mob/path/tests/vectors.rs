//! Whole ways against vanilla's own classes. A program outside the repository called
//! `PathFinder` with `WalkNodeEvaluator`, for a cow and, one time in three, a calf, over the
//! grounds which `ground` draws; `vectors.txt` holds the cells it gave, one line a ground.

use std::collections::HashMap;

use blazerod_data::{Block, BlockState, properties};

use super::super::*;
use super::World;

pub(in crate::mob) struct Draw(u64);

impl Draw {
    pub(in crate::mob) fn next(&mut self, bound: u64) -> i32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % bound) as i32
    }
}

pub(in crate::mob) fn put(
    blocks: &mut HashMap<[i32; 3], BlockState>,
    [x, y, z]: [i32; 3],
    what: i32,
) {
    let block = match what {
        0 => Block::AIR,
        1 => Block::STONE,
        2 | 23 => Block::STONE_SLAB,
        3 | 4 => Block::SNOW,
        5 => Block::POWDER_SNOW,
        6 => Block::OAK_FENCE,
        7 => Block::COBBLESTONE_WALL,
        8 | 9 => Block::OAK_FENCE_GATE,
        10 | 11 => Block::OAK_DOOR,
        12 => Block::WATER,
        13 => Block::LAVA,
        14 => Block::FIRE,
        15 => Block::CACTUS,
        16 => Block::OAK_LEAVES,
        17 => Block::MOSS_CARPET,
        18 => Block::OAK_TRAPDOOR,
        19 => Block::RAIL,
        20 => Block::MAGMA_BLOCK,
        21 => Block::HONEY_BLOCK,
        24 => Block::POINTED_DRIPSTONE,
        25 => Block::WITHER_ROSE,
        26 => Block::COCOA,
        27 | 28 => Block::CAMPFIRE,
        29 => Block::SWEET_BERRY_BUSH,
        30 => Block::OAK_TRAPDOOR,
        31 | 32 => Block::OAK_DOOR,
        _ => Block::SHORT_GRASS,
    };
    let mut state = block.default_state();
    state = match what {
        3 => state.set(properties::LAYERS, 2).unwrap(),
        4 => state.set(properties::LAYERS, 6).unwrap(),
        9 | 11 | 30 | 31 => state.set(properties::OPEN, true).unwrap(),
        28 => state.set(properties::LIT, false).unwrap(),
        23 => state.set(properties::TYPE, properties::Type::Top).unwrap(),
        _ => state,
    };
    blocks.insert([x, y, z], state);
    if what == 10 || what == 11 {
        let upper = state.set(properties::HALF, properties::Half::Upper);
        blocks.insert([x, y + 1, z], upper.unwrap());
    }
}

/// The ground of case `i`.
pub(in crate::mob) struct Ground {
    pub(in crate::mob) blocks: HashMap<[i32; 3], BlockState>,
    pub(in crate::mob) at: [f64; 3],
    pub(in crate::mob) on_ground: bool,
    pub(in crate::mob) target: [i32; 3],
    /// Where the draws are, to draw more on the same ground.
    pub(in crate::mob) draw: Draw,
}

pub(in crate::mob) fn ground(i: u64) -> Ground {
    let mut draw = Draw(i);
    let mut blocks = HashMap::new();
    for x in -12..=12 {
        for z in -12..=12 {
            put(&mut blocks, [x, -1, z], 1);
        }
    }
    let sparse = i % 10 == 9;
    let features = if sparse {
        draw.next(8)
    } else {
        10 + draw.next(50)
    };
    for _ in 0..features {
        let what = draw.next(33);
        let y = if draw.next(8) == 0 {
            1
        } else if draw.next(5) == 0 {
            -1
        } else {
            0
        };
        let [x, z] = [draw.next(17) - 8, draw.next(17) - 8];
        let length = if draw.next(3) == 0 {
            2 + draw.next(7)
        } else {
            1
        };
        let along_x = draw.next(2) == 0;
        let high = draw.next(3) == 0;
        for n in 0..length {
            let [px, pz] = if along_x { [x + n, z] } else { [x, z + n] };
            put(&mut blocks, [px, y, pz], what);
            if high {
                put(&mut blocks, [px, y + 1, pz], what);
            }
        }
    }
    let kind = draw.next(10);
    let mut px = f64::from(draw.next(5) - 2) + 0.5;
    let mut py = 0.0;
    let mut pz = f64::from(draw.next(5) - 2) + 0.5;
    let [ux, uz] = [px.floor() as i32, pz.floor() as i32];
    put(&mut blocks, [ux, 0, uz], 0);
    put(&mut blocks, [ux, 1, uz], 0);
    let mut on_ground = true;
    match kind {
        0 => {
            put(&mut blocks, [ux, -1, uz], 12);
            put(&mut blocks, [ux, 0, uz], 12);
            (py, on_ground) = (-0.4, false);
        }
        1 => (py, on_ground) = (2.3, false),
        2 | 3 => {
            put(&mut blocks, [ux + 1, -1, uz], 0);
            put(&mut blocks, [ux + 1, -2, uz], 0);
            px = f64::from(ux) + 1.0 + f64::from(draw.next(4) + 1) / 16.0;
            pz += f64::from(draw.next(9) - 4) / 16.0;
        }
        _ => {
            px += f64::from(draw.next(9) - 4) / 16.0;
            pz += f64::from(draw.next(9) - 4) / 16.0;
        }
    }
    let far = if sparse { 8 } else { draw.next(10) };
    let target = if far < 4 {
        let x = draw.next(7) - 3;
        [x, 0, draw.next(7) - 3]
    } else if far < 8 {
        let x = draw.next(25) - 12;
        [x, 0, draw.next(25) - 12]
    } else if far == 8 {
        let x = if draw.next(2) == 0 { -30 } else { 30 };
        [x, 0, draw.next(25) - 12]
    } else {
        let x = draw.next(9) - 4;
        let y = 3 + draw.next(8);
        [x, y, draw.next(9) - 4]
    };
    let at = [px, py, pz];
    Ground {
        blocks,
        at,
        on_ground,
        target,
        draw,
    }
}

/// Where the walker is, and the way it then finds.
fn way(i: u64) -> String {
    let Ground {
        blocks,
        at,
        on_ground,
        target,
        ..
    } = ground(i);
    let [width, height]: [f32; 2] = if i % 3 == 2 { [0.45, 0.7] } else { [0.9, 1.4] };
    let size = [f64::from(width / 2.0), f64::from(height)];
    let world = World(blocks);
    let cell = at.map(|v| v.floor() as i32);
    let afloat = world
        .block_state(cell[0], cell[1], cell[2])
        .is_some_and(|state| state.fluid().name().ends_with("water"));
    let first = start(&world, -64, size, at, on_ground, afloat);
    let mut collider = Collider::default();
    let (way, _) = find(
        &world,
        &mut collider,
        -64,
        size,
        first,
        target,
        super::gait(16.0),
    );
    let cells: Vec<String> = way.iter().map(|[x, y, z]| format!("{x},{y},{z}")).collect();
    cells.join(" ")
}

#[test]
fn the_ways_are_those_vanilla_finds() {
    let expected: Vec<&str> = include_str!("vectors.txt").lines().collect();
    assert_eq!(expected.len(), 600);
    let differ: Vec<String> = (0..)
        .zip(expected)
        .filter_map(|(i, expected)| {
            let ours = way(i);
            (ours != expected).then(|| format!("{i}: {ours} / vanilla {expected}"))
        })
        .collect();
    assert!(differ.is_empty(), "{}\n{}", differ.len(), differ.join("\n"));
}
