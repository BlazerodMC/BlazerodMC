//! `TimeCommand`: the time of the world clocks. Players are in the overworld, whose clock is
//! the one a command means without `of`.

use blazerod_data::synced::{TIMELINE, WORLD_CLOCK};
use blazerod_protocol::commands::Bounds;
use blazerod_text::{Arg, Text};

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, NodeId, Tree, Value};
use crate::game::Game;
use crate::game::clock::OVERWORLD_CLOCK;
use crate::timeline::TIMELINES;

/// Which branch of the command ran.
#[derive(Debug, Clone, Copy)]
pub(super) enum Time {
    Set,
    SetMarker,
    Add,
    Pause(bool),
    Rate,
    Query,
    Timeline,
    Repetition,
    Gametime,
}

pub(super) fn register(tree: &mut Tree<Action>, root: NodeId) {
    let time = tree.literal(root, "time");
    tree.require(time, 2);
    clock_nodes(tree, time);
    let query = tree.literal(time, "query");
    let game_time = tree.literal(query, "gametime");
    tree.executes(game_time, Action::Time(Time::Gametime));
    let of = tree.literal(time, "of");
    let clock = tree.argument(of, "clock", ArgumentType::Clock);
    clock_nodes(tree, clock);
}

/// `addClockNodes`.
fn clock_nodes(tree: &mut Tree<Action>, node: NodeId) {
    let runs = |tree: &mut Tree<Action>, node, what| tree.executes(node, Action::Time(what));
    let set = tree.literal(node, "set");
    let ticks = tree.argument(set, "time", ArgumentType::Time(Some(0)));
    runs(tree, ticks, Time::Set);
    let marker = tree.argument(set, "timemarker", ArgumentType::TimeMarker);
    runs(tree, marker, Time::SetMarker);
    let add = tree.literal(node, "add");
    let ticks = tree.argument(add, "time", ArgumentType::Time(None));
    runs(tree, ticks, Time::Add);
    for (name, paused) in [("pause", true), ("resume", false)] {
        let literal = tree.literal(node, name);
        runs(tree, literal, Time::Pause(paused));
    }
    let rate = tree.literal(node, "rate");
    let bounds = Bounds {
        min: Some(1.0e-5),
        max: Some(1000.0),
    };
    let value = tree.argument(rate, "rate", ArgumentType::Float(bounds));
    runs(tree, value, Time::Rate);
    let query = tree.literal(node, "query");
    let now = tree.literal(query, "time");
    runs(tree, now, Time::Query);
    let timeline = tree.argument(query, "timeline", ArgumentType::Timeline);
    runs(tree, timeline, Time::Timeline);
    let repetition = tree.literal(timeline, "repetition");
    runs(tree, repetition, Time::Repetition);
}

fn message<const N: usize>(key: &'static str, args: [Arg; N]) -> Text {
    args.into_iter().fold(Text::translatable(key), Text::arg)
}

