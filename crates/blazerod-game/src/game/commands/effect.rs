//! `EffectCommands`: `effect give` and `effect clear`, of which only players take effects.
//! Vanilla's data has no tag of effects, so one effect is named at a time.

use blazerod_data::MobEffect;
use blazerod_protocol::commands::{Bounds, EntityFlags};
use blazerod_text::Text;

use super::kill::stored_display_name;
use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, NodeId, Selector, Tree, Value};
use crate::effect::{INFINITE, Instance};
use crate::game::{Game, decorated_name};

/// Which branch of the command ran.
#[derive(Debug, Clone, Copy)]
pub(super) enum Effect {
    Give,
    GiveInfinite,
    Clear,
}

pub(super) fn register(tree: &mut Tree<Action>, root: NodeId) {
    let effect = tree.literal(root, "effect");
    tree.require(effect, 2);
    let entities = ArgumentType::Entity(EntityFlags {
        single: false,
        players_only: false,
    });
    let within = |min, max| {
        ArgumentType::Integer(Bounds {
            min: Some(min),
            max: Some(max),
        })
    };
    let clear = tree.literal(effect, "clear");
    tree.executes(clear, Action::Effect(Effect::Clear));
    let targets = tree.argument(clear, "targets", entities);
    tree.executes(targets, Action::Effect(Effect::Clear));
    let one = tree.argument(targets, "effect", ArgumentType::Effect);
    tree.executes(one, Action::Effect(Effect::Clear));
    let give = tree.literal(effect, "give");
    let targets = tree.argument(give, "targets", entities);
    let one = tree.argument(targets, "effect", ArgumentType::Effect);
    tree.executes(one, Action::Effect(Effect::Give));
    let seconds = tree.argument(one, "seconds", within(1, 1_000_000));
    let infinite = tree.literal(one, "infinite");
    for (node, kind) in [(seconds, Effect::Give), (infinite, Effect::GiveInfinite)] {
        tree.executes(node, Action::Effect(kind));
        let amplifier = tree.argument(node, "amplifier", within(0, 255));
        tree.executes(amplifier, Action::Effect(kind));
        let hide = tree.argument(amplifier, "hideParticles", ArgumentType::Bool);
        tree.executes(hide, Action::Effect(kind));
    }
}

/// `computeDurationInTicks`: an instant effect counts its `seconds` in ticks.
fn duration(effect: MobEffect, seconds: Option<i32>) -> i32 {
    let instant = effect.data().instantaneous;
    match seconds {
        Some(INFINITE) => INFINITE,
        Some(seconds) if instant => seconds,
        Some(seconds) => seconds.saturating_mul(20),
        None if instant => 1,
        None => 600,
    }
}

/// What a command did to its targets (`CommandResponseTracker`): a message names one only if
/// it is alone.
#[derive(Default)]
struct Done {
    targets: i32,
    changed: i32,
    /// The only target, and the only one which changed.
    target: Option<Text>,
    named: Option<Text>,
}

impl Done {
    fn track(&mut self, name: Text, changed: bool) {
        self.targets += 1;
        self.target = (self.targets == 1).then(|| name.clone());
        if changed {
            self.changed += 1;
            self.named = (self.changed == 1).then_some(name);
        }
    }

    /// `key.single` with the one which changed, or `key.multiple` with their number; `count`
    /// comes first in both.
    fn success(self, key: &str, count: Option<i32>) -> Text {
        let many = if self.named.is_some() {
            "single"
        } else {
            "multiple"
        };
        let message = Text::translatable(format!("{key}.{many}"));
        let message = count.into_iter().fold(message, Text::arg);
        match self.named {
            Some(name) => message.arg(name),
            None => message.arg(self.changed),
        }
    }

    /// The same when nothing changed, by the number of targets.
    fn failure(self, key: &str, count: Option<i32>) -> Text {
        let many = if self.target.is_some() {
            "single"
        } else {
            "multiple"
        };
        let message = Text::translatable(format!("{key}.{many}"));
        let message = count.into_iter().fold(message, Text::arg);
        match self.target {
            Some(name) => message.arg(name),
            None => message.arg(self.targets),
        }
    }
}

