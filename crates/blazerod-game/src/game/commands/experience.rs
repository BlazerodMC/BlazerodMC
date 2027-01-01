//! `ExperienceCommand`, `xp` for short.

use blazerod_protocol::commands::{Bounds, EntityFlags};
use blazerod_text::Text;

use super::admin::count;
use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value};
use crate::game::{Game, decorated_name};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verb {
    Add,
    Set,
    Query,
}

/// What is done, and whether it is about levels rather than points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Asked {
    verb: Verb,
    levels: bool,
}

const UNITS: [(&str, bool); 2] = [("points", false), ("levels", true)];

pub(super) fn register(tree: &mut Tree<Action>, root: usize) {
    let experience = tree.literal(root, "experience");
    tree.require(experience, 2);
    let players = |single| {
        ArgumentType::Entity(EntityFlags {
            single,
            players_only: true,
        })
    };
    let asked = |verb, levels| Action::Experience(Asked { verb, levels });
    for (name, verb, min) in [("add", Verb::Add, None), ("set", Verb::Set, Some(0))] {
        let literal = tree.literal(experience, name);
        let target = tree.argument(literal, "target", players(false));
        let bounds = Bounds { min, max: None };
        let amount = tree.argument(target, "amount", ArgumentType::Integer(bounds));
        tree.executes(amount, asked(verb, false));
        for (unit, levels) in UNITS {
            let unit = tree.literal(amount, unit);
            tree.executes(unit, asked(verb, levels));
        }
    }
    let query = tree.literal(experience, "query");
    let target = tree.argument(query, "target", players(true));
    for (unit, levels) in UNITS {
        let unit = tree.literal(target, unit);
        tree.executes(unit, asked(Verb::Query, levels));
    }
    let xp = tree.literal(root, "xp");
    tree.require(xp, 2);
    tree.redirect(xp, experience, None);
}

impl Game {
    /// `experience add|set <target> <amount> [points|levels]` and
    /// `experience query <target> points|levels`.
    pub(super) fn experience_command(
        &mut self,
        source: &Source,
        asked: Asked,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let Some((_, Value::Selector(targets))) = arguments.first() else {
            return;
        };
        let players = self.find_players(source, targets);
        if players.is_empty() {
            let error = Text::translatable("argument.entity.notfound.player");
            return self.fail(source, error, output);
        }
        let amount = match arguments.get(1) {
            Some((_, Value::Integer(amount))) => *amount,
            _ => 0,
        };
        let unit = if asked.levels { "levels" } else { "points" };
        let mut done = Vec::new();
        for id in players {
            let Some(playing) = self.player_mut(id) else {
                continue;
            };
            let player = &mut playing.player;
            match asked.verb {
                Verb::Query => {
                    let found = if asked.levels {
                        player.xp_level
                    } else {
                        player.points()
                    };
                    let message = Text::translatable(format!("commands.experience.query.{unit}"))
                        .arg(decorated_name(playing))
                        .arg(found);
                    return self.succeed(source, message, false, found, output);
                }
                Verb::Add if asked.levels => {
                    if let Some(level) = player.give_levels(amount) {
                        self.at_player(id, |game| game.level_up_sound(id, level));
                    }
                }
                Verb::Add => {
                    self.at_player(id, |game| game.give_experience(id, amount));
                }
                Verb::Set if asked.levels => player.xp_level = amount,
                Verb::Set => {
                    if !player.set_points(amount) {
                        continue;
                    }
                }
            }
            done.push(id);
        }
        let verb = if asked.verb == Verb::Set {
            "set"
        } else {
            "add"
        };
        let name = match done[..] {
            [] => {
                let error = Text::translatable("commands.experience.set.points.invalid");
                return self.fail(source, error, output);
            }
            [id] => self.player(id).map(decorated_name),
            _ => None,
        };
        let key = |many| format!("commands.experience.{verb}.{unit}.success.{many}");
        let message = match name {
            Some(name) => Text::translatable(key("single")).arg(amount).arg(name),
            None => {
                let count = i32::try_from(done.len()).unwrap_or(i32::MAX);
                Text::translatable(key("multiple")).arg(amount).arg(count)
            }
        };
        self.succeed(source, message, true, count(done.len()), output);
    }
}

#[cfg(test)]
mod tests;
