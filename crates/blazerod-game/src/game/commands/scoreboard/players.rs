//! `scoreboard players` (`ScoreboardCommand`): `list`, `set`, `get`, `add`, `remove` and
//! `reset`, and the score holders they name (`ScoreHolderArgument`).

use blazerod_text::{HoverEvent, Text};
use blazerod_world::save::hyphenated;

use super::{Format, formatted, value};
use crate::command::{ArgumentType, NodeId, Offer, Tree, Value};
use crate::game::commands::admin::count;
use crate::game::commands::kill::stored_display_name;
use crate::game::commands::{Action, ConsoleOutput, Source, format_list};
use crate::game::scoreboard::{Criterion, Objective};
use crate::game::{Game, decorated_name};
use blazerod_protocol::commands::Bounds;

#[derive(Debug, Clone, Copy)]
pub(in crate::game::commands) enum Asked {
    List,
    ListOf,
    Set,
    Get,
    Add,
    Remove,
    Reset,
    Enable,
    Operation,
    /// `display name`, with a name or none.
    DisplayName,
    /// `display numberformat`, with a format or none.
    NumberFormat(Format),
}

pub(super) fn register(tree: &mut Tree<Action>, scoreboard: NodeId) {
    let action = |asked| Action::Scoreboard(super::Asked::Players(asked));
    let one = ArgumentType::ScoreHolder { multiple: false };
    let several = ArgumentType::ScoreHolder { multiple: true };
    let players = tree.literal(scoreboard, "players");
    let list = tree.literal(players, "list");
    tree.executes(list, action(Asked::List));
    let target = tree.argument(list, "target", one);
    tree.executes(target, action(Asked::ListOf));
    // `set <targets> <objective> <score>` and its two relatives, in vanilla's order.
    let change = |tree: &mut Tree<Action>, name, min, asked| {
        let word = tree.literal(players, name);
        let targets = tree.argument(word, "targets", several);
        let objective = tree.argument(targets, "objective", ArgumentType::Objective);
        let bounds = Bounds { min, max: None };
        let score = tree.argument(objective, "score", ArgumentType::Integer(bounds));
        tree.executes(score, action(asked));
    };
    change(tree, "set", None, Asked::Set);
    let get = tree.literal(players, "get");
    let target = tree.argument(get, "target", one);
    let objective = tree.argument(target, "objective", ArgumentType::Objective);
    tree.executes(objective, action(Asked::Get));
    change(tree, "add", Some(0), Asked::Add);
    change(tree, "remove", Some(0), Asked::Remove);
    let reset = tree.literal(players, "reset");
    let targets = tree.argument(reset, "targets", several);
    tree.executes(targets, action(Asked::Reset));
    let objective = tree.argument(targets, "objective", ArgumentType::Objective);
    tree.executes(objective, action(Asked::Reset));
    let enable = tree.literal(players, "enable");
    let targets = tree.argument(enable, "targets", several);
    let kind = ArgumentType::TriggerObjective(Offer::AllTriggers);
    let objective = tree.argument(targets, "objective", kind);
    tree.executes(objective, action(Asked::Enable));
    let display = tree.literal(players, "display");
    let name = tree.literal(display, "name");
    let targets = tree.argument(name, "targets", several);
    let objective = tree.argument(targets, "objective", ArgumentType::Objective);
    let given = tree.argument(objective, "name", ArgumentType::Component);
    tree.executes(given, action(Asked::DisplayName));
    tree.executes(objective, action(Asked::DisplayName));
    let number = tree.literal(display, "numberformat");
    let targets = tree.argument(number, "targets", several);
    let objective = tree.argument(targets, "objective", ArgumentType::Objective);
    super::formats(tree, objective, |format| {
        action(Asked::NumberFormat(format))
    });
    let operation = tree.literal(players, "operation");
    let targets = tree.argument(operation, "targets", several);
    let objective = tree.argument(targets, "targetObjective", ArgumentType::Objective);
    let how = tree.argument(objective, "operation", ArgumentType::Operation);
    let from = tree.argument(how, "source", several);
    let objective = tree.argument(from, "sourceObjective", ArgumentType::Objective);
    tree.executes(objective, action(Asked::Operation));
}

/// A score holder: the name scores are kept by, and the one feedback gives it.
pub(in crate::game::commands) struct Holder {
    pub(in crate::game::commands) name: String,
    shown: Text,
}

