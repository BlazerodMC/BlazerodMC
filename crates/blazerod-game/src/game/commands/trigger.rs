//! `trigger` (`TriggerCommand`): a player changes a score of their own, once each time an
//! operator enables it.

use blazerod_protocol::commands::Bounds;
use blazerod_text::Text;

use super::scoreboard::formatted;
use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, NodeId, Offer, Tree, Value};
use crate::game::Game;
use crate::game::scoreboard::Criterion;

#[derive(Debug, Clone, Copy)]
pub(super) enum Asked {
    One,
    Add,
    Set,
}

pub(super) fn register(tree: &mut Tree<Action>, root: NodeId) {
    let trigger = tree.literal(root, "trigger");
    let kind = ArgumentType::TriggerObjective(Offer::Triggers);
    let objective = tree.argument(trigger, "objective", kind);
    tree.executes(objective, Action::Trigger(Asked::One));
    for (word, asked) in [("add", Asked::Add), ("set", Asked::Set)] {
        let word = tree.literal(objective, word);
        let bounds = Bounds {
            min: None,
            max: None,
        };
        let value = tree.argument(word, "value", ArgumentType::Integer(bounds));
        tree.executes(value, Action::Trigger(asked));
    }
}

impl Game {
    pub(super) fn trigger_command(
        &mut self,
        source: &Source,
        asked: Asked,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        match self.pull_trigger(source, asked, arguments) {
            Ok((message, result)) => self.succeed(source, message, true, result, output),
            Err(error) => self.fail(source, error, output),
        }
    }

    fn pull_trigger(
        &mut self,
        source: &Source,
        asked: Asked,
        arguments: &[(&str, Value)],
    ) -> Result<(Text, i32), Text> {
        // `getPlayerOrException`: who the command runs as.
        let player = source.entity.and_then(|id| self.players.get(&id));
        let Some(holder) = player.map(|playing| playing.name.clone()) else {
            return Err(Text::translatable("permissions.requires.player"));
        };
        let value = |wanted: &str| {
            let found = arguments.iter().find(|(name, _)| *name == wanted);
            found.map(|(_, value)| value)
        };
        let Some(Value::String(name)) = value("objective") else {
            return Err(Text::translatable("commands.trigger.failed.invalid"));
        };
        let objective = self
            .scoreboard
            .get(name)
            .ok_or_else(|| Text::translatable("arguments.objective.notFound").arg(name.clone()))?;
        if objective.criterion != Criterion::Trigger {
            return Err(Text::translatable("commands.trigger.failed.invalid"));
        }
        let shown = formatted(objective);
        // Locked before the value changes, until enabled again.
        let Some(old) = self.scoreboard.lock(&holder, name) else {
            return Err(Text::translatable("commands.trigger.failed.unprimed"));
        };
        let given = match value("value") {
            Some(&Value::Integer(given)) => given,
            _ => 1,
        };
        let new = match asked {
            Asked::Set => given,
            Asked::One | Asked::Add => old.wrapping_add(given),
        };
        self.set_score(&holder, name, new);
        let word = match asked {
            Asked::One => "simple",
            Asked::Add => "add",
            Asked::Set => "set",
        };
        let message = Text::translatable(format!("commands.trigger.{word}.success")).arg(shown);
        let message = match asked {
            Asked::One => message,
            Asked::Add | Asked::Set => message.arg(given),
        };
        Ok((message, new))
    }

    /// `suggestTriggers`: the trigger objectives which `player` may use now.
    pub(super) fn enabled_triggers(&self, player: i32) -> Vec<String> {
        let Some(playing) = self.players.get(&player) else {
            return Vec::new();
        };
        let triggers = self.scoreboard.objectives().iter();
        triggers
            .filter(|one| one.criterion == Criterion::Trigger)
            .filter(|one| self.scoreboard.is_enabled(&playing.name, &one.name))
            .map(|one| one.name.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests;
