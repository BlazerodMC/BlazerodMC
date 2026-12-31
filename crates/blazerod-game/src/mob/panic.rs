//! What a creature does when it was hit by something which frightens it: `PanicGoal`.

use super::Mob;
use super::goals::Seen;
use crate::block::is_water_at;
use crate::body::{cell, state_at};
use crate::collision::BlockView;

/// `getLastDamageSource`: how long a hit is remembered.
const REMEMBERED: u8 = 40;
/// How far water is looked for by a creature on fire, sideways and up or down.
const ACROSS: i32 = 5;
const UP: i32 = 1;

impl Mob {
    /// A hit took: the latest one says whether to run.
    pub(crate) fn remember_hit(&mut self, frightening: bool) {
        // A villager panics at any hurt (`VillagerPanicTrigger`), not only at those of
        // `panic_causes`: so does one in a wall, who leaves it.
        let frightening = frightening || self.villager();
        // The tick of the hit counts as none.
        self.fear = if frightening { REMEMBERED + 1 } else { 0 };
    }

    #[cfg(test)]
    pub(crate) fn frightened(&self) -> bool {
        self.fear > 0
    }

    /// Where to run to: water near for a creature on fire, else a spot around.
    pub(super) fn escape<V: BlockView>(&mut self, seen: &Seen<V>) -> Option<[f64; 3]> {
        if self.fear == 0 {
            return None;
        }
        if self.fire > 0
            && let Some(water) = self.nearest_water(seen.world)
        {
            return Some(water.map(f64::from));
        }
        self.random_spot(seen, [5, 4], false)
    }

    /// `lookForWater`: the first water by the distance in blocks walked along the axes. None
    /// from inside a block which has a shape.
    fn nearest_water(&self, world: &impl BlockView) -> Option<[i32; 3]> {
        let from = cell(self.position);
        if !state_at(world, from).collision_shape().is_empty() {
            return None;
        }
        (0..=2 * ACROSS + UP)
            .flat_map(|far| {
                let across = far.min(ACROSS);
                (-across..=across).flat_map(move |x| {
                    let up = (far - x.abs()).min(UP);
                    (-up..=up).flat_map(move |y| {
                        let z = far - x.abs() - y.abs();
                        let other = (z != 0).then_some(-z);
                        [Some(z), other]
                            .into_iter()
                            .flatten()
                            .filter(|z| z.abs() <= ACROSS)
                            .map(move |z| [from[0] + x, from[1] + y, from[2] + z])
                    })
                })
            })
            .find(|&at| is_water_at(state_at(world, at)))
    }
}

#[cfg(test)]
mod tests;