impl Holder {
    fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            shown: Text::literal(name.to_owned()),
        }
    }
}

/// `CommandResponseTracker`: the total, and whom to name when only one counts.
struct Tracker<'a> {
    total: i32,
    holders: usize,
    only: Option<&'a Holder>,
}

impl<'a> Tracker<'a> {
    fn new() -> Self {
        Self {
            total: 0,
            holders: 0,
            only: None,
        }
    }

    /// Counts `holder`, which gives `value`, among those of the message.
    fn track(&mut self, holder: &'a Holder, value: i32, counted: bool) {
        self.total = self.total.wrapping_add(value);
        if counted {
            self.holders += 1;
            self.only = (self.holders == 1).then_some(holder);
        }
    }
}

impl Game {
    /// `ScoreHolder.getFeedbackDisplayName` of the entity `id`, with its scoreboard name.
    fn entity_holder(&self, id: i32) -> Option<Holder> {
        if let Some(playing) = self.players.get(&id) {
            let name = playing.name.clone();
            return Some(hovered(decorated_name(playing), name));
        }
        let entity = self.stored(id)?;
        let name = hyphenated(entity.uuid());
        Some(hovered(stored_display_name(entity), name))
    }

    /// The holders an argument names; `*` is every one which has been given a score.
    pub(in crate::game::commands) fn holders(
        &mut self,
        source: &Source,
        named: Option<&Value>,
        wildcard: bool,
    ) -> Result<Vec<Holder>, Text> {
        let nobody = || Text::translatable("argument.entity.notfound.entity");
        match named {
            Some(Value::Selector(selector)) => {
                let found = self.find_entities(source, selector);
                let found = found.iter().filter_map(|&id| self.entity_holder(id));
                let found: Vec<Holder> = found.collect();
                (!found.is_empty()).then_some(found).ok_or_else(nobody)
            }
            Some(Value::String(name)) if name == "*" => {
                let all = self.scoreboard.holders().map(Holder::named);
                let all: Vec<Holder> = all.filter(|_| wildcard).collect();
                let error = || Text::translatable("argument.scoreHolder.empty");
                (!all.is_empty()).then_some(all).ok_or_else(error)
            }
            Some(Value::String(name)) => Ok(self.holders_named(name)),
            _ => Err(nobody()),
        }
    }

    /// A UUID names the entity which has it, any other name the player online who has it,
    /// whatever its case; `#` starts a name nobody has. Else the name itself holds scores.
    fn holders_named(&self, name: &str) -> Vec<Holder> {
        let found = self.entity_named(name);
        vec![found.unwrap_or_else(|| Holder::named(name))]
    }

    /// The entity which the holder `name` is.
    fn entity_named(&self, name: &str) -> Option<Holder> {
        if name.starts_with('#') {
            None
        } else if let Some(uuid) = written_uuid(name) {
            let player = self.players.iter().find(|(_, p)| p.uuid == uuid);
            let id = player.map(|(&id, _)| id).or_else(|| {
                let live = self.entities.store.entities();
                let found = live.filter(|entity| !entity.removed());
                found
                    .map(|e| (e.uuid(), e.id()))
                    .find(|e| e.0 == uuid)
                    .map(|e| e.1)
            });
            id.and_then(|id| self.entity_holder(id))
        } else {
            let mut online = self.players.iter();
            let player = online.find(|(_, p)| p.name.eq_ignore_ascii_case(name));
            player.and_then(|(&id, _)| self.entity_holder(id))
        }
    }

    pub(super) fn players_command(
        &mut self,
        source: &Source,
        asked: Asked,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        if let Err(error) = self.run_players(source, asked, arguments, output) {
            self.fail(source, error, output);
        }
    }

