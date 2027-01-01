//! The criteria which the game counts by itself.

use super::{Criterion, Scoreboard};
use crate::player::{Player, index_of};

use crate::game::{Game, travel};

/// What `ServerPlayer.doTick` watches, in its order.
const WATCHED: [&str; 6] = ["health", "food", "air", "armor", "xp", "level"];

/// What was last counted of each of them; nothing for a player just arrived or born again.
pub(in crate::game) type Counted = [Option<u32>; WATCHED.len()];

/// Which of [`WATCHED`] has an objective.
pub(super) type Watched = [bool; WATCHED.len()];

impl Scoreboard {
    /// To be called when an objective comes or goes.
    pub(super) fn recount_watched(&mut self) {
        let mut watched = Watched::default();
        for objective in &self.objectives {
            if let Some(which) = self::watched(&objective.criterion) {
                watched[which] = true;
            }
        }
        self.watched = watched;
    }
}

fn watched(criterion: &Criterion) -> Option<usize> {
    WATCHED.iter().position(|&name| name == criterion.name())
}

/// The `which` of [`WATCHED`] that `player` has now: what tells a change, and the score.
fn current(player: &Player, which: usize) -> (u32, i32) {
    let value = match which {
        0 => {
            // Vanilla looks at the sum itself, not at its ceiling.
            let health = player.health + player.absorption;
            return (health.to_bits(), health.ceil() as i32);
        }
        1 => player.food,
        2 => player.air,
        3 => player.value(const { index_of("minecraft:armor") }).floor() as i32,
        4 => player.xp_total,
        _ => player.xp_level,
    };
    (value as u32, value)
}

impl Game {
    /// Writes what changed of the players into the objectives which count it. An objective
    /// added since stays without a score until the next change, as in vanilla. What no
    /// objective counts is not even looked at.
    pub(in crate::game) fn count_vitals(&mut self) {
        let wanted = self.scoreboard.watched;
        if wanted == Watched::default() {
            return;
        }
        let mut changes = Vec::new();
        for (&id, playing) in &mut self.players {
            for (which, counted) in playing.counted.iter_mut().enumerate() {
                if !wanted[which] {
                    continue;
                }
                let (seen, value) = current(&playing.player, which);
                if *counted != Some(seen) {
                    *counted = Some(seen);
                    changes.push((id, WATCHED[which], value));
                }
            }
        }
        for (id, criterion, value) in changes {
            self.count_criterion(id, criterion, |_| value);
        }
    }

    /// Before an objective of `criterion` is added: if none counts it yet, what was last
    /// seen of it is stale, and vanilla would have kept it up to date.
    pub(in crate::game) fn watch_criterion(&mut self, criterion: &Criterion) {
        let Some(which) = watched(criterion) else {
            return;
        };
        if self.scoreboard.watched[which] {
            return;
        }
        for (_, playing) in travel::everyone_mut(&mut self.players, &mut self.others) {
            // Vanilla has looked at every player who is there, whether or not anything
            // counted it.
            playing.counted[which] = Some(current(&playing.player, which).0);
        }
    }

    /// `forAllObjectives`: the score of the player `id` in each objective of `criterion`
    /// becomes `count` of what it was.
    fn count_criterion(&mut self, id: i32, criterion: &str, count: impl Fn(i32) -> i32) {
        let objectives = self.scoreboard.objectives().iter();
        let names: Vec<String> = objectives
            .filter(|objective| objective.criterion.name() == criterion)
            .map(|objective| objective.name.clone())
            .collect();
        if names.is_empty() {
            return;
        }
        let Some(holder) = self.players.get(&id).map(|playing| playing.name.clone()) else {
            return;
        };
        for name in names {
            let new = self.create_score(&holder, &name);
            let value = self.scoreboard.score(&holder, &name).unwrap_or(0);
            self.write_score(&holder, &name, count(value), new);
        }
    }

    /// One more death of the player `id`, and one more kill for who gets the credit.
    pub(in crate::game) fn count_death(&mut self, id: i32, killer: Option<i32>) {
        self.count_criterion(id, "deathCount", |deaths| deaths.wrapping_add(1));
        if let Some(killer) = killer.filter(|&killer| killer != id) {
            self.count_kill(killer, true);
        }
    }

    /// `ServerPlayer.awardKillScore`.
    pub(in crate::game) fn count_kill(&mut self, id: i32, of_a_player: bool) {
        self.count_criterion(id, "totalKillCount", |kills| kills.wrapping_add(1));
        if of_a_player {
            self.count_criterion(id, "playerKillCount", |kills| kills.wrapping_add(1));
        }
    }
}

#[cfg(test)]
mod tests;
