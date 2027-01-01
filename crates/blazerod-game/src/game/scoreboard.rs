//! The scoreboard (`Scoreboard`, `ServerScoreboard`): its objectives and what each display
//! slot shows. A client is told of an objective only while some slot shows it.

use blazerod_nbt::{Compound, Tag, write_network};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{SetDisplayObjective, SetObjective, ShownObjective};
use blazerod_protocol::{McString, RawNbt, VarInt};
use std::collections::BTreeMap;

use blazerod_text::Text;

use super::{Game, Out, Playing, encoded, travel};

mod criteria;
pub(super) use criteria::Counted;
mod saving;
mod scores;

/// The names of the display slots (`DisplaySlot`), in the order of their numbers.
pub(crate) const SLOTS: [&str; 19] = [
    "list",
    "sidebar",
    "below_name",
    "sidebar.team.black",
    "sidebar.team.dark_blue",
    "sidebar.team.dark_green",
    "sidebar.team.dark_aqua",
    "sidebar.team.dark_red",
    "sidebar.team.dark_purple",
    "sidebar.team.gold",
    "sidebar.team.gray",
    "sidebar.team.dark_gray",
    "sidebar.team.blue",
    "sidebar.team.green",
    "sidebar.team.aqua",
    "sidebar.team.red",
    "sidebar.team.light_purple",
    "sidebar.team.yellow",
    "sidebar.team.white",
];

/// The criteria `objectives add` takes.
pub(crate) const CRITERIA: [&str; 11] = [
    "dummy",
    "trigger",
    "deathCount",
    "playerKillCount",
    "totalKillCount",
    "health",
    "food",
    "air",
    "armor",
    "xp",
    "level",
];

/// The changes of `set_objective`.
const ADD: u8 = 0;
const REMOVE: u8 = 1;
const CHANGE: u8 = 2;

/// What an objective counts (`ObjectiveCriteria`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Criterion {
    /// Only commands change it.
    Dummy,
    /// Players change it too, with `trigger`, when enabled.
    Trigger,
    /// Another of vanilla's, by its name: the game counts those of [`COUNTED`], and nothing
    /// for the rest, which only a vanilla world can bring.
    Other(String),
}

impl Criterion {
    pub fn named(name: &str) -> Self {
        match name {
            "dummy" => Self::Dummy,
            "trigger" => Self::Trigger,
            _ => Self::Other(name.to_owned()),
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Dummy => "dummy",
            Self::Trigger => "trigger",
            Self::Other(name) => name,
        }
    }

    /// Commands may not change the scores of what the game alone counts.
    pub fn is_read_only(&self) -> bool {
        let read_only = ["health", "food", "air", "armor", "xp", "level"];
        read_only.contains(&self.name())
    }
}

#[derive(Debug)]
pub(super) struct Score {
    value: i32,
    /// `trigger` is refused until `players enable` takes this off.
    locked: bool,
    /// The entry of the file it was read from, empty if it was made here.
    saved: Compound,
}

#[derive(Debug)]
pub(super) struct Objective {
    pub name: String,
    pub display: Text,
    pub criterion: Criterion,
    /// Scores drawn as hearts and not as numbers (`RenderType`).
    hearts: bool,
    /// Its entry in the file, which holds more than is served. Nothing changes an objective.
    saved: Compound,
}

impl Objective {
    pub fn new(name: String, display: Text, criterion: Criterion) -> Self {
        let saved = saving::packed(&name, &criterion, &display);
        // `ObjectiveCriteria.getDefaultRenderType`.
        let hearts = criterion.name() == "health";
        let mut objective = Self {
            name,
            display,
            criterion,
            hearts: false,
            saved,
        };
        if hearts {
            objective.set_hearts(true);
        }
        objective
    }

    pub fn hearts(&self) -> bool {
        self.hearts
    }

    /// The scores take the name of their holder when written.
    pub fn auto_update(&self) -> bool {
        let set = self.saved.get("display_auto_update");
        set.and_then(Tag::as_int).is_some_and(|set| set != 0)
    }