    fn run_players(
        &mut self,
        source: &Source,
        asked: Asked,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) -> Result<(), Text> {
        match asked {
            Asked::List => {
                let all: Vec<Text> = self
                    .scoreboard
                    .holders()
                    .map(|name| Text::literal(name.to_owned()))
                    .collect();
                let total = count(all.len());
                let message = if all.is_empty() {
                    Text::translatable("commands.scoreboard.players.list.empty")
                } else {
                    Text::translatable("commands.scoreboard.players.list.success")
                        .arg(total)
                        .arg(format_list(all))
                };
                self.succeed(source, message, false, total, output);
                Ok(())
            }
            Asked::ListOf => {
                let holders = self.holders(source, value(arguments, "target"), false)?;
                if let Some(holder) = holders.first() {
                    self.list_scores(source, holder, output);
                }
                Ok(())
            }
            Asked::Get => {
                let holders = self.holders(source, value(arguments, "target"), false)?;
                let objective = self.objective(value(arguments, "objective"))?;
                let Some(holder) = holders.first() else {
                    return Ok(());
                };
                let Some(score) = self.scoreboard.score(&holder.name, &objective.name) else {
                    let name = Text::literal(objective.name.clone());
                    let key = "commands.scoreboard.players.get.null";
                    return Err(Text::translatable(key).arg(name).arg(holder.shown.clone()));
                };
                let message = Text::translatable("commands.scoreboard.players.get.success")
                    .arg(holder.shown.clone())
                    .arg(score)
                    .arg(formatted(objective));
                self.succeed(source, message, false, score, output);
                Ok(())
            }
            Asked::Set | Asked::Add | Asked::Remove => {
                self.change_scores(source, asked, arguments, output)
            }
            Asked::Reset => self.reset_command(source, arguments, output),
            Asked::Enable => self.enable_command(source, arguments, output),
            Asked::Operation => self.operation_command(source, arguments, output),
            Asked::DisplayName | Asked::NumberFormat(_) => {
                self.display_command(source, asked, arguments, output)
            }
        }
    }

    /// `listTrackedPlayerScores`: a line, then one for each score.
    fn list_scores(&mut self, source: &Source, holder: &Holder, output: &mut ConsoleOutput) {
        let scores = self.scoreboard.scores_of(&holder.name);
        let scores: Vec<(Text, i32)> = scores
            .filter_map(|(name, score)| Some((formatted(self.scoreboard.get(name)?), score)))
            .collect();
        let total = count(scores.len());
        let key = "commands.scoreboard.players.list.entity";
        let header = if scores.is_empty() {
            Text::translatable(format!("{key}.empty")).arg(holder.shown.clone())
        } else {
            let header = Text::translatable(format!("{key}.success"));
            header.arg(holder.shown.clone()).arg(total)
        };
        self.succeed(source, header, false, total, output);
        for (objective, score) in scores {
            let entry = Text::translatable(format!("{key}.entry"));
            let entry = entry.arg(objective).arg(score);
            self.succeed(source, entry, false, total, output);
        }
    }

    fn change_scores(
        &mut self,
        source: &Source,
        asked: Asked,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) -> Result<(), Text> {
        let holders = self.holders(source, value(arguments, "targets"), true)?;
        let objective = self.writable(value(arguments, "objective"))?;
        let (name, shown) = (objective.name.clone(), formatted(objective));
        let Some(&Value::Integer(given)) = value(arguments, "score") else {
            return Ok(());
        };
        let mut tracker = Tracker::new();
        for holder in &holders {
            let old = self.scoreboard.score(&holder.name, &name).unwrap_or(0);
            // Java's `int`s, which wrap.
            let new = match asked {
                Asked::Add => old.wrapping_add(given),
                Asked::Remove => old.wrapping_sub(given),
                _ => given,
            };
            self.set_score(&holder.name, &name, new);
            // `set` names those given something other than 0.
            tracker.track(holder, new, !matches!(asked, Asked::Set) || new != 0);
        }
        let word = match asked {
            Asked::Add => "add",
            Asked::Remove => "remove",
            _ => "set",
        };
        let key = format!("commands.scoreboard.players.{word}.success");
        let single = Text::translatable(format!("{key}.single"));
        let multiple = Text::translatable(format!("{key}.multiple"));
        let holders = count(tracker.holders);
        let message = match (asked, tracker.only) {
            (Asked::Set, Some(one)) => single.arg(shown).arg(one.shown.clone()).arg(given),
            (Asked::Set, None) => multiple.arg(shown).arg(holders).arg(given),
            (_, Some(one)) => {
                let single = single.arg(given).arg(shown).arg(one.shown.clone());
                single.arg(tracker.total)
            }
            (_, None) => multiple.arg(given).arg(shown).arg(holders),
        };
        self.succeed(source, message, true, tracker.total, output);
        Ok(())
    }

