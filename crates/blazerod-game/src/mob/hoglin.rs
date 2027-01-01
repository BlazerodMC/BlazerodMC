//! What a hoglin minds besides its fights (`HoglinAi`): what repels it, warped fungus and the
//! like, near which it goes after nobody and walks away.

use blazerod_data::EntityType;

use super::goals::{Seen, squared};
use super::{Mob, tagged};
use crate::body::{cell, state_at};
use crate::collision::{BlockView, Collider};

/// The ticks between two looks for what repels (`HOGLIN_SPECIFIC_SENSOR`).
const SCAN: u32 = 20;
/// How far across and up that is looked for.
const ACROSS: i32 = 8;
const UP: i32 = 4;
/// `REPELLENT_PACIFY_TIME`.
const PACIFIED: u32 = 200;

impl Mob {
    /// The nearest cell which holds a repellent, across [`ACROSS`] and up or down [`UP`].
    fn repellent<V: BlockView>(&self, seen: &Seen<V>) -> Option<[i32; 3]> {
        let [x, y, z] = cell(self.position);
        let mut nearest: Option<(i32, [i32; 3])> = None;
        for dx in -ACROSS..=ACROSS {
            for dz in -ACROSS..=ACROSS {
                for dy in -UP..=UP {
                    let at = [x + dx, y + dy, z + dz];
                    let far = dx * dx + dy * dy + dz * dz;
                    if nearest.is_some_and(|(best, _)| best <= far) {
                        continue;
                    }
                    let block = state_at(seen.world, at).block();
                    if tagged(block, "minecraft:hoglin_repellents") {
                        nearest = Some((far, at));
                    }
                }
            }
        }
        nearest.map(|(_, at)| at)
    }

    /// `BecomePassiveIfMemoryPresent` and `SetWalkTargetAwayFrom` of `NEAREST_REPELLENT`.
    pub(super) fn tick_hoglin<V: BlockView>(&mut self, seen: &Seen<V>, collider: &mut Collider) {
        if self.species.kind != EntityType::HOGLIN {
            return;
        }
        self.pacified = self.pacified.saturating_sub(1);
        if !self.ticks.wrapping_add(self.id as u32).is_multiple_of(SCAN) {
            return;
        }
        let Some(from) = self.repellent(seen) else {
            return;
        };
        self.pacified = PACIFIED;
        self.forget();
        let from = from.map(|c| f64::from(c) + 0.5);
        if squared(self.position, from) < 64.0 {
            let [x, _, z] = [0, 1, 2].map(|a| self.position[a] - from[a]);
            let length = x.hypot(z).max(1.0e-5);
            let [px, py, pz] = self.position;
            let away = [px + x / length * 8.0, py, pz + z / length * 8.0];
            self.walk_to(seen, collider, away, 1.0);
        }
    }
}
