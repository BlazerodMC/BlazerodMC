//! The ender dragon in the world: the heights of its nodes, and its parts, which are what
//! players and projectiles hit.

use blazerod_world::heightmap::HeightmapType;

use super::Game;
use crate::mob::Mob;
use crate::mob::dragon::{FLOOR, HOLDING_PATTERN, NODES, PARTS, node_place};

#[cfg(test)]
mod tests;

impl Game {
    /// `findClosestNode`, the first time: the nodes of a dragon which circles and has none.
    pub(super) fn chart_dragons(&mut self) {
        let lost: Vec<i32> = self
            .mobs()
            .iter()
            .filter(|mob| {
                mob.is_dragon() && mob.dragon.phase == HOLDING_PATTERN && mob.dragon.nodes.is_none()
            })
            .map(|mob| mob.id)
            .collect();
        for id in lost {
            let nodes: [[i32; 3]; NODES] = std::array::from_fn(|at| {
                let ([x, z], over) = node_place(at);
                // `MOTION_BLOCKING_NO_LEAVES`; a column which is not there leaves the floor.
                let ground = self.height_at(HeightmapType::MotionBlockingNoLeaves, x, z);
                [
                    x,
                    ground.map_or(FLOOR, |ground| FLOOR.max(ground + over)),
                    z,
                ]
            });
            if let Some(mob) = self.entities.store.get_mut::<Mob>(id) {
                mob.dragon.nodes = Some(Box::new(nodes));
            }
        }
    }

    /// The dragon of which `id` is a part, and which part: it is among the ids before.
    pub(super) fn dragon_part(&self, id: i32) -> Option<(i32, usize)> {
        (0..PARTS.len()).find_map(|part| {
            let dragon = id.checked_sub(1 + part as i32)?;
            let mob = self.entities.store.get::<Mob>(dragon)?;
            mob.is_dragon().then_some((dragon, part))
        })
    }
}