    pub fn set_display(&mut self, display: Text) {
        self.saved.insert("DisplayName", display.to_nbt());
        self.display = display;
    }

    pub fn set_hearts(&mut self, hearts: bool) {
        self.hearts = hearts;
        let render = hearts.then(|| Tag::String("hearts".into()));
        scores::put(&mut self.saved, "RenderType", render);
    }

    pub fn set_auto_update(&mut self, auto: bool) {
        let auto = auto.then_some(Tag::Byte(1));
        scores::put(&mut self.saved, "display_auto_update", auto);
    }

    pub fn set_format(&mut self, format: Option<Compound>) {
        scores::put(&mut self.saved, "format", format.map(Tag::Compound));
    }
}

#[derive(Debug, Default)]
pub(super) struct Scoreboard {
    /// In the order they were added.
    objectives: Vec<Objective>,
    /// The objective shown in each slot of [`SLOTS`].
    slots: [Option<String>; SLOTS.len()],
    /// The scores of each holder, by objective.
    scores: BTreeMap<String, BTreeMap<String, Score>>,
    /// What the file holds besides, teams first: written back as read.
    kept: Compound,
    /// Something is not in the file yet.
    changed: bool,
    /// Which of what the game counts has an objective, kept so that no tick looks for it.
    watched: criteria::Watched,
}

impl Scoreboard {
    pub fn objectives(&self) -> &[Objective] {
        &self.objectives
    }

    pub fn get(&self, name: &str) -> Option<&Objective> {
        self.objectives.iter().find(|one| one.name == name)
    }

    /// Adds an objective under a name which none has.
    pub fn add(&mut self, objective: Objective) {
        self.objectives.push(objective);
        self.changed = true;
        self.recount_watched();
    }

    /// The names of the holders, in order.
    pub fn holders(&self) -> impl Iterator<Item = &str> {
        self.scores.keys().map(String::as_str)
    }

    /// The scores of `holder`, by objective.
    pub fn scores_of(&self, holder: &str) -> impl Iterator<Item = (&str, i32)> {
        let scores = self.scores.get(holder).into_iter().flatten();
        scores.map(|(objective, score)| (objective.as_str(), score.value))
    }

    pub fn score(&self, holder: &str, objective: &str) -> Option<i32> {
        Some(self.scores.get(holder)?.get(objective)?.value)
    }

    pub fn is_enabled(&self, holder: &str, objective: &str) -> bool {
        let score = self.scores.get(holder).and_then(|all| all.get(objective));
        score.is_some_and(|score| !score.locked)
    }

    /// Locks an enabled score, and gives its value: `None` if it is not enabled.
    pub fn lock(&mut self, holder: &str, objective: &str) -> Option<i32> {
        let score = self.scores.get_mut(holder)?.get_mut(objective)?;
        let open = !std::mem::replace(&mut score.locked, true);
        self.changed |= open;
        open.then_some(score.value)
    }

    pub fn shown(&self, slot: usize) -> Option<&str> {
        self.slots.get(slot)?.as_deref()
    }

    fn is_shown(&self, name: &str) -> bool {
        self.slots.iter().flatten().any(|shown| shown == name)
    }
}

/// `set_objective` of `objective`: with what it looks like, unless it is removed.
fn objective_packet(objective: &Objective, change: u8) -> Option<Out> {
    let mut nbt = Vec::new();
    let format;
    let shown = if change == REMOVE {
        None
    } else {
        write_network(Some(&objective.display.to_nbt()), &mut nbt).ok()?;
        format = scores::format_of(&objective.saved);
        Some(ShownObjective {
            display: RawNbt(&nbt),
            // `RenderType`.
            render: VarInt(objective.hearts.into()),
            format: format.as_ref().map(scores::shown_format),
        })
    };
    encoded(&Clientbound::SetObjective(SetObjective {
        name: McString(objective.name.as_str().into()),
        change,
        shown,
    }))
    .ok()
}

