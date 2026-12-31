//! The scores (`Scoreboard`): by holder name, then by objective. A holder stays when its
//! last objective is removed, as in vanilla.

use blazerod_nbt::Compound;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{ResetScore, SetScore};
use blazerod_protocol::{McString, VarInt};

use super::{Score, Scoreboard};
use crate::game::{Game, Out, encoded};
use blazerod_world::save::hyphenated;

pub(super) fn score_packet(holder: &str, objective: &str, value: i32) -> Option<Out> {
    encoded(&Clientbound::SetScore(SetScore {
        owner: McString(holder.into()),
        objective: McString(objective.into()),
        score: VarInt(value),
        // No display name and no number format: none is set yet.
        has_display: false,
        has_format: false,
    }))
    .ok()
}

/// `reset_score` of one objective of `holder`, or of all.
fn reset_packet(holder: &str, objective: Option<&str>) -> Option<Out> {
    encoded(&Clientbound::ResetScore(ResetScore {
        owner: McString(holder.into()),
        objective: objective.map(|name| McString(name.into())),
    }))
    .ok()
}

impl Scoreboard {
    /// The score of `holder`, made locked at 0 if absent, and whether it was.
    fn entry(&mut self, holder: &str, objective: &str) -> (&mut Score, bool) {
        let scores = self.scores.entry(holder.to_owned()).or_default();
        let new = !scores.contains_key(objective);
        let score = scores.entry(objective.to_owned()).or_insert(Score {
            value: 0,
            locked: true,
            saved: Compound::new(),
        });
        (score, new)
    }
}

impl Game {
    /// `ScoreAccess.set`: viewers hear of a new score and of a changed one.
    pub(in crate::game) fn set_score(&mut self, holder: &str, objective: &str, value: i32) {
        let new = self.create_score(holder, objective);
        self.write_score(holder, objective, value, new);
    }

    /// `getOrCreatePlayerScore`: whether the score was made now. Nobody is told of it until
    /// it is written.
    pub(in crate::game) fn create_score(&mut self, holder: &str, objective: &str) -> bool {
        let (_, new) = self.scoreboard.entry(holder, objective);
        self.scoreboard.changed |= new;
        new
    }

    /// Writes a score; `new` if it has not been told yet.
    pub(in crate::game) fn write_score(
        &mut self,
        holder: &str,
        objective: &str,
        value: i32,
        new: bool,
    ) {
        let (score, _) = self.scoreboard.entry(holder, objective);
        let changed = new || score.value != value;
        score.value = value;
        self.scoreboard.changed |= changed;
        if changed && self.scoreboard.is_shown(objective) {
            let packet = score_packet(holder, objective, value);
            self.broadcast_scoreboard(packet.as_slice());
        }
    }

    /// `players enable` for one holder: whether the score was locked. A score which did not
    /// exist is told as 0.
    pub(in crate::game) fn enable_score(&mut self, holder: &str, objective: &str) -> bool {
        let (score, new) = self.scoreboard.entry(holder, objective);
        let value = score.value;
        let was_locked = std::mem::replace(&mut score.locked, false);
        self.scoreboard.changed |= new || was_locked;
        if new && self.scoreboard.is_shown(objective) {
            let packet = score_packet(holder, objective, value);
            self.broadcast_scoreboard(packet.as_slice());
        }
        was_locked
    }

    /// `resetAllPlayerScores`: told as long as something is shown.
    pub(in crate::game) fn reset_scores(&mut self, holder: &str) {
        let known = self.scoreboard.scores.remove(holder).is_some();
        self.scoreboard.changed |= known;
        if known && self.scoreboard.slots.iter().any(Option::is_some) {
            let packet = reset_packet(holder, None);
            self.broadcast_scoreboard(packet.as_slice());
        }
    }

    /// `resetSinglePlayerScore`: a holder left without a score goes altogether.
    pub(in crate::game) fn reset_score(&mut self, holder: &str, objective: &str) {
        let Some(scores) = self.scoreboard.scores.get_mut(holder) else {
            return;
        };
        let removed = scores.remove(objective).is_some();
        self.scoreboard.changed |= removed;
        if scores.is_empty() {
            self.reset_scores(holder);
        } else if removed && self.scoreboard.is_shown(objective) {
            let packet = reset_packet(holder, Some(objective));
            self.broadcast_scoreboard(packet.as_slice());
        }
    }

    /// `Scoreboard.entityRemoved`: what is destroyed, not unloaded, loses its scores. A
    /// player, known by name, never does.
    pub(in crate::game) fn forget_scores(&mut self, ids: &[i32]) {
        if self.scoreboard.scores.is_empty() {
            return;
        }
        for &id in ids {
            let store = &self.entities.store;
            let Some(at) = store.index(id) else {
                continue;
            };
            let holder = hyphenated(store.entry(at).entity.uuid());
            self.reset_scores(&holder);
        }
    }
}
