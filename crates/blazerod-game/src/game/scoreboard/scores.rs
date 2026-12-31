//! The scores (`Scoreboard`): by holder name, then by objective. A holder stays when its
//! last objective is removed, as in vanilla.

use blazerod_nbt::{Compound, Tag, write_network};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{ResetScore, SetScore, ShownNumberFormat};
use blazerod_protocol::{McString, RawNbt, VarInt};
use blazerod_text::Text;

use super::{Score, Scoreboard, saving};
use crate::game::{Game, Out, encoded};
use blazerod_world::save::hyphenated;

/// The network NBT of `tag`.
fn network(tag: &Tag) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    write_network(Some(tag), &mut bytes).ok()?;
    Some(bytes)
}

/// The network NBT of `tag` if it is a component: a file edited by hand may hold anything.
fn component(tag: &Tag) -> Option<Vec<u8>> {
    Text::from_nbt(tag).0?;
    network(tag)
}

/// The number format which `saved` holds, as vanilla's file writes it: which, and the bytes
/// of what it says.
pub(super) fn format_of(saved: &Compound) -> Option<(i32, Option<Vec<u8>>)> {
    let Some(Tag::Compound(format)) = saved.get("format") else {
        return None;
    };
    let Some(Tag::String(kind)) = format.get("type") else {
        return None;
    };
    let kind = kind.to_string_lossy();
    match kind.strip_prefix("minecraft:").unwrap_or(&kind) {
        "blank" => Some((0, None)),
        "styled" => {
            let style = saving::without(format, &["type"]);
            Some((1, Some(network(&Tag::Compound(style))?)))
        }
        "fixed" => Some((2, Some(component(format.get("value")?)?))),
        _ => None,
    }
}

pub(super) fn shown_format(format: &(i32, Option<Vec<u8>>)) -> ShownNumberFormat<'_> {
    ShownNumberFormat {
        kind: VarInt(format.0),
        content: format.1.as_deref().map(RawNbt),
    }
}

pub(super) fn score_packet(holder: &str, objective: &str, score: &Score) -> Option<Out> {
    let display = score.saved.get("display").and_then(component);
    let format = format_of(&score.saved);
    encoded(&Clientbound::SetScore(SetScore {
        owner: McString(holder.into()),
        objective: McString(objective.into()),
        score: VarInt(score.value),
        display: display.as_deref().map(RawNbt),
        format: format.as_ref().map(shown_format),
    }))
    .ok()
}

/// Sets the entry `key`, or takes it out.
pub(super) fn put(saved: &mut Compound, key: &str, tag: Option<Tag>) {
    match tag {
        Some(tag) => {
            saved.insert(key, tag);
        }
        None => *saved = saving::without(saved, &[key]),
    }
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
        // `display_auto_update`: the name the holder has now, if it is an entity.
        let auto = self.scoreboard.get(objective);
        let auto = auto.is_some_and(|objective| objective.auto_update());
        let name = auto.then(|| self.holder_display(holder)).flatten();
        let name = name.map(|name| name.to_nbt());
        let (score, _) = self.scoreboard.entry(holder, objective);
        let mut changed = new || score.value != value;
        score.value = value;
        if let Some(name) = name
            && score.saved.get("display") != Some(&name)
        {
            score.saved.insert("display", name);
            changed = true;
        }
        if changed {
            self.scoreboard.changed = true;
            self.tell_score(holder, objective);
        }
    }

    /// `onScoreChanged`: the viewers of the objective hear of the score.
    fn tell_score(&mut self, holder: &str, objective: &str) {
        if self.scoreboard.is_shown(objective) {
            let scores = self.scoreboard.scores.get(holder);
            let score = scores.and_then(|all| all.get(objective));
            let packet = score.and_then(|score| score_packet(holder, objective, score));
            self.broadcast_scoreboard(packet.as_slice());
        }
    }

    /// `ScoreAccess.display`: the name a score is shown under, or the holder's own. A score
    /// which did not exist is told even when nothing changes.
    pub(in crate::game) fn set_score_display(
        &mut self,
        holder: &str,
        objective: &str,
        display: Option<Tag>,
    ) {
        let new = self.create_score(holder, objective);
        let (score, _) = self.scoreboard.entry(holder, objective);
        if new || score.saved.get("display") != display.as_ref() {
            put(&mut score.saved, "display", display);
            self.scoreboard.changed = true;
            self.tell_score(holder, objective);
        }
    }

    /// `ScoreAccess.numberFormatOverride`, which tells whatever was there.
    pub(in crate::game) fn set_score_format(
        &mut self,
        holder: &str,
        objective: &str,
        format: Option<Compound>,
    ) {
        self.create_score(holder, objective);
        let (score, _) = self.scoreboard.entry(holder, objective);
        put(&mut score.saved, "format", format.map(Tag::Compound));
        self.scoreboard.changed = true;
        self.tell_score(holder, objective);
    }

    /// `players enable` for one holder: whether the score was locked. A score which did not
    /// exist is told as 0.
    pub(in crate::game) fn enable_score(&mut self, holder: &str, objective: &str) -> bool {
        let (score, new) = self.scoreboard.entry(holder, objective);
        let was_locked = std::mem::replace(&mut score.locked, false);
        self.scoreboard.changed |= new || was_locked;
        if new {
            self.tell_score(holder, objective);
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