    /// `setScoreDisplay` and `setScoreNumberFormat`.
    fn display_command(
        &mut self,
        source: &Source,
        asked: Asked,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) -> Result<(), Text> {
        let holders = self.holders(source, value(arguments, "targets"), true)?;
        let objective = self.objective(value(arguments, "objective"))?;
        let (name, shown) = (objective.name.clone(), formatted(objective));
        let (kind, given) = match asked {
            Asked::NumberFormat(format) => {
                let format = format.of(arguments);
                for holder in &holders {
                    self.set_score_format(&holder.name, &name, format.clone());
                }
                let set = if format.is_some() { "set" } else { "clear" };
                (format!("numberFormat.{set}"), None)
            }
            _ => {
                let given = match value(arguments, "name") {
                    Some(Value::Component(text)) => Some(text.as_ref().clone()),
                    _ => None,
                };
                let tag = given.as_ref().map(Text::to_nbt);
                for holder in &holders {
                    self.set_score_display(&holder.name, &name, tag.clone());
                }
                let set = if given.is_some() { "set" } else { "clear" };
                (format!("name.{set}"), given)
            }
        };
        let mut tracker = Tracker::new();
        for holder in &holders {
            tracker.track(holder, 1, true);
        }
        let key = format!("commands.scoreboard.players.display.{kind}.success");
        let many = if tracker.only.is_some() {
            "single"
        } else {
            "multiple"
        };
        let mut message = Text::translatable(format!("{key}.{many}"));
        if let Some(given) = given {
            message = message.arg(given);
        }
        message = match tracker.only {
            Some(one) => message.arg(one.shown.clone()),
            None => message.arg(count(tracker.holders)),
        };
        self.succeed(source, message.arg(shown), true, tracker.total, output);
        Ok(())
    }

    /// `ScoreHolder.getDisplayName` of the holder `name`: an entity has one.
    pub(in crate::game) fn holder_display(&self, name: &str) -> Option<Text> {
        self.entity_named(name).map(|holder| holder.shown)
    }

