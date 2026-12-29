//! What a chorus flower grows and what holds chorus, on neighbourhoods of our own. The digests
//! pin every draw, write and answer, cells which are not loaded included.

use std::collections::HashMap;

use blazerod_worldgen::random::{LegacyRandom, PositionalFactory, Random};

use super::*;
use crate::block::cases;

const HEIGHTS: std::ops::RangeInclusive<i32> = -64..=319;

/// Air everywhere but the given cells; `None` is a cell which is not loaded.
struct Cells(HashMap<[i32; 3], Option<BlockState>>);

impl BlockView for Cells {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let air = Some(Block::AIR.default_state());
        self.0.get(&[x, y, z]).copied().unwrap_or(air)
    }
}

/// Keeps the bound and the answer of each draw.
struct Noted(LegacyRandom, Vec<(i32, i32)>);

impl RandomSource for Noted {
    fn next_int_bounded(&mut self, bound: i32) -> i32 {
        let drawn = self.0.next_int_bounded(bound);
        self.1.push((bound, drawn));
        drawn
    }
    fn set_seed(&mut self, seed: i64) {
        self.0.set_seed(seed);
    }
    fn next_int(&mut self) -> i32 {
        unreachable!("chorus only draws bounded numbers")
    }
    fn next_long(&mut self) -> i64 {
        unreachable!("chorus only draws bounded numbers")
    }
    fn next_bool(&mut self) -> bool {
        unreachable!("chorus only draws bounded numbers")
    }
    fn next_float(&mut self) -> f32 {
        unreachable!("chorus only draws bounded numbers")
    }
    fn next_double(&mut self) -> f64 {
        unreachable!("chorus only draws bounded numbers")
    }
    fn next_gaussian(&mut self) -> f64 {
        unreachable!("chorus only draws bounded numbers")
    }
    fn consume(&mut self, rounds: u32) {
        self.0.consume(rounds);
    }
    fn fork(&mut self) -> Random {
        self.0.fork()
    }
    fn fork_positional(&mut self) -> PositionalFactory {
        self.0.fork_positional()
    }
}

fn state(block: Block) -> BlockState {
    block.default_state()
}

/// A tower of plant of a random length under the flower, on a random floor, among cells mostly
/// empty.
fn neighbourhood(random: &mut LegacyRandom, y: i32) -> Cells {
    let mut draw = |bound| random.next_int_bounded(bound);
    let other = |drawn| match drawn {
        0 => Some(state(Block::END_STONE)),
        1 => Some(state(Block::CHORUS_PLANT)),
        2 => Some(state(Block::CHORUS_FLOWER)),
        3 => Some(state(Block::STONE)),
        4 => None,
        _ => Some(state(Block::AIR)),
    };
    let mut cells = HashMap::new();
    // Rarely, so that most ticks run to their end.
    let noise = [8, 12, 20, 60, 200][draw(5) as usize];
    for x in -2..=2 {
        for z in -2..=2 {
            for dy in -6..=2 {
                if draw(noise) == 0 {
                    cells.insert([x, y + dy, z], other(draw(6)));
                }
            }
        }
    }
    let tower = draw(8);
    for depth in 1..=tower {
        cells.insert([0, y - depth, 0], Some(state(Block::CHORUS_PLANT)));
    }
    let floor = [0, 0, 1, 3, 9][draw(5) as usize];
    cells.insert([0, y - tower - 1, 0], other(floor));
    Cells(cells)
}

#[test]
fn a_flower_grows_the_same_over_random_neighbourhoods() {
    let mut random = LegacyRandom::new(346);
    let mut lines = Vec::new();
    let mut kinds = HashMap::new();
    for case in 0..40_000 {
        let y = match case % 50 {
            0 => *HEIGHTS.end(),
            1 => *HEIGHTS.end() - 1,
            2 => *HEIGHTS.start(),
            _ => 64,
        };
        let cells = neighbourhood(&mut random, y);
        let age = random.next_int_bounded(6) as u8;
        let flower = with(state(Block::CHORUS_FLOWER), properties::AGE, age).expect("age");
        let world = World {
            view: &cells,
            heights: HEIGHTS,
        };
        let mut noted = Noted(LegacyRandom::new(random.next_long()), Vec::new());
        let mut writes = Vec::new();
        let result = grow(&world, [0, y, 0], flower, &mut noted, &mut writes);
        let written: Vec<_> = writes.iter().map(|w| (w.0, w.1.id(), w.2)).collect();
        *kinds
            .entry((result.is_ok(), noted.1.len().min(3), writes.len().min(3)))
            .or_insert(0) += 1;
        lines.push(format!(
            "y={y} age={age} draws={:?} writes={written:?} {result:?}",
            noted.1
        ));
    }
    // Every shape of outcome is met, the ticks cut short included.
    assert!(kinds.len() >= 15, "{kinds:?}");
    cases::check(
        "chorus_grow",
        &lines,
        4_000,
        &[
            0xe814d1a4f324aaab,
            0x3a3b60ab751c2539,
            0xd90864cebd5c33e2,
            0xf66a248853a27f8f,
            0x48ec739682e9a75f,
            0xdad6167307cea822,
            0x5ff353c472393b77,
            0xb692c28da476a0b4,
            0xea95cc0132ae2b9d,
            0x1952e1821ad3f73e,
        ],
    );
}

