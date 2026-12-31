//! The scoreboard (`Scoreboard`, `ServerScoreboard`): its objectives and what each display
//! slot shows. A client is told of an objective only while some slot shows it.
//!
//! Nothing is saved yet: the scoreboard of a world's `scoreboard.dat` is left as it is.

use blazerod_nbt::write_network;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{SetDisplayObjective, SetObjective, ShownObjective};
use blazerod_protocol::{McString, RawNbt, VarInt};
use blazerod_text::Text;

use super::{Game, Out, Playing, encoded};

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

/// The changes of `set_objective`.
const ADD: u8 = 0;
const REMOVE: u8 = 1;

/// An objective of the criterion `dummy`, the only one so far.
#[derive(Debug)]
pub(super) struct Objective {
    pub name: String,
    pub display: Text,
}

#[derive(Debug, Default)]
pub(super) struct Scoreboard {
    /// In the order they were added.
    objectives: Vec<Objective>,
    /// The objective shown in each slot of [`SLOTS`].
    slots: [Option<String>; SLOTS.len()],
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
    let shown = if change == REMOVE {
        None
    } else {
        write_network(Some(&objective.display.to_nbt()), &mut nbt).ok()?;
        Some(ShownObjective {
            display: RawNbt(&nbt),
            // `RenderType.INTEGER`, and no number format.
            render: VarInt(0),
            has_format: false,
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
        for playing in self.players.values_mut() {
            playing.out.extend_from_slice(packets);
        }
    }

    /// `getStartTrackingPackets`: the objective, then the slots which show it.
    fn start_packets(&self, name: &str) -> Vec<Out> {
        let added = self.scoreboard.get(name);
        let added = added.and_then(|objective| objective_packet(objective, ADD));
        let slots = self.scoreboard.slots.iter().enumerate();
        let slots = slots.filter(|(_, shown)| shown.as_deref() == Some(name));
        let slots = slots.filter_map(|(slot, _)| slot_packet(slot, Some(name)));
        added.into_iter().chain(slots).collect()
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

    /// `ServerScoreboard.setDisplayObjective`: `slot` shows `objective`, or nothing.
    pub(super) fn set_display_objective(&mut self, slot: usize, objective: Option<String>) {
        let tracked = objective
            .as_deref()
            .is_some_and(|name| self.scoreboard.is_shown(name));
        let Some(place) = self.scoreboard.slots.get_mut(slot) else {
            return;
        };
        let old = std::mem::replace(place, objective.clone());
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
    }
}

#[cfg(test)]
mod tests;
