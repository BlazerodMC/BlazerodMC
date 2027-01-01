//! `execute` (`ExecuteCommand`): the steps which change who runs a command and from where, and
//! the running of the chain they make. The conditions of `if` and `unless` are in [`condition`].

use super::rotate::{Stance, toward};
use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, NodeId, Stage, Tree, Value};
use crate::game::Game;
use crate::game::level::coordinate_scale;
use blazerod_protocol::commands::EntityFlags;
use blazerod_text::Text;
pub(super) use condition::Condition;
pub(super) use store::{Number, Store};

mod condition;
mod store;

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
    Rotated,
    RotatedAs,
    Facing,
    FacingEntity,
    Align,
    Anchored,
    In,
    /// `if`, or `unless` when not.
    If(Condition, bool),
    /// `store result`, or `store success`.
    Store {
        success: bool,
    },
    /// `store ... entity|block|storage`.
    StoreData {
        success: bool,
        kind: Number,
    },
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
    store::register(tree, execute);
    let positioned = tree.literal(execute, "positioned");
    let pos = tree.argument(positioned, "pos", ArgumentType::Vec3);
    tree.redirect(pos, execute, Some(Action::Execute(Step::Positioned)));
    let positioned_as = tree.literal(positioned, "as");
    let targets = tree.argument(positioned_as, "targets", entities);
    tree.fork(targets, execute, Action::Execute(Step::PositionedAs));
    let one = |tree: &mut Tree<Action>, node, step| {
        tree.redirect(node, execute, Some(Action::Execute(step)));
    };
    let rotated = tree.literal(execute, "rotated");
    let rot = tree.argument(rotated, "rot", ArgumentType::Rotation);
    one(tree, rot, Step::Rotated);
    let rotated_as = tree.literal(rotated, "as");
    let targets = tree.argument(rotated_as, "targets", entities);
    tree.fork(targets, execute, Action::Execute(Step::RotatedAs));
    let facing = tree.literal(execute, "facing");
    let entity = tree.literal(facing, "entity");
    let targets = tree.argument(entity, "targets", entities);
    let anchor = tree.argument(targets, "anchor", ArgumentType::Anchor);
    tree.fork(anchor, execute, Action::Execute(Step::FacingEntity));
    let pos = tree.argument(facing, "pos", ArgumentType::Vec3);
    one(tree, pos, Step::Facing);
    for (name, argument, kind, step) in [
        ("align", "axes", ArgumentType::Swizzle, Step::Align),
        ("anchored", "anchor", ArgumentType::Anchor, Step::Anchored),
        ("in", "dimension", ArgumentType::Dimension, Step::In),
    ] {
        let literal = tree.literal(execute, name);
        let argument = tree.argument(literal, argument, kind);
        one(tree, argument, step);
    }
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
            // What the sources of a later stage are made of keeps it.
            forked |= stage.forks;
            let Some(Action::Execute(step)) = stage.modifier else {
                continue;
            };
            let mut next = Vec::new();
            for mut from in sources {
                from.forked = forked;
                let made = self.step(&from, *step, &stage.arguments, output);
                // Only a fork makes this many, so `command.forkLimit`, an error like those
                // of a forked line, is told to nobody.
                if next.len() + made.len() >= MOST_SOURCES {
                    return;
                }
                next.extend(made);
            }
            sources = next;
        }
        for from in sources.into_iter().take(MOST_RUNS) {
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
        // Selectors and conditions look where the source is.
        if source.dimension != self.rank() {
            let made = self.in_level(source.dimension, |game| {
                game.step(source, step, arguments, output)
            });
            return made.unwrap_or_default();
        }
        if let Step::If(condition, expected) = step {
            // `if` forks: an error is told to nobody.
            return match self.holds(source, condition, arguments) {
                Ok(count) if count.is_some() == expected => vec![source.clone()],
                _ => Vec::new(),
            };
        }
        if let Step::Store { success } = step {
            return match self.storing(source, success, arguments) {
                Ok(made) => vec![made],
                Err(error) => {
                    self.fail(source, error, output);
                    Vec::new()
                }
            };
        }
        if let Step::StoreData { success, kind } = step {
            return match self.storing_data(source, success, kind, arguments) {
                Ok(made) => vec![made],
                Err(error) => {
                    self.fail(source, error, output);
                    Vec::new()
                }
            };
        }
        // Where `source` stands is pinned before the entity which it took it from changes.
        let stance = self.stance(source);
        let pinned = Source {
            at: Some(stance.position),
            looking: stance.rotation,
            ..source.clone()
        };
        let targets = arguments.iter().find_map(|(_, value)| match value {
            Value::Selector(selector) => Some(selector),
            _ => None,
        });
        let Some(targets) = targets else {
            let value = arguments.last().map(|(_, value)| value);
            return match self.moved(pinned, &stance, step, value) {
                Ok(made) => vec![made],
                Err(error) => {
                    self.fail(source, error, output);
                    Vec::new()
                }
            };
        };
        let eyes = matches!(arguments.last(), Some((_, Value::Anchor(true))));
        let targets = self.find_entities(source, targets);
        let made = targets.into_iter().filter_map(|id| {
            let turned = self.turned(id)?;
            let mut made = pinned.clone();
            match step {
                Step::As => {
                    made.entity = Some(id);
                    made.name = turned.name;
                }
                Step::At => {
                    // The level of the entity.
                    made.dimension = self.elsewhere(id).unwrap_or_else(|| self.rank());
                    made.at = Some(turned.position);
                    made.looking = turned.rotation;
                }
                Step::PositionedAs => made.at = Some(turned.position),
                Step::RotatedAs => made.looking = turned.rotation,
                Step::FacingEntity => {
                    let up = if eyes { turned.eyes } else { 0.0 };
                    let [x, y, z] = turned.position;
                    made.looking = toward(stance.anchor, [x, y + up, z]);
                }
                _ => return None,
            }
            Some(made)
        });
        made.collect()
    }

    /// The one source which a step without targets makes of `source`.
    fn moved(
        &mut self,
        mut source: Source,
        stance: &Stance,
        step: Step,
        value: Option<&Value>,
    ) -> Result<Source, Text> {
        match (step, value) {
            (Step::Positioned, Some(&Value::Vec3(position))) => {
                source.at = Some(stance.place(position));
                // `positioned` counts from the feet again.
                source.anchored = false;
            }
            (Step::Rotated, Some(&Value::Rotation([yaw, pitch]))) => {
                let turned = |(relative, value): (bool, f64), now: f32| {
                    let value = if relative {
                        value + f64::from(now)
                    } else {
                        value
                    };
                    #[allow(clippy::cast_possible_truncation)]
                    let value = value as f32;
                    value
                };
                let [now_pitch, now_yaw] = stance.rotation;
                source.looking = [turned(pitch, now_pitch), turned(yaw, now_yaw)];
            }
            (Step::Facing, Some(&Value::Vec3(point))) => {
                source.looking = toward(stance.anchor, stance.place(point));
            }
            (Step::Align, Some(&Value::Axes(named))) => {
                source.at = Some(std::array::from_fn(|axis| {
                    let at = stance.position[axis];
                    if named[axis] { at.floor() } else { at }
                }));
            }
            (Step::Anchored, Some(&Value::Anchor(eyes))) => source.anchored = eyes,
            (Step::In, Some(Value::Dimension(id))) => {
                // `withLevel`: the position follows the scales of the two dimensions.
                let from = source.dimension;
                let Some(to) = self.reach_rank(id) else {
                    if id == "minecraft:the_nether" {
                        return Err(Text::literal(if self.can_open(id) {
                            "The Nether cannot be opened: the server's log says why"
                        } else {
                            "The Nether is not open on this server yet"
                        }));
                    }
                    return Err(Text::translatable("argument.dimension.invalid").arg(id.clone()));
                };
                let scale = coordinate_scale(from) / coordinate_scale(to);
                if scale != 1.0 {
                    let [x, y, z] = stance.position;
                    source.at = Some([x * scale, y, z * scale]);
                }
                source.dimension = to;
            }
            _ => {}
        }
        Ok(source)
    }
}

#[cfg(test)]
mod data_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod score_tests;
#[cfg(test)]
mod steps_tests;
