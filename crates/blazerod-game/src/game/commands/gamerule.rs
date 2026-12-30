//! `GameRuleCommand`: `/gamerule <rule> [value]`.

use blazerod_protocol::commands::Bounds;
use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, NodeId, Tree, Value};
use crate::game::Game;
use crate::game::rules::{GameRules, Rule};

pub(super) fn register(tree: &mut Tree<Action>, root: NodeId) {
    let gamerule = tree.literal(root, "gamerule");
    tree.require(gamerule, 2);
    GameRules::default().each(|full, rule| {
        let name = short(full);
        let value = match rule {
            Rule::Boolean(_) => ArgumentType::Bool,
            Rule::Integer(_, bounds) => ArgumentType::Integer(Bounds {
                min: Some(*bounds.start()),
                max: Some(*bounds.end()).filter(|&max| max < i32::MAX),
            }),
        };
        for spelled in [name, full] {
            let literal = tree.literal(gamerule, spelled);
            tree.executes(literal, Action::GameRule(name));
            let argument = tree.argument(literal, "value", value);
            tree.executes(argument, Action::GameRule(name));
        }
    });
}

/// The name of a rule as vanilla says it, without its namespace.
fn short(name: &'static str) -> &'static str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

impl Game {
    pub(super) fn game_rule_command(
        &mut self,
        source: &Source,
        name: &str,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let wanted = arguments.first().map(|(_, value)| value);
        let mut rules = self.game_rules.values;
        let mut said = String::new();
        rules.each(|full, rule| {
            if short(full) != name {
                return;
            }
            said = match (rule, wanted) {
                (Rule::Boolean(value), wanted) => {
                    if let Some(&Value::Bool(wanted)) = wanted {
                        *value = wanted;
                    }
                    value.to_string()
                }
                (Rule::Integer(value, _), wanted) => {
                    if let Some(&Value::Integer(wanted)) = wanted {
                        *value = wanted;
                    }
                    value.to_string()
                }
            };
        });
        // `getCommandResult`: a number is itself, and true is 1.
        let value = said.parse().unwrap_or_else(|_| i32::from(said == "true"));
        let message = |key| {
            let text = Text::translatable(key).arg(name.to_owned());
            text.arg(said.clone())
        };
        if wanted.is_none() {
            let message = message("commands.gamerule.query");
            self.succeed(source, message, false, value, output);
        } else if rules == self.game_rules.values {
            self.fail(source, message("commands.gamerule.not_set"), output);
        } else {
            self.set_game_rules(rules);
            self.succeed(
                source,
                message("commands.gamerule.set"),
                true,
                value,
                output,
            );
        }
    }
}

#[cfg(test)]
mod tests;
