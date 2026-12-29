//! Where a placed chest looks and which half it takes, in every neighbourhood of chests.

use blazerod_data::Item;

use super::*;
use crate::block::{Use, cases};

/// The four sides of the placed chest, in the order North, East, South, West; `None` is a cell
/// which is not loaded. Air everywhere else.
struct Sides([Option<BlockState>; 4]);

impl BlockView for Sides {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        let side = match [x, y, z] {
            [0, 64, -1] => 0,
            [1, 64, 0] => 1,
            [0, 64, 1] => 2,
            [-1, 64, 0] => 3,
            [0, 63 | 65, 0] => return None,
            _ => return Some(Block::AIR.default_state()),
        };
        self.0[side]
    }
}

/// The answer for each of the four looks, the six faces, sneaking or not.
fn answers(sides: &Sides) -> String {
    let base = Block::CHEST.default_state();
    let mut text = String::new();
    for yaw in [0.0, 90.0, 180.0, 270.0] {
        for face in Direction::ALL {
            for sneaking in [false, true] {
                let used = Use {
                    item: Item::from_name("minecraft:chest").expect("item"),
                    clicked: [0, 64, 0],
                    face,
                    cursor: [0.5; 3],
                    sneaking,
                    yaw,
                    pitch: 0.0,
                    heights: -64..=319,
                    entities: &[],
                };
                let context = Context::new(sides, &used).expect("air");
                text += &match chest(&context, base) {
                    Ok(state) => format!("{},", state.id()),
                    Err(refusal) => format!("{refusal:?},"),
                };
            }
        }
    }
    text
}

fn chest_state(block: Block, facing: Direction, kind: properties::Type) -> BlockState {
    let state = with(block.default_state(), properties::FACING, facing.facing());
    with(state.expect("chest"), properties::TYPE, kind).expect("chest")
}

#[test]
fn a_chest_is_placed_the_same_in_every_neighbourhood() {
    use Direction::{East, North, South, West};
    use properties::Type;
    let options = [
        Some(Block::AIR.default_state()),
        None,
        Some(chest_state(Block::CHEST, North, Type::Single)),
        Some(chest_state(Block::CHEST, East, Type::Single)),
        Some(chest_state(Block::CHEST, South, Type::Single)),
        Some(chest_state(Block::CHEST, West, Type::Single)),
        Some(chest_state(Block::CHEST, North, Type::Left)),
        Some(chest_state(Block::TRAPPED_CHEST, North, Type::Single)),
    ];
    let mut lines = Vec::new();
    for mut n in 0..options.len().pow(4) {
        let choice = [(); 4].map(|()| {
            let choice = n % options.len();
            n /= options.len();
            choice
        });
        let sides = Sides(choice.map(|c| options[c]));
        lines.push(format!("{choice:?} {}", answers(&sides)));
    }
    // Every state of both chests, on each side alone.
    let states = (0..=u16::MAX).map_while(BlockState::from_id);
    let chests = [Block::CHEST, Block::TRAPPED_CHEST];
    for state in states.filter(|state| chests.contains(&state.block())) {
        for side in 0..4 {
            let mut sides = [Some(Block::AIR.default_state()); 4];
            sides[side] = Some(state);
            let answers = answers(&Sides(sides));
            lines.push(format!("{} on side {side} {answers}", state.id()));
        }
    }
    cases::check(
        "chest_placement",
        &lines,
        512,
        &[
            0x33f664e74ddeb5c5,
            0x4d489133803c0ca5,
            0x2b1483b1e9436075,
            0x8c62dcdb4d1dd175,
            0x931021ef0429cd55,
            0x2aea44d46e71a925,
            0x34cdd601d23c4e95,
            0xb14feabf694283a5,
            0x4f78b77ef96f2751,
        ],
    );
}
