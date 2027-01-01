use std::collections::HashMap;

use blazerod_data::BlockState;

use super::*;
use crate::mob::SILVERFISH;

struct World(HashMap<[i32; 3], BlockState>);

impl BlockView for World {
    fn block_state(&self, x: i32, y: i32, z: i32) -> Option<BlockState> {
        self.0.get(&[x, y, z]).copied()
    }
}

#[test]
fn one_which_has_a_target_does_not_hide() {
    let mut stone = HashMap::new();
    for side in SIDES {
        stone.insert(side, Block::STONE.default_state());
    }
    let world = World(stone);
    let seen = Seen {
        world: &world,
        players: &[],
        others: &[],
        kin: &[],
        fluids: (0.0, 0.0),
        min_y: -64,
    };
    let hides = |target| {
        let mut mob = Mob::new(&SILVERFISH, 1, 2, [0.5, 0.0, 0.5]);
        mob.griefs = true;
        mob.hunt.target = target;
        (0..200).any(|_| mob.may_hide(&seen) && mob.silverfish.hides.is_some())
    };
    assert!(hides(None));
    assert!(!hides(Some(7)));
}
