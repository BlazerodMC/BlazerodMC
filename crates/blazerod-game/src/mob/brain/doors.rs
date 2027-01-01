//! The doors on a walker's way (`InteractWithDoor`).

use blazerod_data::properties;

use super::super::goals::{Seen, squared};
use super::super::path::opened_by_mobs;
use super::Mob;
use crate::body::state_at;
use crate::collision::BlockView;

/// Past this a door is left as it is, and how near another holds it.
const DOOR_KEPT: f64 = 3.0;
const DOOR_HELD: f64 = 2.0;

impl Mob {
    /// The doors on the step it takes are opened, and those behind it shut, unless another
    /// villager is coming through.
    pub(super) fn mind_doors<V: BlockView>(&mut self, seen: &Seen<V>) {
        let Some(step) = self.walk.going() else {
            return;
        };
        let shut = |at: [i32; 3]| {
            let state = state_at(seen.world, at);
            opened_by_mobs(state).then(|| state.get(properties::OPEN) != Some(true))
        };
        // The door it leaves is remembered in any case, the one ahead only if it opens it.
        for (ahead, at) in step.into_iter().enumerate() {
            let Some(closed) = shut(at) else {
                continue;
            };
            if closed && !self.brain.doors.contains(&(at, true)) {
                self.brain.doors.push((at, true));
            }
            if (ahead == 0 || closed) && !self.brain.opened.contains(&at) {
                self.brain.opened.push(at);
            }
        }
        self.shut_doors_but(seen, &step);
    }

    /// `closeDoorsThatIHaveOpenedOrPassedThrough`: the doors it remembers, those of the step
    /// it is taking aside, are shut and forgotten.
    pub(super) fn shut_doors_but<V: BlockView>(&mut self, seen: &Seen<V>, step: &[[i32; 3]]) {
        let closed = |at: [i32; 3]| {
            let state = state_at(seen.world, at);
            opened_by_mobs(state).then(|| state.get(properties::OPEN) != Some(true))
        };
        let (from, wanted) = (self.position, &mut self.brain.doors);
        self.brain.opened.retain(|&door| {
            if step.contains(&door) {
                return true;
            }
            let [x, y, z] = door.map(|c| f64::from(c) + 0.5);
            let near = squared(from, [x, y, z]) <= DOOR_KEPT * DOOR_KEPT;
            let another = seen.kin.iter().any(|one| {
                squared(one.position, [x, y, z]) <= DOOR_HELD * DOOR_HELD
                    && one.going.is_some_and(|going| going.contains(&door))
            });
            if near && !another && closed(door) == Some(false) {
                wanted.push((door, false));
            }
            false
        });
    }
}

#[cfg(test)]
impl Mob {
    /// Gives it a way, at its second cell.
    pub(crate) fn walk_along(&mut self, way: &[[i32; 3]]) {
        self.walk.way = way.to_vec();
        self.walk.next = 1;
    }

    /// Asks the game `times` times to open the door at `at`.
    pub(crate) fn ask_for(&mut self, at: [i32; 3], times: usize) {
        self.brain.doors = vec![(at, true); times];
    }

    /// Sends it walking to `at`, as a behaviour would, and keeps it from choosing another way.
    pub(crate) fn send_to(&mut self, at: [f64; 3]) {
        if !self.brain.walk_target.is_set() {
            self.walk_at(super::Aim::Spot(at), 0.5, 0);
        }
        let idle = super::villager::KIND
            .behaviours
            .iter()
            .position(|one| matches!(one, (_, super::Activity::Idle, super::Behaviour::RunOne(_))));
        if let Some(slot) = idle {
            self.brain.running[slot] = Some(u32::MAX);
        }
    }
}
