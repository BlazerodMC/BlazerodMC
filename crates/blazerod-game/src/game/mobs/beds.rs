//! What becomes of a bed whose sleeper gets up.

use blazerod_protocol::BlockPos;

use super::Mob;
use crate::game::Game;

impl Game {
    /// `stopSleeping`: the bed at `bed` is free again, and the creature `id` stands beside it.
    pub(super) fn raise_mob(&mut self, id: i32, [x, y, z]: [i32; 3]) {
        let Some(yaw) = self.mobs().get(id).map(|mob| mob.yaw) else {
            return;
        };
        let up = self.leave_bed(BlockPos { x, y, z }, yaw);
        if let Some((position, yaw)) = up
            && let Some(mob) = self.entities.store.get_mut::<Mob>(id)
        {
            (mob.position, mob.yaw, mob.head_yaw, mob.pitch) = (position, yaw, yaw, 0.0);
        }
    }
}
