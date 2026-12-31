//! `scoreboard` (`ScoreboardCommand`): `objectives` here, `players` apart.

use blazerod_text::{HoverEvent, Text};

mod players;

use super::admin::count;
use super::{Action, ConsoleOutput, Source, format_list};
use crate::command::{ArgumentType, NodeId, Tree, Value};
use crate::game::scoreboard::{Criterion, Objective};
use crate::game::{Game, SLOTS};

#[derive(Debug, Clone, Copy)]
pub(super) enum Asked {
    List,
    Add,
    Remove,
    SetDisplay,
    Players(players::Asked),
}

pub(super) fn register(tree: &mut Tree<Action>, root: NodeId) {
    let scoreboard = tree.literal(root, "scoreboard");
    tree.require(scoreboard, 2);
    let objectives = tree.literal(scoreboard, "objectives");
    let list = tree.literal(objectives, "list");
    tree.executes(list, Action::Scoreboard(Asked::List));
    let add = tree.literal(objectives, "add");
    let name = tree.argument(add, "objective", ArgumentType::Word);
    let criteria = tree.argument(name, "criteria", ArgumentType::Criterion);
    tree.executes(criteria, Action::Scoreboard(Asked::Add));
    let display = tree.argument(criteria, "displayName", ArgumentType::Component);
    tree.executes(display, Action::Scoreboard(Asked::Add));
    let remove = tree.literal(objectives, "remove");
    let objective = tree.argument(remove, "objective", ArgumentType::Objective);
    tree.executes(objective, Action::Scoreboard(Asked::Remove));
    let set = tree.literal(objectives, "setdisplay");
    let slot = tree.argument(set, "slot", ArgumentType::ScoreboardSlot);
    tree.executes(slot, Action::Scoreboard(Asked::SetDisplay));
    let objective = tree.argument(slot, "objective", ArgumentType::Objective);
    tree.executes(objective, Action::Scoreboard(Asked::SetDisplay));
    players::register(tree, scoreboard);
}

fn value<'a>(arguments: &'a [(&str, Value)], wanted: &str) -> Option<&'a Value> {
    let found = arguments.iter().find(|(name, _)| *name == wanted);
    found.map(|(_, value)| value)
}

/// `Objective.getFormattedDisplayName`: the display name in brackets, the name on hover.
pub(in crate::game) fn formatted(objective: &Objective) -> Text {
    let mut shown = objective.display.clone();
    let hover = HoverEvent::ShowText(Box::new(Text::literal(objective.name.clone())));
    shown.style_mut().hover = Some(hover);
    Text::translatable("chat.square_brackets").arg(shown)
}

impl Game {
    pub(super) fn scoreboard_command(
        &mut self,
        source: &Source,
        asked: Asked,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let made = match asked {
            Asked::Players(asked) => {
                return self.players_command(source, asked, arguments, output);
            }
            Asked::List => {
                let all = self.scoreboard.objectives();
                let message = if all.is_empty() {
                    Text::translatable("commands.scoreboard.objectives.list.empty")
                } else {
                    let names = format_list(all.iter().map(formatted).collect());
                    Text::translatable("commands.scoreboard.objectives.list.success")
                        .arg(count(all.len()))
                        .arg(names)
                };
                let result = count(all.len());
                return self.succeed(source, message, false, result, output);
            }
            Asked::Add => {
                let Some(Value::String(name)) = value(arguments, "objective") else {
                    return;
                };
                let display = match value(arguments, "displayName") {
                    Some(Value::Component(display)) => (**display).clone(),
                    _ => Text::literal(name.clone()),
                };
                let criterion = match value(arguments, "criteria") {
                    Some(Value::String(word)) if word == "trigger" => Criterion::Trigger,
                    _ => Criterion::Dummy,
                };
                self.add_objective(name, display, criterion)
            }
            Asked::Remove => self.remove_named(value(arguments, "objective")),
            Asked::SetDisplay => {
                let Some(&Value::Integer(slot)) = value(arguments, "slot") else {
                    return;
                };
                let slot = usize::try_from(slot).unwrap_or_default();
                self.set_display(slot, value(arguments, "objective"))
            }
        };
        match made {
            Ok((message, result)) => self.succeed(source, message, true, result, output),
            Err(error) => self.fail(source, error, output),
        }
    }

    fn remove_named(&mut self, named: Option<&Value>) -> Result<(Text, i32), Text> {
        let objective = self.objective(named)?;
        let (name, shown) = (objective.name.clone(), formatted(objective));
        self.remove_objective(&name);
        let key = "commands.scoreboard.objectives.remove.success";
        let left = count(self.scoreboard.objectives().len());
        Ok((Text::translatable(key).arg(shown), left))
    }

    /// The objective an argument names (`ObjectiveArgument.getObjective`).
    fn objective(&self, named: Option<&Value>) -> Result<&Objective, Text> {
        let name = match named {
            Some(Value::String(name)) => name.as_str(),
            _ => "",
        };
        self.scoreboard
            .get(name)
            .ok_or_else(|| Text::translatable("arguments.objective.notFound").arg(name.to_owned()))
    }

    fn add_objective(
        &mut self,
        name: &str,
        display: Text,
        criterion: Criterion,
    ) -> Result<(Text, i32), Text> {
        if self.scoreboard.get(name).is_some() {
            let key = "commands.scoreboard.objectives.add.duplicate";
            return Err(Text::translatable(key));
        }
        let objective = Objective {
            name: name.to_owned(),
            display,
            criterion,
        };
        let shown = formatted(&objective);
        self.scoreboard.add(objective);
        let message = Text::translatable("commands.scoreboard.objectives.add.success").arg(shown);
        Ok((message, count(self.scoreboard.objectives().len())))
    }

    /// `setDisplaySlot`, or `clearDisplaySlot` without an objective.
    fn set_display(&mut self, slot: usize, named: Option<&Value>) -> Result<(Text, i32), Text> {
        let shown = self.scoreboard.shown(slot);
        let slot_name = SLOTS.get(slot).copied().unwrap_or_default();
        if named.is_none() {
            if shown.is_none() {
                let key = "commands.scoreboard.objectives.display.alreadyEmpty";
                return Err(Text::translatable(key));
            }
            self.set_display_objective(slot, None);
            let key = "commands.scoreboard.objectives.display.cleared";
            return Ok((Text::translatable(key).arg(slot_name), 0));
        }
        let objective = self.objective(named)?;
        if shown == Some(objective.name.as_str()) {
            let key = "commands.scoreboard.objectives.display.alreadySet";
            return Err(Text::translatable(key));
        }
        let (name, display) = (objective.name.clone(), objective.display.clone());
        self.set_display_objective(slot, Some(name));
        let key = "commands.scoreboard.objectives.display.set";
        Ok((Text::translatable(key).arg(slot_name).arg(display), 0))
    }
}