/// Every choice of `options` for each of `count` places.
fn every(options: usize, count: u32) -> impl Iterator<Item = Vec<usize>> {
    (0..options.pow(count)).map(move |mut n| {
        (0..count)
            .map(|_| {
                let choice = n % options;
                n /= options;
                choice
            })
            .collect()
    })
}

fn answer(result: Result<bool, Refusal>) -> char {
    match result {
        Ok(true) => 'y',
        Ok(false) => 'n',
        Err(_) => '?',
    }
}

#[test]
fn a_flower_holds_the_same_in_every_neighbourhood() {
    let options = [
        Some(state(Block::AIR)),
        Some(state(Block::CHORUS_PLANT)),
        Some(state(Block::CHORUS_FLOWER)),
        Some(state(Block::STONE)),
        Some(state(Block::END_STONE)),
        None,
    ];
    let at = [0, 64, 0];
    let mut lines = Vec::new();
    for choice in every(options.len(), 5) {
        let around = [
            Direction::Down,
            Direction::North,
            Direction::East,
            Direction::South,
            Direction::West,
        ];
        let cells = around.iter().zip(&choice);
        let cells = Cells(cells.map(|(d, &c)| (d.from(at), options[c])).collect());
        let world = World {
            view: &cells,
            heights: HEIGHTS,
        };
        lines.push(format!(
            "{choice:?} {}",
            answer(flower_survives(&world, at))
        ));
    }
    cases::check(
        "chorus_flower_survives",
        &lines,
        1_000,
        &[
            0x1d8e68a2ed5959d4,
            0x7e34f6e0fcc91f16,
            0x28110322b3380266,
            0x26914100d42c9ceb,
            0xfacf0ae07cd3eec0,
            0x2767e21e28f9df4b,
            0x19260c83130e02d3,
            0x21e3eb28d79cf373,
        ],
    );
}

#[test]
fn a_plant_holds_the_same_in_every_neighbourhood() {
    let air = Some(state(Block::AIR));
    let plant = Some(state(Block::CHORUS_PLANT));
    let soil = Some(state(Block::END_STONE));
    let stone = Some(state(Block::STONE));
    let below = [air, plant, soil, stone, None];
    let above = [air, stone, None];
    // A side and what is under it, which only matters under a plant: it is missing elsewhere,
    // so that reading it shows.
    let sides = [
        (air, None),
        (stone, None),
        (None, None),
        (plant, air),
        (plant, stone),
        (plant, plant),
        (plant, soil),
        (plant, None),
    ];
    let at = [0, 64, 0];
    let mut lines = Vec::new();
    for choice in every(sides.len(), 4) {
        for (b, &under) in below.iter().enumerate() {
            for (a, &over) in above.iter().enumerate() {
                let mut cells = HashMap::from([([0, 63, 0], under), ([0, 65, 0], over)]);
                for (side, &c) in HORIZONTAL.iter().zip(&choice) {
                    let beside = side.from(at);
                    cells.insert(beside, sides[c].0);
                    cells.insert(Direction::Down.from(beside), sides[c].1);
                }
                let cells = Cells(cells);
                let world = World {
                    view: &cells,
                    heights: HEIGHTS,
                };
                let held = answer(plant_survives(&world, at));
                lines.push(format!("{choice:?} below={b} above={a} {held}"));
            }
        }
    }
    cases::check(
        "chorus_plant_survives",
        &lines,
        4_096,
        &[
            0x5fc843bfc3b117b,
            0x67015579691a3ae1,
            0x76a17ba33df3ba3b,
            0x9376d77a3c1977f2,
            0xb18b7e4186184065,
            0x4c201f4dc9784aee,
            0xdf03d7d17316713a,
            0x1635ab427580a0b5,
            0x50e2f81508722d2,
            0xa49c7da12ba460b2,
            0xd9e472563c738bfe,
            0x51d5aeee3d397496,
            0x47e42536c2d551b0,
            0xc28dbfad00fde514,
            0x121fbda2dd58b71a,
        ],
    );
}