    /// `performOperation`: each target takes each source in turn. What a source holder or a
    /// target had no score for is 0 from then on.
    fn operation_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) -> Result<(), Text> {
        let targets = self.holders(source, value(arguments, "targets"), true)?;
        let objective = self.writable(value(arguments, "targetObjective"))?;
        let (name, shown) = (objective.name.clone(), formatted(objective));
        let Some(Value::String(operation)) = value(arguments, "operation") else {
            return Ok(());
        };
        let froms = self.holders(source, value(arguments, "source"), true)?;
        // A swap writes its source too.
        let from = if operation == "><" {
            self.writable(value(arguments, "sourceObjective"))?
        } else {
            self.objective(value(arguments, "sourceObjective"))?
        };
        let from = from.name.clone();
        let mut tracker = Tracker::new();
        for target in &targets {
            let mut fresh = self.create_score(&target.name, &name);
            for other in &froms {
                let source_fresh = self.create_score(&other.name, &from);
                let a = self.scoreboard.score(&target.name, &name).unwrap_or(0);
                let b = self.scoreboard.score(&other.name, &from).unwrap_or(0);
                // Java's `int`s, which wrap.
                let result = match operation.as_str() {
                    "+=" => a.wrapping_add(b),
                    "-=" => a.wrapping_sub(b),
                    "*=" => a.wrapping_mul(b),
                    "/=" | "%=" if b == 0 => {
                        let key = "arguments.operation.div0";
                        return Err(Text::translatable(key));
                    }
                    "/=" => floor_div(a, b),
                    "%=" => floor_mod(a, b),
                    "<" => a.min(b),
                    ">" => a.max(b),
                    // `=` and `><`.
                    _ => b,
                };
                self.write_score(&target.name, &name, result, std::mem::take(&mut fresh));
                if operation == "><" {
                    self.write_score(&other.name, &from, a, source_fresh);
                }
            }
            let score = self.scoreboard.score(&target.name, &name).unwrap_or(0);
            tracker.track(target, score, true);
        }
        let key = "commands.scoreboard.players.operation.success";
        let message = match tracker.only {
            Some(one) => Text::translatable(format!("{key}.single"))
                .arg(shown)
                .arg(one.shown.clone())
                .arg(tracker.total),
            None => Text::translatable(format!("{key}.multiple"))
                .arg(shown)
                .arg(count(tracker.holders)),
        };
        self.succeed(source, message, true, tracker.total, output);
        Ok(())
    }

    /// `getWritableObjective`: what the game counts is not for commands to change.
    fn writable(&self, named: Option<&Value>) -> Result<&Objective, Text> {
        let objective = self.objective(named)?;
        if objective.criterion.is_read_only() {
            let name = objective.name.clone();
            return Err(Text::translatable("arguments.objective.readonly").arg(name));
        }
        Ok(objective)
    }

    fn enable_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) -> Result<(), Text> {
        let holders = self.holders(source, value(arguments, "targets"), true)?;
        let objective = self.objective(value(arguments, "objective"))?;
        if objective.criterion != Criterion::Trigger {
            let key = "commands.scoreboard.players.enable.invalid";
            return Err(Text::translatable(key));
        }
        let (name, shown) = (objective.name.clone(), formatted(objective));
        let mut tracker = Tracker::new();
        for holder in &holders {
            let enabled = self.enable_score(&holder.name, &name);
            tracker.track(holder, i32::from(enabled), enabled);
        }
        let key = "commands.scoreboard.players.enable";
        let message = match tracker.only {
            _ if tracker.holders == 0 => {
                return Err(Text::translatable(format!("{key}.failed")));
            }
            Some(one) => Text::translatable(format!("{key}.success.single"))
                .arg(shown)
                .arg(one.shown.clone()),
            None => Text::translatable(format!("{key}.success.multiple"))
                .arg(shown)
                .arg(count(tracker.holders)),
        };
        self.succeed(source, message, true, tracker.total, output);
        Ok(())
    }

    fn reset_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) -> Result<(), Text> {
        let holders = self.holders(source, value(arguments, "targets"), true)?;
        let objective = match value(arguments, "objective") {
            None => None,
            named => {
                let objective = self.objective(named)?;
                Some((objective.name.clone(), formatted(objective)))
            }
        };
        let mut tracker = Tracker::new();
        for holder in &holders {
            match &objective {
                Some((name, _)) => self.reset_score(&holder.name, name),
                None => self.reset_scores(&holder.name),
            }
            tracker.track(holder, 1, true);
        }
        let single = |key: &str| Text::translatable(format!("{key}.single"));
        let multiple = |key: &str| Text::translatable(format!("{key}.multiple"));
        let holders = count(tracker.holders);
        let message = match objective {
            None => {
                let key = "commands.scoreboard.players.reset.all";
                match tracker.only {
                    Some(one) => single(key).arg(one.shown.clone()),
                    None => multiple(key).arg(holders),
                }
            }
            Some((_, shown)) => {
                let key = "commands.scoreboard.players.reset.specific";
                match tracker.only {
                    Some(one) => single(key).arg(shown).arg(one.shown.clone()),
                    None => multiple(key).arg(shown).arg(holders),
                }
            }
        };
        self.succeed(source, message, true, tracker.total, output);
        Ok(())
    }
}

fn hovered(mut shown: Text, name: String) -> Holder {
    let hover = HoverEvent::ShowText(Box::new(Text::literal(name.clone())));
    shown.style_mut().hover = Some(hover);
    Holder { name, shown }
}

/// The UUID `name` writes, in its usual form of five groups.
fn written_uuid(name: &str) -> Option<u128> {
    let groups: Vec<&str> = name.split('-').collect();
    let sizes = [8, 4, 4, 4, 12];
    let fits = |(group, size): (&&str, usize)| {
        group.len() == size && group.bytes().all(|b| b.is_ascii_hexdigit())
    };
    if groups.len() != sizes.len() || !groups.iter().zip(sizes).all(fits) {
        return None;
    }
    u128::from_str_radix(&groups.concat(), 16).ok()
}

#[cfg(test)]
mod tests;

/// `Math.floorDiv`, which wraps where Rust's panics.
fn floor_div(a: i32, b: i32) -> i32 {
    let quotient = a.wrapping_div(b);
    let inexact = a.wrapping_rem(b) != 0;
    quotient - i32::from(inexact && (a < 0) != (b < 0))
}

/// `Math.floorMod`: the sign of `b`.
fn floor_mod(a: i32, b: i32) -> i32 {
    let rest = a.wrapping_rem(b);
    if rest != 0 && (rest < 0) != (b < 0) {
        rest + b
    } else {
        rest
    }
}
