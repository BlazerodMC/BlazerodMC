//! `Mob.checkDespawn`: a creature leaves the world far from the players, or in peaceful.

use blazerod_worldgen::random::RandomSource;

use super::Mob;
use crate::experience_orb::Follower;

/// Nearer than this to a player, a creature stays and its idle time starts anew
/// (`MobCategory.getNoDespawnDistance`).
const NEAR: f64 = 32.0;
/// The idle ticks after which a creature farther than [`NEAR`] may go, and the chance then.
const IDLE: u32 = 600;
const ONE_IN: i32 = 800;

impl Mob {
    /// Whether something keeps it, however far the players are (`PersistenceRequired`).
    /// Nothing rides and nothing is leashed yet, which would keep it too.
    pub(crate) fn persistent(&self) -> bool {
        self.persistent
    }

    /// Whether something keeps it for good, which also leaves it out of the spawn caps:
    /// `PersistenceRequired`, or `requiresCustomPersistence` of one who sits somewhere or
    /// carries a block.
    pub(crate) fn kept(&self) -> bool {
        self.persistent() || self.vehicle.is_some() || self.enderman.carried.is_some()
    }

    /// Before the tick of the creature: whether it is gone. `players` are those in the world
    /// who are not spectators; without one, it stays. The draw is the creature's own.
    pub(crate) fn check_despawn(&mut self, players: &[Follower]) -> bool {
        if self.peaceful && !self.species.peaceful {
            self.removed = true;
            return true;
        }
        let away = |player: &Follower| {
            let far = [0, 1, 2].map(|a| player.position[a] - self.position[a]);
            far.iter().map(|d| d * d).sum::<f64>()
        };
        let Some(nearest) = players.iter().map(away).min_by(f64::total_cmp) else {
            return false;
        };
        let beyond = |distance: f64| nearest > distance * distance;
        let persistent = self.kept();
        let goes = !persistent && self.species.despawns_far;
        if goes && beyond(self.species.category.despawn_distance()) {
            self.removed = true;
        }
        // Drawn for every creature idle that long, also for one which never goes.
        if !persistent
            && self.idle > IDLE
            && self.ai.random.next_int_bounded(ONE_IN) == 0
            && beyond(NEAR)
            && goes
        {
            self.removed = true;
        } else if nearest < NEAR * NEAR {
            self.idle = 0;
        }
        self.removed
    }
}

#[cfg(test)]
mod tests;
