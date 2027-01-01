//! Where a thing which advancements wait for happens (`CriteriaTriggers`). Each is called from
//! one place, and looks at nothing but the criteria which wait for it.

use super::{Game, LEVELS};
use crate::advancements::trigger::Trigger;

const OVERWORLD: usize = 0;
const NETHER: usize = 1;

impl Game {
    /// `SimpleCriterionTrigger.trigger`: each criterion of an advancement not done yet whose
    /// trigger `happened` says is met for the player `id`, of the level in the fields.
    pub(super) fn trigger(&mut self, id: i32, happened: impl Fn(&Trigger) -> bool) {
        let tree = self.advancement_tree.clone();
        for (at, node) in tree.iter().enumerate() {
            for (criterion, trigger) in &node.triggers {
                if !happened(trigger) {
                    continue;
                }
                let Some(playing) = self.players.get(&id) else {
                    return;
                };
                let mine = &playing.player.advancements;
                if !node.done(|one| mine.met(&node.id, one).is_some()) {
                    self.change_advancements(id, true, &[at], Some(criterion), false);
                }
            }
        }
    }

    /// `ServerPlayer.triggerDimensionChangeTriggers`, once `id` is in the level of the fields:
    /// they left that of rank `from` at `left`.
    pub(super) fn changed_dimension(&mut self, id: i32, from: usize, left: [f64; 3]) {
        let to = self.dimension;
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if from == OVERWORLD && to == NETHER {
            playing.player.entered_nether = Some(left);
        }
        let entered = playing.player.entered_nether;
        let here = playing.player.position;
        if to != NETHER {
            playing.player.entered_nether = None;
        }
        self.trigger(id, |trigger| {
            matches!(trigger, Trigger::ChangedDimension { from: asked, to: into }
                if asked.as_deref().is_none_or(|name| name == LEVELS[from])
                    && into.as_deref().is_none_or(|name| name == LEVELS[to]))
        });
        let (NETHER, OVERWORLD, Some(entered)) = (from, to, entered) else {
            return;
        };
        // `DistancePredicate`, whose differences are floats.
        let [x, z] = [0, 2].map(|axis| (entered[axis] - here[axis]) as f32);
        let square = f64::from(x * x + z * z);
        self.trigger(id, |trigger| {
            matches!(trigger, Trigger::NetherTravel { least, most }
                if (*least..=*most).contains(&square))
        });
    }
}

#[cfg(test)]
mod tests;