impl Game {
    pub(super) fn effect_command(
        &mut self,
        source: &Source,
        kind: Effect,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let mut targets: Option<&Selector> = None;
        let (mut effect, mut seconds, mut amplifier, mut hidden) = (None, None, 0, false);
        for (name, value) in arguments {
            match (*name, value) {
                (_, Value::Selector(selector)) => targets = Some(selector),
                (_, &Value::Effect(one)) => effect = Some(one),
                ("seconds", &Value::Integer(value)) => seconds = Some(value),
                // The bounds of the argument keep it within a byte.
                ("amplifier", &Value::Integer(value)) => amplifier = value as u8,
                (_, &Value::Bool(value)) => hidden = value,
                _ => {}
            }
        }
        let (victims, missing) = match targets {
            // `getEntityOrException`.
            None => (
                source.entity.into_iter().collect(),
                "permissions.requires.entity",
            ),
            Some(targets) => (
                self.find_entities(source, targets),
                "argument.entity.notfound.entity",
            ),
        };
        if victims.is_empty() {
            return self.fail(source, Text::translatable(missing), output);
        }
        let mut done = Done::default();
        for id in victims {
            let (name, player) = if let Some(playing) = self.player(id) {
                (decorated_name(playing), true)
            } else if let Some(entity) = self.stored(id) {
                (stored_display_name(entity), false)
            } else {
                continue;
            };
            // What is no creature has no effects either.
            let changed = match (kind, effect) {
                (Effect::Clear, None) if player => {
                    self.at_player(id, |game| game.clear_effects(id)) == Some(true)
                }
                (Effect::Clear, Some(effect)) if player => {
                    self.at_player(id, |game| game.remove_effect(id, effect)) == Some(true)
                }
                (Effect::Clear, effect) => {
                    let remove = |game: &mut Game| game.remove_mob_effect(id, effect);
                    self.at_player(id, remove) == Some(true)
                }
                (Effect::Give | Effect::GiveInfinite, Some(effect)) => {
                    let seconds = match kind {
                        Effect::GiveInfinite => Some(INFINITE),
                        _ => seconds,
                    };
                    // The icon goes with the particles.
                    let instance = Instance {
                        visible: !hidden,
                        show_icon: !hidden,
                        ..Instance::new(duration(effect, seconds), amplifier)
                    };
                    match player {
                        true => {
                            let add = |game: &mut Game| game.add_effect(id, effect, instance);
                            self.at_player(id, add) == Some(true)
                        }
                        false => {
                            let add = |game: &mut Game| game.add_mob_effect(id, effect, instance);
                            self.at_player(id, add) == Some(true)
                        }
                    }
                }
                (_, None) => false,
            };
            done.track(name, changed);
        }
        let done_changed = done.changed;
        let message = match (kind, effect) {
            (Effect::Clear, None) if done.changed == 0 => {
                let key = "commands.effect.clear.everything.failed";
                return self.fail(source, Text::translatable(key), output);
            }
            (Effect::Clear, None) => done.success("commands.effect.clear.everything.success", None),
            (Effect::Clear, Some(_)) if done.changed == 0 => {
                let error = done.failure("commands.effect.clear.specific.failed", None);
                return self.fail(source, error, output);
            }
            (Effect::Clear, Some(_)) => {
                let count = Some(done.changed);
                done.success("commands.effect.clear.specific.success", count)
            }
            // One effect was asked for: that many could not be given.
            _ if done.changed == 0 => {
                let error = done.failure("commands.effect.give.failed", Some(1));
                return self.fail(source, error, output);
            }
            _ => {
                let count = Some(done.changed);
                done.success("commands.effect.give.success", count)
            }
        };
        self.succeed(source, message, true, done_changed, output);
    }
}

#[cfg(test)]
mod tests;
