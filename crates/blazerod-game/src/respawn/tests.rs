use crate::game::border::WorldBorder;
use std::collections::HashMap;

use blazerod_data::{BlockState, properties};

use super::stand_up;
use crate::block::Direction;
use crate::collision::BlockView;

struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let air = blazerod_data::Block::AIR.default_state();
        Some(self.0.get(&[x, y, z]).copied().unwrap_or(air))
    }
}

/// `vectors.txt`: what vanilla's `findStandUpPosition` answers among random blocks around a bed
/// whose head is at 0, 64, 0: its facing, the yaw of the player, the position, the blocks.
/// `BLAZEROD_STAND_UP` names another file.
#[test]
fn a_player_stands_up_where_vanilla_puts_them() {
    let other = std::env::var("BLAZEROD_STAND_UP").ok();
    let text = match &other {
        Some(path) => std::fs::read_to_string(path).expect("vectors"),
        None => include_str!("vectors.txt").to_owned(),
    };
    let mut cases = 0;
    for line in text.lines() {
        let mut words = line.split(' ');
        let mut word = || words.next().expect("word");
        let facing = match word() {
            "north" => properties::Facing::North,
            "south" => properties::Facing::South,
            "west" => properties::Facing::West,
            _ => properties::Facing::East,
        };
        let yaw: f32 = word().parse().expect("yaw");
        let expected = word();
        let expected = (expected != "-").then(|| {
            let mut parts = expected.split(',').map(|c| c.parse::<f64>().expect("axis"));
            std::array::from_fn(|_| parts.next().expect("axis"))
        });
        let blocks = words.map(|block| {
            let mut parts = block.split(',').map(|c| c.parse::<i32>().expect("number"));
            let mut next = || parts.next().expect("number");
            let at = [next(), next(), next()];
            let state = BlockState::from_id(next() as u16).expect("state");
            (at, state)
        });
        let world = World(blocks.collect());
        let found: Option<[f64; 3]> = stand_up(
            &world,
            [0, 64, 0],
            Direction::of(facing),
            yaw,
            &WorldBorder::default(),
        );
        assert_eq!(found, expected, "{}", &line[..line.len().min(80)]);
        cases += 1;
    }
    assert!(cases > 100, "{cases}");
}

/// `dismount.txt`: what vanilla's `findSafeDismountLocation` answers for every block state as the
/// floor, the feet cell and the head cell (stone under the last two), with and without the check of
/// dangerous blocks. Runs of states alike: first id, count, the six heights.
#[test]
fn every_state_is_stood_on_or_in_as_vanilla_says() {
    let mut states = 0_u16;
    for line in include_str!("dismount.txt").lines() {
        let mut words = line.split(' ');
        let mut number = || words.next().expect("word").parse::<u16>().expect("number");
        let (first, count) = (number(), number());
        let expected: Vec<Option<f64>> = words.map(|w| w.parse().ok()).collect();
        for id in first..first + count {
            let state = BlockState::from_id(id).expect("state");
            let stone = blazerod_data::Block::STONE.default_state();
            let found: Vec<Option<f64>> = [(63, None), (64, Some(stone)), (65, Some(stone))]
                .iter()
                .flat_map(|&(y, under)| {
                    let under = under.map(|stone| ([0, 63, 0], stone));
                    let world = World(under.into_iter().chain([([0, y, 0], state)]).collect());
                    [true, false].map(|check| {
                        let at = super::safe_at(&world, [0, 64, 0], check, &WorldBorder::default());
                        at.map(|at| at[1] - 64.0)
                    })
                })
                .collect();
            assert_eq!(found, expected, "{}", state.block().name());
            states += 1;
        }
    }
    // Every state there is: the next id is none.
    assert!(BlockState::from_id(states).is_none(), "{states}");
}
