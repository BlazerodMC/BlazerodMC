//! The criteria which the game counts by itself.

use crate::player::index_of;

use crate::game::Game;

/// What `ServerPlayer.doTick` watches, in its order.
const WATCHED: [&str; 6] = ["health", "food", "air", "armor", "xp", "level"];

/// What was last counted of each of them; nothing for a player just arrived or born again.
pub(in crate::game) type Counted = [Option<u32>; WATCHED.len()];

impl Game {
    /// Writes what changed of the players into the objectives which count it. An objective
    /// added since stays without a score until the next change, as in vanilla.
    pub(in crate::game) fn count_vitals(&mut self) {
        let mut changes = Vec::new();
        for (&id, playing) in &mut self.players {
            let player = &playing.player;
            // Vanilla looks at the sum itself, not at its ceiling.
            let health = player.health + player.absorption;
            let armor = player.value(const { index_of("minecraft:armor") }).floor() as i32;
            let same = |value: i32| (value as u32, value);
            let now = [
                (health.to_bits(), health.ceil() as i32),
                same(player.food),
                same(player.air),
                same(armor),
                same(player.xp_total),
                same(player.xp_level),
            ];
            let seen = playing.counted.iter_mut().zip(now).zip(WATCHED);
            for ((counted, (seen, value)), criterion) in seen {
                if *counted != Some(seen) {
                    *counted = Some(seen);
                    changes.push((id, criterion, value));
                }
            }
        }
        for (id, criterion, value) in changes {
            self.count_criterion(id, criterion, |_| value);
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