fn slot_packet(slot: usize, objective: Option<&str>) -> Option<Out> {
    encoded(&Clientbound::SetDisplayObjective(SetDisplayObjective {
        slot: VarInt(i32::try_from(slot).ok()?),
        objective: McString(objective.unwrap_or_default().into()),
    }))
    .ok()
}

impl Game {
    fn broadcast_scoreboard(&mut self, packets: &[Out]) {
        for (_, playing) in travel::everyone_mut(&mut self.players, &mut self.others) {
            playing.out.extend_from_slice(packets);
        }
    }

    /// `getStartTrackingPackets`: the objective, the slots which show it, then its scores.
    fn start_packets(&self, name: &str) -> Vec<Out> {
        let added = self.scoreboard.get(name);
        let added = added.and_then(|objective| objective_packet(objective, ADD));
        let slots = self.scoreboard.slots.iter().enumerate();
        let slots = slots.filter(|(_, shown)| shown.as_deref() == Some(name));
        let slots = slots.filter_map(|(slot, _)| slot_packet(slot, Some(name)));
        let scores = self
            .scoreboard
            .scores
            .iter()
            .filter_map(|(holder, scores)| scores::score_packet(holder, name, scores.get(name)?));
        added.into_iter().chain(slots).chain(scores).collect()
    }

    /// `updateEntireScoreboard`, for who joins: each objective shown, once.
    pub(super) fn send_scoreboard(&self, playing: &mut Playing) {
        let mut sent: Vec<&str> = Vec::new();
        for name in self.scoreboard.slots.iter().flatten() {
            if !sent.contains(&name.as_str()) {
                sent.push(name);
                playing.out.extend(self.start_packets(name));
            }
        }
    }

    /// Changes what the objective `name` looks like, and tells who sees it
    /// (`onObjectiveChanged`).
    pub(super) fn change_objective(&mut self, name: &str, change: impl FnOnce(&mut Objective)) {
        let mut all = self.scoreboard.objectives.iter_mut();
        let Some(objective) = all.find(|objective| objective.name == name) else {
            return;
        };
        change(objective);
        self.scoreboard.changed = true;
        if self.scoreboard.is_shown(name) {
            let changed = self.scoreboard.get(name);
            let packet = changed.and_then(|objective| objective_packet(objective, CHANGE));
            self.broadcast_scoreboard(packet.as_slice());
        }
    }

    /// `ServerScoreboard.setDisplayObjective`: `slot` shows `objective`, or nothing.
    pub(super) fn set_display_objective(&mut self, slot: usize, objective: Option<String>) {
        let tracked = objective
            .as_deref()
            .is_some_and(|name| self.scoreboard.is_shown(name));
        let Some(place) = self.scoreboard.slots.get_mut(slot) else {
            return;
        };
        let old = std::mem::replace(place, objective.clone());
        self.scoreboard.changed |= old != objective;
        let mut packets = Vec::new();
        if let Some(old) = old.filter(|old| objective.as_ref() != Some(old)) {
            if self.scoreboard.is_shown(&old) {
                packets.extend(slot_packet(slot, objective.as_deref()));
            } else if let Some(gone) = self.scoreboard.get(&old) {
                packets.extend(objective_packet(gone, REMOVE));
            }
        }
        if let Some(name) = &objective {
            if tracked {
                packets.extend(slot_packet(slot, Some(name)));
            } else {
                packets.extend(self.start_packets(name));
            }
        }
        self.broadcast_scoreboard(&packets);
    }

    /// `Scoreboard.removeObjective`: its slots are emptied, then it goes.
    pub(super) fn remove_objective(&mut self, name: &str) {
        for slot in 0..SLOTS.len() {
            if self.scoreboard.shown(slot) == Some(name) {
                self.set_display_objective(slot, None);
            }
        }
        self.scoreboard.objectives.retain(|one| one.name != name);
        self.scoreboard.recount_watched();
        self.scoreboard.changed = true;
        for scores in self.scoreboard.scores.values_mut() {
            scores.remove(name);
        }
    }
}

#[cfg(test)]
mod tests;
