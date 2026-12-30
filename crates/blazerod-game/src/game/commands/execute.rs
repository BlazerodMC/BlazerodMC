//! `execute` (`ExecuteCommand`): the steps which change who runs a command and from where, and
//! the running of the chain they make. The conditions of `if` and `unless` are in [`condition`].

use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, NodeId, Stage, Tree, Value};
use crate::game::Game;
use blazerod_protocol::commands::EntityFlags;
pub(super) use condition::Condition;

mod condition;

/// The default of the rule `max_command_forks`, which is not kept: no step makes as many
/// sources.
const MOST_SOURCES: usize = 65536;

/// The default of `max_command_sequence_length`, not kept either: no line runs more.
const MOST_RUNS: usize = 65536;

/// A step of `execute`.
#[derive(Debug, Clone, Copy)]
pub(super) enum Step {
    As,
    At,
    Positioned,
    PositionedAs,
    /// `if`, or `unless` when not.
    If(Condition, bool),
}

pub(super) fn register(tree: &mut Tree<Action>, root: NodeId) {
    let execute = tree.literal(root, "execute");
    tree.require(execute, 2);
    let run = tree.literal(execute, "run");
    tree.redirect(run, root, None);
    for (name, expected) in [("if", true), ("unless", false)] {
        let literal = tree.literal(execute, name);
        condition::register(tree, execute, literal, expected);
    }
    let entities = ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: false,
    });
    for (name, step) in [("as", Step::As), ("at", Step::At)] {
        let literal = tree.literal(execute, name);
        let targets = tree.argument(literal, "targets", entities);
        tree.fork(targets, execute, Action::Execute(step));
    }
    let positioned = tree.literal(execute, "positioned");
    let pos = tree.argument(positioned, "pos", ArgumentType::Vec3);
    tree.redirect(pos, execute, Some(Action::Execute(Step::Positioned)));
    let positioned_as = tree.literal(positioned, "as");
    let targets = tree.argument(positioned_as, "targets", entities);
    tree.fork(targets, execute, Action::Execute(Step::PositionedAs));
}

impl Game {
    /// `BuildContexts`: each redirect turns every source into those of the next stage, then
    /// the last stage runs for each. Once a step has forked, an error ends its source only
    /// and is told to nobody.
    pub(super) fn run_chain(
        &mut self,
        source: &Source,
        stages: &[Stage<'_, Action>],
        command: &str,
        output: &mut ConsoleOutput,
    ) {
        let Some((last, redirects)) = stages.split_last() else {
            return;
        };
        let mut sources = vec![source.clone()];
        let mut forked = false;
        for stage in redirects {
            forked |= stage.forks;
            let Some(Action::Execute(step)) = stage.modifier else {
                continue;
            };
            let mut next = Vec::new();
            for mut from in sources {
                from.forked = forked;
                let made = self.step(&from, *step, &stage.arguments, output);
                if next.len() + made.len() >= MOST_SOURCES {
                    let limit = i32::try_from(MOST_SOURCES).unwrap_or(i32::MAX);
                    let message = Text::translatable("command.forkLimit").arg(limit);
                    return self.fail(source, message, output);
                }
                next.extend(made);
            }
            sources = next;
        }
        for mut from in sources.into_iter().take(MOST_RUNS) {
            from.forked = forked;
            self.run_stage(&from, last, command, output);
        }
    }

    /// The sources which `step` makes of `source`.
    fn step(
        &mut self,
        source: &Source,
        step: Step,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) -> Vec<Source> {
        if let Step::If(condition, expected) = step {
            return match self.holds(source, condition, arguments) {
                Ok(count) if count.is_some() == expected => vec![source.clone()],
                Ok(_) => Vec::new(),
                Err(error) => {
                    self.fail(source, error, output);
                    Vec::new()
                }
            };
        }
        let targets = match arguments.last() {
            Some((_, Value::Selector(selector))) => self.find_entities(source, selector),
            Some((_, Value::Vec3(position))) => {
                let stance = self.stance(source);
                let position = position.place(stance.position, stance.rotation);
                return vec![Source {
                    at: Some(position),
                    looking: stance.rotation,
                    ..source.clone()
                }];
            }
            _ => return Vec::new(),
        };
        // Where `source` stands is pinned before the entity which it took it from changes.
        let stance = self.stance(source);
        let made = targets.into_iter().filter_map(|id| {
            let turned = self.turned(id)?;
            let mut made = Source {
                at: Some(stance.position),
                looking: stance.rotation,
                ..source.clone()
            };
            match step {
                Step::As => {
                    made.entity = Some(id);
                    made.name = turned.name;
                }
                Step::At => {
                    made.at = Some(turned.position);
                    made.looking = turned.rotation;
                }
                Step::PositionedAs => made.at = Some(turned.position),
                Step::Positioned | Step::If(..) => {}
            }
            Some(made)
        });
        made.collect()
    }
}

#[cfg(test)]
mod tests;