impl Game {
    pub(super) fn time_command(
        &mut self,
        source: &Source,
        what: Time,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (mut clock, mut ticks, mut rate) = (OVERWORLD_CLOCK, 0, 1.0);
        let (mut marker, mut timeline) = ("", 0);
        for (_, value) in arguments {
            match value {
                &Value::Clock(value) => clock = value,
                &Value::Integer(value) => ticks = value,
                &Value::Float(value) => rate = value,
                &Value::Timeline(value) => timeline = value,
                Value::String(value) => marker = value,
                _ => {}
            }
        }
        // The nether has no clock of its own (`getDefaultClock`).
        let named = arguments
            .iter()
            .any(|(_, value)| matches!(value, Value::Clock(_)));
        if !named && !matches!(what, Time::Gametime) && self.dimension() == "minecraft:the_nether" {
            let error = message("commands.time.no_default_clock", [self.dimension().into()]);
            return self.fail(source, error, output);
        }
        let name = WORLD_CLOCK.registry.entries[clock];
        let now = self.clocks.get(clock);
        let changed = match what {
            Time::Set if now.time == i64::from(ticks) => {
                let args = [name.into(), ticks.into()];
                Err(message("commands.time.set.already_at_time", args))
            }
            Time::Set => {
                self.set_clock(clock, ticks.into());
                let args = [name.into(), ticks.into()];
                Ok(message("commands.time.set.absolute", args))
            }
            Time::Add => {
                self.modify_clock(clock, |state| {
                    state.time = state.time.wrapping_add(ticks.into()).max(0);
                });
                let args = [name.into(), self.clocks.get(clock).time.into()];
                Ok(message("commands.time.set.absolute", args))
            }
            Time::SetMarker => match self.move_to_marker(clock, marker) {
                None => {
                    let args = [marker.to_owned().into(), name.into()];
                    Err(message("commands.time.no_time_marker_found", args))
                }
                Some(moved) => {
                    let args = [name.into(), marker.to_owned().into()];
                    match moved {
                        true => Ok(message("commands.time.set.time_marker", args)),
                        false => Err(message("commands.time.set.already_at_time_marker", args)),
                    }
                }
            },
            Time::Pause(paused) if now.paused == paused => {
                let key = match paused {
                    true => "commands.time.pause.already_paused",
                    false => "commands.time.pause.already_running",
                };
                Err(message(key, [name.into()]))
            }
            Time::Pause(paused) => {
                self.modify_clock(clock, |state| state.paused = paused);
                let key = match paused {
                    true => "commands.time.pause",
                    false => "commands.time.resume",
                };
                Ok(message(key, [name.into()]))
            }
            Time::Rate if now.rate == rate => {
                let args = [name.into(), rate.into()];
                Err(message("commands.time.rate.already_same", args))
            }
            Time::Rate => {
                self.modify_clock(clock, |state| state.rate = rate);
                Ok(message("commands.time.rate", [name.into(), rate.into()]))
            }
            Time::Query => {
                let args = [name.into(), now.time.into()];
                let answer = message("commands.time.query.absolute", args);
                return self.succeed(source, answer, false, wrapped(now.time), output);
            }
            Time::Gametime => {
                let answer = message("commands.time.query.gametime", [self.time.into()]);
                return self.succeed(source, answer, false, wrapped(self.time), output);
            }
            Time::Timeline | Time::Repetition => {
                let of = TIMELINE.registry.entries[timeline];
                let data = &TIMELINES[timeline];
                if data.clock != clock {
                    let args = [of.into(), name.into()];
                    let error = message("commands.time.wrong_timeline_for_clock", args);
                    return self.fail(source, error, output);
                }
                // `getCurrentTicks` and `getPeriodCount`.
                let (key, value) = if matches!(what, Time::Timeline) {
                    let ticks = data.period.map_or(now.time, |period| now.time % period);
                    ("commands.time.query.timeline", ticks)
                } else {
                    // `getPeriodCount` casts to `int`.
                    let count = data.period.map_or(0, |period| (now.time / period) as i32);
                    ("commands.time.query.timeline.repetitions", count.into())
                };
                let answer = message(key, [of.into(), value.into()]);
                return self.succeed(source, answer, false, wrapped(value), output);
            }
        };
        // The time set, or else the clock as it now stands; a pause and a rate count 1.
        let result = match what {
            Time::Set => ticks,
            Time::Pause(_) | Time::Rate => 1,
            _ => wrapped(self.clocks.get(clock).time),
        };
        match changed {
            Ok(done) => self.succeed(source, done, true, result, output),
            Err(error) => self.fail(source, error, output),
        }
    }
}

#[cfg(test)]
mod tests;

/// `wrapTime`: a time as the number a command gives back.
fn wrapped(time: i64) -> i32 {
    (time % i64::from(i32::MAX)) as i32
}
